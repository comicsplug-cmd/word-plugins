use crate::model::*;
use crate::util;
use crate::validate;
use anyhow::{Context, Result};
use clap::Args;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Args)]
pub struct BuildArgs {
    /// Directory containing one subdirectory per source.
    #[arg(long, default_value = "sources")]
    pub sources: PathBuf,

    /// Directory containing per-source crosswalk directories.
    #[arg(long, default_value = "plugins")]
    pub plugins: PathBuf,

    /// Canonical taxonomy file.
    #[arg(long, default_value = "taxonomy/master.json")]
    pub taxonomy: PathBuf,

    /// Latest probe matrix used to attach health state to each source.
    #[arg(long, default_value = "matrix/latest.json")]
    pub matrix: PathBuf,

    /// Output directory for the manifest, taxonomy and bundles.
    #[arg(long, default_value = "dist")]
    pub out: PathBuf,

    /// Public base URL for bundles and metadata.
    #[arg(
        long,
        default_value = "https://raw.githubusercontent.com/comicsplug-cmd/word-plugins/main/dist"
    )]
    pub base_url: String,

    /// Pack version written to the manifest.
    #[arg(long, default_value = "0.2.1")]
    pub pack_version: String,
}

pub async fn run(args: BuildArgs) -> Result<()> {
    let taxonomy = validate::load_taxonomy(&args.taxonomy)?;
    let descriptors = validate::load_descriptors(&args.sources)?;
    anyhow::ensure!(
        !descriptors.is_empty(),
        "no sources found in {}",
        args.sources.display()
    );

    let matrix = read_matrix(&args.matrix)?;
    let base_url = args.base_url.trim_end_matches('/').to_string();

    let bundle_dir = args.out.join("bundles");
    let crosswalk_dir = args.out.join("crosswalks");
    reset_directory(&bundle_dir).await?;
    reset_directory(&crosswalk_dir).await?;

    let taxonomy_bytes = tokio::fs::read(&args.taxonomy)
        .await
        .with_context(|| format!("read {}", args.taxonomy.display()))?;
    tokio::fs::write(args.out.join("taxonomy.json"), &taxonomy_bytes).await?;
    let taxonomy_asset = ManifestAsset {
        url: format!("{base_url}/taxonomy.json"),
        sha256: util::sha256_hex(&taxonomy_bytes),
        size: taxonomy_bytes.len() as u64,
    };

    let mut manifest_sources = Vec::new();
    for (descriptor, directory) in descriptors {
        let crosswalk = validate::load_crosswalk(&args.plugins, &descriptor.id, &taxonomy)?
            .with_context(|| {
                format!(
                    "source '{}' has no crosswalk under {}",
                    descriptor.id,
                    args.plugins.display()
                )
            })?;
        let crosswalk_path = validate::find_crosswalk(&args.plugins, &descriptor.id)?
            .expect("crosswalk path exists after load");
        let crosswalk_bytes = tokio::fs::read(&crosswalk_path)
            .await
            .with_context(|| format!("read {}", crosswalk_path.display()))?;
        let crosswalk_name = format!("{}.json", descriptor.id);
        tokio::fs::write(crosswalk_dir.join(&crosswalk_name), &crosswalk_bytes).await?;
        let crosswalk_sha = util::sha256_hex(&crosswalk_bytes);

        let bundle_path = directory.join(&descriptor.bundle);
        let bytes = tokio::fs::read(&bundle_path)
            .await
            .with_context(|| format!("read {}", bundle_path.display()))?;
        anyhow::ensure!(!bytes.is_empty(), "{} bundle is empty", descriptor.id);
        anyhow::ensure!(
            bytes.len() < 5 * 1024 * 1024,
            "{} bundle is unexpectedly large",
            descriptor.id
        );

        let sha256 = util::sha256_hex(&bytes);
        let output_name = format!("{}.js", descriptor.id);
        tokio::fs::write(bundle_dir.join(&output_name), &bytes).await?;

        let report = matrix.as_ref().and_then(|matrix| {
            matrix
                .results
                .iter()
                .find(|report| report.probe.id == descriptor.id)
        });
        let status = report
            .map(|report| report.status.label().to_string())
            .unwrap_or_else(|| "unknown".to_string());
        let needs_verification =
            descriptor.needs_verification || matches!(status.as_str(), "gated" | "blocked");
        let status_reason = report
            .map(|report| report.status_reason.clone())
            .or_else(|| descriptor.verification_hint.clone())
            .unwrap_or_default();

        println!(
            "{:<24} {:<8} {:<10} {:>8} bytes  {}",
            descriptor.id,
            descriptor.version,
            status,
            bytes.len(),
            sha256
        );

        manifest_sources.push(ManifestSource {
            id: descriptor.id,
            name: descriptor.name,
            version: descriptor.version,
            language: descriptor.language,
            site: descriptor.site,
            mirrors: descriptor.mirrors,
            bundle: format!("bundles/{output_name}"),
            bundle_url: format!("{base_url}/bundles/{output_name}"),
            sha256,
            size: bytes.len() as u64,
            crosswalk_url: format!("{base_url}/crosswalks/{crosswalk_name}"),
            crosswalk_sha256: crosswalk_sha,
            tier: descriptor.tier,
            enabled_by_default: descriptor.enabled_by_default,
            requires_cookies: descriptor.requires_cookies,
            word_metadata: descriptor.word_metadata,
            rate_limit_ms: descriptor.rate_limit_ms,
            status,
            status_reason,
            last_checked: report.map(|report| report.checked_at.clone()),
            needs_verification,
            verification_hint: descriptor.verification_hint,
            challenge_markers: descriptor.challenge_markers,
        });
        let _ = crosswalk;
    }

    anyhow::ensure!(
        !manifest_sources.is_empty(),
        "no valid source descriptors found in {}",
        args.sources.display()
    );
    manifest_sources.sort_by(|left, right| left.id.cmp(&right.id));

    let manifest = Manifest {
        schema_version: SCHEMA_VERSION,
        pack_version: args.pack_version,
        generated_at: util::now_iso(),
        taxonomy_version: taxonomy.version.to_string(),
        base_url,
        taxonomy: taxonomy_asset,
        sources: manifest_sources,
    };

    let manifest_path = args.out.join("sources.manifest.json");
    util::write_json(&manifest_path, &manifest).await?;

    let manifest_bytes = tokio::fs::read(&manifest_path).await?;
    let manifest_sha = util::sha256_hex(&manifest_bytes);
    tokio::fs::write(
        args.out.join("sources.manifest.sha256"),
        format!("{manifest_sha}  sources.manifest.json\n"),
    )
    .await?;

    println!();
    println!(
        "built {} sources -> {} (manifest sha256 {})",
        manifest.sources.len(),
        manifest_path.display(),
        manifest_sha
    );
    println!("base url: {}", manifest.base_url);
    Ok(())
}

fn read_matrix(path: &Path) -> Result<Option<Matrix>> {
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let matrix: Matrix =
        serde_json::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
    Ok(Some(matrix))
}

async fn reset_directory(path: &Path) -> Result<()> {
    if path.exists() {
        tokio::fs::remove_dir_all(path)
            .await
            .with_context(|| format!("remove {}", path.display()))?;
    }
    tokio::fs::create_dir_all(path)
        .await
        .with_context(|| format!("create {}", path.display()))?;
    Ok(())
}
