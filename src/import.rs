use crate::model::*;
use crate::util;
use anyhow::{Context, Result};
use clap::Args;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Args)]
pub struct ImportArgs {
    /// Upstream manifest URL or a local JSON file.
    #[arg(
        long,
        default_value = "https://raw.githubusercontent.com/LNReader/lnreader-plugins/plugins/v3.0.0/.dist/plugins.min.json"
    )]
    pub manifest: String,

    /// Upstream plugin id.
    #[arg(long)]
    pub id: String,

    /// Directory that contains one subdirectory per source.
    #[arg(long, default_value = "sources")]
    pub out_root: PathBuf,

    /// Directory that contains per-source crosswalk directories.
    #[arg(long, default_value = "plugins")]
    pub plugins: PathBuf,

    /// Tier: a, b, c or d.
    #[arg(long, default_value = "c")]
    pub tier: String,

    /// Comma-separated search queries used by the probe.
    #[arg(long, default_value = "reincarnation,romance,system")]
    pub queries: String,

    /// Enable the source by default even when its tier is C or D.
    #[arg(long, conflicts_with = "disabled")]
    pub enabled: bool,

    /// Disable the source by default.
    #[arg(long)]
    pub disabled: bool,

    /// The source needs a cookie or WebView verification before use.
    #[arg(long)]
    pub needs_verification: bool,

    /// Human-readable hint shown by the app when verification is needed.
    #[arg(long)]
    pub verification_hint: Option<String>,

    /// The source implements optional WORD metadata (`word` on parseNovel).
    #[arg(long)]
    pub word_metadata: bool,

    /// Mark the source as cookie-dependent.
    #[arg(long)]
    pub requires_cookies: bool,

    /// Overwrite an existing source directory.
    #[arg(long)]
    pub force: bool,
}

pub async fn run(args: ImportArgs) -> Result<()> {
    let client = util::http_client(60)?;
    let upstream: Vec<UpstreamPlugin> =
        util::read_json_url_or_file(&client, &args.manifest).await?;
    let entry = upstream
        .iter()
        .find(|plugin| plugin.id.eq_ignore_ascii_case(&args.id))
        .with_context(|| format!("plugin '{}' not found in {}", args.id, args.manifest))?
        .clone();

    util::validate_source_id(&entry.id)?;

    let tier = match args.tier.trim().to_ascii_lowercase().as_str() {
        "a" => Tier::A,
        "b" => Tier::B,
        "c" => Tier::C,
        "d" => Tier::D,
        other => anyhow::bail!("invalid tier '{other}'; use a, b, c or d"),
    };

    let source_dir = args.out_root.join(&entry.id);
    let bundle_path = source_dir.join("bundle.js");
    if bundle_path.exists() && !args.force {
        anyhow::bail!(
            "{} already exists; pass --force to overwrite",
            bundle_path.display()
        );
    }

    let response = client
        .get(&entry.url)
        .send()
        .await
        .with_context(|| format!("download {}", entry.url))?;
    anyhow::ensure!(
        response.status().is_success(),
        "download {} returned {}",
        entry.url,
        response.status()
    );
    let bytes = response.bytes().await.context("read bundle")?;
    anyhow::ensure!(
        bytes.len() < 5 * 1024 * 1024,
        "bundle is unexpectedly large ({} bytes)",
        bytes.len()
    );

    tokio::fs::create_dir_all(&source_dir).await?;
    tokio::fs::write(&bundle_path, &bytes).await?;

    let queries: Vec<String> = args
        .queries
        .split(',')
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect();

    let enabled_by_default = if args.disabled {
        false
    } else if args.enabled {
        true
    } else {
        matches!(tier, Tier::A | Tier::B)
    };

    let descriptor = SourceDescriptor {
        id: entry.id.clone(),
        name: entry.name.clone(),
        version: entry.version.clone(),
        language: util::plugin_language(&entry.lang),
        site: entry.site.clone(),
        mirrors: Vec::new(),
        bundle: "bundle.js".to_string(),
        tier,
        enabled_by_default,
        requires_cookies: args.requires_cookies,
        rate_limit_ms: 750,
        word_metadata: args.word_metadata,
        needs_verification: args.needs_verification,
        verification_hint: args.verification_hint,
        challenge_markers: util::STRONG_CHALLENGE_MARKERS
            .iter()
            .map(|value| (*value).to_string())
            .collect(),
        probe: ProbeConfig {
            queries,
            expect_title: None,
            min_chapter_chars: None,
            min_paragraphs: None,
        },
        attribution: Some(Attribution {
            source: "LNReader plugins".to_string(),
            license: "MIT".to_string(),
            upstream: Some(entry.url.clone()),
        }),
    };

    let toml_text = toml::to_string_pretty(&descriptor).context("serialize source.toml")?;
    tokio::fs::write(source_dir.join("source.toml"), toml_text).await?;

    let notice = format!(
        "This source bundle was imported from LNReader plugins.\n\n\
         Source: {}\n\
         Upstream bundle: {}\n\
         Upstream version: {}\n\
         Imported: {}\n\
         License: MIT\n\n\
         The WORD toolchain does not claim authorship of this plugin code.\n\
         Upstream: https://github.com/LNReader/lnreader-plugins\n",
        entry.name,
        entry.url,
        entry.version,
        util::now_iso()
    );
    tokio::fs::write(source_dir.join("NOTICE"), notice).await?;

    write_default_crosswalk(&args.plugins, &entry.id).await?;

    println!(
        "imported {} ({}) -> {} ({} bytes)",
        entry.name,
        entry.version,
        source_dir.display(),
        bytes.len()
    );
    println!("next: cargo run -- probe --only {}", entry.id);
    println!("then: cargo run -- build");
    Ok(())
}

async fn write_default_crosswalk(plugins: &Path, id: &str) -> Result<()> {
    let directory = plugins.join("english").join(id);
    let path = directory.join("crosswalk.json");
    if path.exists() {
        return Ok(());
    }
    tokio::fs::create_dir_all(&directory).await?;
    let crosswalk = serde_json::json!({
        "pluginId": id,
        "match": { "caseInsensitive": true, "trim": true },
        "rules": [
            { "raw": "*", "tags": ["unsorted"] }
        ]
    });
    util::write_json(&path, &crosswalk).await?;
    println!("created default crosswalk {}", path.display());
    Ok(())
}
