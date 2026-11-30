use crate::model::*;
use crate::util;
use crate::validate;
use anyhow::Result;
use clap::Args;
use futures::StreamExt;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug, Clone, Args)]
pub struct DomainsArgs {
    /// Directory containing one subdirectory per source.
    #[arg(long, default_value = "sources")]
    pub sources: PathBuf,

    /// Where to write the domain report.
    #[arg(long, default_value = "matrix/domains.json")]
    pub out: PathBuf,

    /// HTTP timeout, in seconds.
    #[arg(long, default_value_t = 25)]
    pub timeout_secs: u64,

    /// Exit non-zero when a source looks like it moved.
    #[arg(long)]
    pub fail_on_move: bool,
}

pub async fn run(args: DomainsArgs) -> Result<()> {
    let descriptors: Vec<SourceDescriptor> = validate::load_descriptors(&args.sources)?
        .into_iter()
        .map(|(descriptor, _)| descriptor)
        .collect();
    anyhow::ensure!(
        !descriptors.is_empty(),
        "no source descriptors found in {}",
        args.sources.display()
    );

    let client = util::http_client(args.timeout_secs)?;
    let mut stream = futures::stream::iter(descriptors.into_iter().map(|descriptor| {
        let client = client.clone();
        async move { check_domain(&client, descriptor).await }
    }))
    .buffer_unordered(4);

    let mut checks = Vec::new();
    while let Some(check) = stream.next().await {
        println!(
            "{:<9} {:<28} {:>4} {}",
            if check.move_candidate {
                "MOVED"
            } else if check.ok {
                "ok"
            } else {
                "FAIL"
            },
            check.id,
            check
                .status
                .map(|status| status.to_string())
                .unwrap_or_else(|| "-".to_string()),
            check
                .moved_to
                .as_deref()
                .or(check.error.as_deref())
                .unwrap_or("")
        );
        checks.push(check);
    }

    checks.sort_by(|left, right| left.id.cmp(&right.id));
    let report = DomainReport {
        schema_version: SCHEMA_VERSION,
        checked_at: util::now_iso(),
        sources: checks,
    };
    util::write_json(&args.out, &report).await?;

    let moved = report
        .sources
        .iter()
        .filter(|check| check.move_candidate)
        .count();
    let failed = report.sources.iter().filter(|check| !check.ok).count();
    println!();
    println!(
        "checked {} sources: {} moved, {} failed -> {}",
        report.sources.len(),
        moved,
        failed,
        args.out.display()
    );

    if args.fail_on_move && moved > 0 {
        anyhow::bail!(
            "{moved} source(s) look like they moved; review {}",
            args.out.display()
        );
    }
    Ok(())
}

async fn check_domain(client: &reqwest::Client, descriptor: SourceDescriptor) -> DomainCheck {
    let started = Instant::now();
    let mut check = DomainCheck {
        id: descriptor.id.clone(),
        name: descriptor.name.clone(),
        site: descriptor.site.clone(),
        ..DomainCheck::default()
    };

    let response = match client.get(&descriptor.site).send().await {
        Ok(response) => response,
        Err(error) => {
            check.error = Some(format!("{error:#}"));
            check.latency_ms = started.elapsed().as_millis() as u64;
            return check;
        }
    };

    let status = response.status();
    let final_url = response.url().to_string();
    let bytes = match response.bytes().await {
        Ok(bytes) => bytes,
        Err(error) => {
            check.status = Some(status.as_u16());
            check.error = Some(format!("read body: {error:#}"));
            check.latency_ms = started.elapsed().as_millis() as u64;
            return check;
        }
    };
    let html = String::from_utf8_lossy(&bytes);
    let markers = util::detect_challenge_markers(&html);
    let strong_markers = markers.iter().any(|marker| util::is_strong_marker(marker));
    let host_changed = util::host_of(&descriptor.site) != util::host_of(&final_url);
    let moved_to = if host_changed {
        Some(final_url.clone())
    } else {
        None
    };

    check.status = Some(status.as_u16());
    check.ok = status.is_success() && !strong_markers;
    check.final_url = Some(final_url.clone());
    check.redirected = normalize_url(&descriptor.site) != normalize_url(&final_url);
    check.host_changed = host_changed;
    check.moved_to = moved_to;
    check.title = util::html_title(&html);
    check.markers = markers;
    check.move_candidate = host_changed && status.is_success() && !strong_markers;
    check.latency_ms = started.elapsed().as_millis() as u64;
    check
}

fn normalize_url(value: &str) -> String {
    value.trim_end_matches('/').to_string()
}
