use crate::model::*;
use crate::util;
use crate::validate;
use anyhow::{Context, Result};
use clap::Args;
use futures::StreamExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use word_taxonomy::{map_raw, split_labels, Taxonomy};

const DEFAULT_QUERIES: &[&str] = &["reincarnation", "romance", "system"];

#[derive(Debug, Clone, Args)]
pub struct ProbeArgs {
    /// Upstream manifest URL or a local JSON file. Used when --upstream is set
    /// or when no local source descriptors are available.
    #[arg(
        long,
        default_value = "https://raw.githubusercontent.com/LNReader/lnreader-plugins/plugins/v3.0.0/.dist/plugins.min.json"
    )]
    pub manifest: String,

    /// Candidate list (JSON) for upstream evaluation.
    #[arg(long, default_value = "probes/candidates.json")]
    pub candidates: PathBuf,

    /// Curated source descriptors. Used by default when the directory exists.
    #[arg(long, default_value = "sources")]
    pub sources: PathBuf,

    /// Root containing per-source crosswalk directories.
    #[arg(long, default_value = "plugins")]
    pub plugins: PathBuf,

    /// Canonical taxonomy file.
    #[arg(long, default_value = "taxonomy/master.json")]
    pub taxonomy: PathBuf,

    /// Force upstream candidate mode instead of local descriptors.
    #[arg(long)]
    pub upstream: bool,

    /// Where to write the matrix.
    #[arg(long, default_value = "matrix/latest.json")]
    pub out: PathBuf,

    /// Node runner script.
    #[arg(long, default_value = "probes/run-plugin.mjs")]
    pub runner: PathBuf,

    /// Comma-separated source ids or names. Empty means all targets.
    #[arg(long)]
    pub only: Option<String>,

    /// Overall node process timeout, in seconds.
    #[arg(long, default_value_t = 120)]
    pub timeout_secs: u64,

    /// How many sources to probe at once.
    #[arg(long, default_value_t = 4)]
    pub concurrency: usize,

    /// Minimum readable chapter length.
    #[arg(long, default_value_t = 500)]
    pub min_chapter_chars: usize,

    /// Minimum paragraph count for a readable chapter.
    #[arg(long, default_value_t = 3)]
    pub min_paragraphs: usize,
}

#[derive(Clone)]
struct ProbeOptions {
    runner: PathBuf,
    plugins: PathBuf,
    taxonomy: Arc<Taxonomy>,
    timeout_secs: u64,
    min_chapter_chars: usize,
    min_paragraphs: usize,
}

#[derive(Clone)]
struct Target {
    id: String,
    name: String,
    site: String,
    bundle_url: String,
    bundle_path: Option<PathBuf>,
    queries: Vec<String>,
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub async fn run(args: ProbeArgs) -> Result<()> {
    let taxonomy = Arc::new(validate::load_taxonomy(&args.taxonomy)?);
    let only = parse_only(args.only.as_deref());

    let local_mode = !args.upstream && args.sources.exists();
    let targets = if local_mode {
        load_local_targets(&args.sources, &only)?
    } else {
        let client = util::http_client(60)?;
        load_upstream_targets(&client, &args, &only).await?
    };

    anyhow::ensure!(
        !targets.is_empty(),
        "no probe targets selected (check --only, --sources or --upstream)"
    );

    let options = ProbeOptions {
        runner: args.runner.clone(),
        plugins: args.plugins.clone(),
        taxonomy,
        timeout_secs: args.timeout_secs,
        min_chapter_chars: args.min_chapter_chars,
        min_paragraphs: args.min_paragraphs,
    };

    let concurrency = args.concurrency.max(1);
    println!(
        "probe: {} targets, concurrency {}, mode {}",
        targets.len(),
        concurrency,
        if local_mode { "curated" } else { "upstream" }
    );

    let mut reports: Vec<ProbeReport> = Vec::with_capacity(targets.len());
    let mut stream = futures::stream::iter(targets.into_iter().map(|target| {
        let options = options.clone();
        async move { run_one(options, target).await }
    }))
    .buffer_unordered(concurrency);

    while let Some(report) = stream.next().await {
        let search_total: usize = report.probe.search.queries.iter().map(|q| q.count).sum();
        let class = report
            .probe
            .taxonomy
            .as_ref()
            .map(|taxonomy| format!("{} / {}", taxonomy.anchor, taxonomy.space))
            .unwrap_or_default();
        println!(
            "{:<12} {:<30} {:<20} {:>6} {:>7} {:>8}",
            report.status.label(),
            truncate(&report.probe.name, 30),
            truncate(&class, 20),
            search_total,
            report.probe.novel.chapter_count,
            report.probe.chapter.text_length
        );
        reports.push(report);
    }

    reports.sort_by(|left, right| {
        left.status
            .rank()
            .cmp(&right.status.rank())
            .then_with(|| left.probe.name.cmp(&right.probe.name))
    });

    let summary = Summary::from_reports(&reports);
    let matrix = Matrix {
        schema_version: SCHEMA_VERSION,
        generated_at: util::now_iso(),
        manifest_url: if local_mode {
            args.sources.to_string_lossy().to_string()
        } else {
            args.manifest.clone()
        },
        summary,
        results: reports,
    };

    util::write_json(&args.out, &matrix).await?;

    println!();
    println!(
        "summary: ready {}, degraded {}, gated {}, empty {}, blocked {}, unreachable {}, broken {} (total {})",
        matrix.summary.ready,
        matrix.summary.degraded,
        matrix.summary.gated,
        matrix.summary.empty,
        matrix.summary.blocked,
        matrix.summary.unreachable,
        matrix.summary.broken,
        matrix.summary.total
    );
    println!("wrote {}", args.out.display());

    print_table(&matrix);
    Ok(())
}

fn parse_only(value: Option<&str>) -> Vec<String> {
    value
        .unwrap_or("")
        .split(',')
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .collect()
}

fn selected(id: &str, name: &str, only: &[String]) -> bool {
    only.is_empty()
        || only
            .iter()
            .any(|value| value == &id.to_ascii_lowercase() || value == &name.to_ascii_lowercase())
}

fn load_local_targets(root: &Path, only: &[String]) -> Result<Vec<Target>> {
    let descriptors = validate::load_descriptors(root)?;
    let targets = descriptors
        .into_iter()
        .filter(|(descriptor, _)| selected(&descriptor.id, &descriptor.name, only))
        .map(|(descriptor, directory)| Target {
            id: descriptor.id.clone(),
            name: descriptor.name,
            site: descriptor.site,
            bundle_url: String::new(),
            bundle_path: Some(directory.join(&descriptor.bundle)),
            queries: if descriptor.probe.queries.is_empty() {
                DEFAULT_QUERIES
                    .iter()
                    .map(|value| value.to_string())
                    .collect()
            } else {
                descriptor.probe.queries
            },
        })
        .collect();
    Ok(targets)
}

async fn load_upstream_targets(
    client: &reqwest::Client,
    args: &ProbeArgs,
    only: &[String],
) -> Result<Vec<Target>> {
    let upstream: Vec<UpstreamPlugin> = util::read_json_url_or_file(client, &args.manifest).await?;
    let candidates: Vec<Candidate> =
        util::read_json_url_or_file(client, args.candidates.to_string_lossy().as_ref()).await?;

    let targets = candidates
        .into_iter()
        .filter(|candidate| {
            selected(
                &candidate.id,
                candidate.name.as_deref().unwrap_or(&candidate.id),
                only,
            )
        })
        .map(|candidate| {
            let entry = upstream
                .iter()
                .find(|plugin| plugin.id == candidate.id)
                .cloned()
                .or_else(|| {
                    candidate
                        .bundle_url
                        .as_ref()
                        .map(|bundle_url| UpstreamPlugin {
                            id: candidate.id.clone(),
                            name: candidate
                                .name
                                .clone()
                                .unwrap_or_else(|| candidate.id.clone()),
                            site: String::new(),
                            lang: "English".to_string(),
                            version: "0.0.0".to_string(),
                            url: bundle_url.clone(),
                            icon_url: None,
                            custom_js: None,
                            custom_css: None,
                        })
                });
            let (id, name, site, bundle_url) = match entry {
                Some(entry) => (entry.id, entry.name, entry.site, entry.url),
                None => (
                    candidate.id.clone(),
                    candidate
                        .name
                        .clone()
                        .unwrap_or_else(|| candidate.id.clone()),
                    String::new(),
                    String::new(),
                ),
            };
            Target {
                id,
                name,
                site,
                bundle_url,
                bundle_path: None,
                queries: if candidate.queries.is_empty() {
                    DEFAULT_QUERIES
                        .iter()
                        .map(|value| value.to_string())
                        .collect()
                } else {
                    candidate.queries
                },
            }
        })
        .collect();
    Ok(targets)
}

async fn run_one(options: ProbeOptions, target: Target) -> ProbeReport {
    let started = Instant::now();
    let checked_at = util::now_iso();

    if target.bundle_url.is_empty() && target.bundle_path.is_none() {
        return failure_report(
            target.id,
            target.name,
            target.site,
            String::new(),
            "source not found in upstream manifest and no bundleUrl was provided".to_string(),
            checked_at,
        );
    }

    let bundle_path = match &target.bundle_path {
        Some(path) => match tokio::fs::canonicalize(path).await {
            Ok(path) => Some(path.to_string_lossy().to_string()),
            Err(error) => {
                return failure_report(
                    target.id,
                    target.name,
                    target.site,
                    String::new(),
                    format!("bundle {}: {error}", path.display()),
                    checked_at,
                )
            }
        },
        None => None,
    };

    let request = serde_json::json!({
        "id": target.id,
        "name": target.name,
        "site": target.site,
        "bundleUrl": target.bundle_url,
        "bundlePath": bundle_path,
        "queries": target.queries,
        "timeoutMs": options.timeout_secs * 1000,
    });

    match run_node(&options, &target.id, &request).await {
        Ok(mut raw) => {
            raw.latency_ms = started.elapsed().as_millis() as u64;
            apply_taxonomy(&mut raw, &options);
            evaluate(raw, &options, checked_at)
        }
        Err(error) => failure_report(
            target.id,
            target.name,
            target.site,
            target.bundle_url,
            format!("{error:#}"),
            checked_at,
        ),
    }
}

fn apply_taxonomy(raw: &mut RawProbe, options: &ProbeOptions) {
    let mut labels = raw
        .novel
        .genres
        .as_deref()
        .map(split_labels)
        .unwrap_or_default();
    if let Some(word) = &raw.novel.word {
        if let Some(tags) = word.get("tags").and_then(|value| value.as_array()) {
            labels.extend(
                tags.iter()
                    .filter_map(|value| value.as_str().map(str::to_string)),
            );
        }
        if let Some(genres) = word.get("genres").and_then(|value| value.as_str()) {
            labels.extend(split_labels(genres));
        }
    }
    if labels.is_empty() {
        return;
    }

    let crosswalk = match validate::load_crosswalk(&options.plugins, &raw.id, &options.taxonomy) {
        Ok(Some(crosswalk)) => crosswalk,
        Ok(None) => {
            raw.taxonomy = Some(TaxonomyCheck {
                error: Some(format!("no crosswalk for '{}'", raw.id)),
                ..TaxonomyCheck::default()
            });
            return;
        }
        Err(error) => {
            raw.taxonomy = Some(TaxonomyCheck {
                error: Some(format!("{error:#}")),
                ..TaxonomyCheck::default()
            });
            return;
        }
    };

    match map_raw(&labels, &options.taxonomy, &crosswalk) {
        Ok(mapped) => {
            raw.taxonomy = Some(TaxonomyCheck {
                anchor: mapped.anchor,
                tags: mapped.tags,
                space: mapped.space,
                error: None,
            });
        }
        Err(error) => {
            raw.taxonomy = Some(TaxonomyCheck {
                error: Some(error),
                ..TaxonomyCheck::default()
            });
        }
    }
}

async fn run_node(
    options: &ProbeOptions,
    source_id: &str,
    request: &serde_json::Value,
) -> Result<RawProbe> {
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir();
    let safe_id = source_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    let request_path = dir.join(format!(
        "word-probe-{}-{}-{}-request.json",
        std::process::id(),
        counter,
        safe_id
    ));
    let result_path = dir.join(format!(
        "word-probe-{}-{}-{}-result.json",
        std::process::id(),
        counter,
        safe_id
    ));

    let request_text = serde_json::to_string_pretty(request)?;
    tokio::fs::write(&request_path, request_text)
        .await
        .with_context(|| format!("write {}", request_path.display()))?;

    let mut command = tokio::process::Command::new("node");
    command
        .arg(&options.runner)
        .arg("--request")
        .arg(&request_path)
        .arg("--out")
        .arg(&result_path)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    let child = command
        .spawn()
        .context("spawn node; install Node.js 22+ or pass --runner")?;

    let wait = tokio::time::timeout(
        Duration::from_secs(options.timeout_secs + 45),
        child.wait_with_output(),
    )
    .await;

    let output = match wait {
        Ok(result) => result.context("wait for node")?,
        Err(_) => {
            let _ = tokio::fs::remove_file(&request_path).await;
            let _ = tokio::fs::remove_file(&result_path).await;
            anyhow::bail!("probe timed out after {}s", options.timeout_secs + 45);
        }
    };

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();

    if !output.status.success() {
        let detail = if !stderr.is_empty() { stderr } else { stdout };
        let _ = tokio::fs::remove_file(&request_path).await;
        let _ = tokio::fs::remove_file(&result_path).await;
        anyhow::bail!(
            "runner exited with {}{}",
            output.status,
            if detail.is_empty() {
                String::new()
            } else {
                format!(": {}", truncate(&detail, 500))
            }
        );
    }

    let result_text = tokio::fs::read_to_string(&result_path)
        .await
        .with_context(|| {
            format!(
                "runner did not write {} (stderr: {})",
                result_path.display(),
                truncate(&stderr, 500)
            )
        })?;

    let _ = tokio::fs::remove_file(&request_path).await;
    let _ = tokio::fs::remove_file(&result_path).await;

    serde_json::from_str(&result_text).context("parse runner result")
}

fn evaluate(raw: RawProbe, options: &ProbeOptions, checked_at: String) -> ProbeReport {
    let search_total: usize = raw.search.queries.iter().map(|query| query.count).sum();
    let search_has_error =
        raw.search.error.is_some() || raw.search.queries.iter().any(|query| query.error.is_some());
    let novel_ok = raw.novel.ok && raw.novel.chapter_count > 0;
    let chapter_ok = raw.chapter.ok
        && raw.chapter.text_length >= options.min_chapter_chars
        && raw.chapter.paragraphs >= options.min_paragraphs;

    let gated = raw
        .site_check
        .markers
        .iter()
        .any(|marker| util::is_strong_marker(marker))
        || raw.network.iter().any(|event| {
            event
                .markers
                .iter()
                .any(|marker| util::is_strong_marker(marker))
        })
        || raw
            .network
            .iter()
            .any(|event| matches!(event.status, Some(403 | 429 | 503)))
        || matches!(raw.site_check.status, Some(403 | 429 | 503));

    let blocked = raw.errors.iter().any(|error| {
        let lower = error.to_ascii_lowercase();
        lower.contains("authentication required")
            || lower.contains("login required")
            || lower.contains("log in via webview")
            || lower.contains("paywall")
    });

    let network_error = raw.errors.iter().any(|error| is_network_error(error))
        || raw
            .site_check
            .error
            .as_deref()
            .map(is_network_error)
            .unwrap_or(false);

    let (status, reason) = if search_total > 0 && novel_ok && chapter_ok {
        (
            ProbeStatus::Ready,
            format!(
                "{} search results; {} chapters; {} chars / {} paragraphs",
                search_total,
                raw.novel.chapter_count,
                raw.chapter.text_length,
                raw.chapter.paragraphs
            ),
        )
    } else if raw.plugin.is_none() {
        (
            ProbeStatus::Broken,
            "plugin failed to load in the headless runtime".to_string(),
        )
    } else if gated {
        (
            ProbeStatus::Gated,
            "site returned a challenge, rate-limit or access-denied page".to_string(),
        )
    } else if blocked {
        (
            ProbeStatus::Blocked,
            "source requires authentication or a subscription".to_string(),
        )
    } else if search_total == 0 && raw.search.ok && !search_has_error {
        if !raw.site_check.ok && raw.site_check.error.is_some() && network_error {
            (
                ProbeStatus::Unreachable,
                "site check failed and every query returned nothing".to_string(),
            )
        } else {
            (
                ProbeStatus::Empty,
                "every probe query returned zero results".to_string(),
            )
        }
    } else if search_total > 0 && novel_ok && raw.chapter.ok {
        (
            ProbeStatus::Degraded,
            format!(
                "chapter text is thin ({} chars / {} paragraphs; need {} / {})",
                raw.chapter.text_length,
                raw.chapter.paragraphs,
                options.min_chapter_chars,
                options.min_paragraphs
            ),
        )
    } else if search_total > 0 && novel_ok && network_error {
        (
            ProbeStatus::Unreachable,
            "network error while reading a chapter".to_string(),
        )
    } else if search_total > 0 && novel_ok {
        (
            ProbeStatus::Broken,
            "search worked but chapter parsing failed".to_string(),
        )
    } else if search_total > 0 {
        (
            ProbeStatus::Broken,
            "search worked but novel parsing failed".to_string(),
        )
    } else if network_error {
        (
            ProbeStatus::Unreachable,
            "source could not be reached".to_string(),
        )
    } else {
        (
            ProbeStatus::Broken,
            "probe did not complete a search".to_string(),
        )
    };

    let mut notes = Vec::new();
    if !raw.search.ok && raw.search.error.is_some() {
        notes.push("search did not complete".to_string());
    }
    if !raw.novel.ok {
        notes.push("novel metadata unavailable".to_string());
    }
    if raw.chapter.ok && !chapter_ok {
        notes.push(format!(
            "chapter below readability threshold ({} chars, {} paragraphs)",
            raw.chapter.text_length, raw.chapter.paragraphs
        ));
    }
    if !raw.site_check.ok {
        notes.push("site check failed; plugin result was used".to_string());
    }
    if raw
        .novel
        .word
        .as_ref()
        .map(|value| !value.is_null())
        .unwrap_or(false)
    {
        notes.push("source reports WORD metadata".to_string());
    }
    if let Some(taxonomy) = &raw.taxonomy {
        if let Some(error) = &taxonomy.error {
            notes.push(format!("taxonomy: {error}"));
        } else {
            notes.push(format!(
                "taxonomy: {} / {} ({} tags)",
                taxonomy.anchor,
                taxonomy.space,
                taxonomy.tags.len()
            ));
        }
    }

    ProbeReport {
        probe: raw,
        checked_at,
        status,
        status_reason: reason,
        notes,
    }
}

fn failure_report(
    id: String,
    name: String,
    site: String,
    bundle_url: String,
    error: String,
    checked_at: String,
) -> ProbeReport {
    let status = if is_network_error(&error) {
        ProbeStatus::Unreachable
    } else {
        ProbeStatus::Broken
    };
    let raw = RawProbe {
        id: id.clone(),
        name: name.clone(),
        site,
        bundle_url,
        errors: vec![error.clone()],
        ..RawProbe::default()
    };
    ProbeReport {
        probe: raw,
        checked_at,
        status,
        status_reason: error,
        notes: vec!["probe process failed".to_string()],
    }
}

fn is_network_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "timeout",
        "timed out",
        "fetch failed",
        "enotfound",
        "econn",
        "connection refused",
        "connection reset",
        "network",
        "dns",
        "certificate",
        "tls",
        "socket",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn truncate(value: &str, max_chars: usize) -> String {
    let mut result = String::new();
    for ch in value.chars().take(max_chars) {
        result.push(ch);
    }
    if value.chars().count() > max_chars {
        result.push('…');
    }
    result
}

fn print_table(matrix: &Matrix) {
    println!();
    println!(
        "{:<12} {:<30} {:<20} {:>8} {:>8} {:>9} {:>7}",
        "STATUS", "SOURCE", "ANCHOR", "RESULTS", "CHAPTERS", "CHARS", "PARAS"
    );
    for report in &matrix.results {
        let search_total: usize = report.probe.search.queries.iter().map(|q| q.count).sum();
        let class = report
            .probe
            .taxonomy
            .as_ref()
            .map(|taxonomy| {
                if taxonomy.error.is_some() {
                    "error".to_string()
                } else {
                    format!("{} / {}", taxonomy.anchor, taxonomy.space)
                }
            })
            .unwrap_or_default();
        println!(
            "{:<12} {:<30} {:<20} {:>8} {:>8} {:>9} {:>7}",
            report.status.label(),
            truncate(&report.probe.name, 30),
            truncate(&class, 20),
            search_total,
            report.probe.novel.chapter_count,
            report.probe.chapter.text_length,
            report.probe.chapter.paragraphs
        );
    }
}
