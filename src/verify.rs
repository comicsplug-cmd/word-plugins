use crate::model::*;
use crate::util;
use anyhow::{Context, Result};
use clap::Args;
use std::path::PathBuf;

#[derive(Debug, Clone, Args)]
pub struct VerifyArgs {
    /// Manifest to verify.
    #[arg(long, default_value = "dist/sources.manifest.json")]
    pub manifest: PathBuf,

    /// Verify local files under this directory instead of downloading URLs.
    #[arg(long)]
    pub local_root: Option<PathBuf>,

    /// Where to write the verification report.
    #[arg(long, default_value = "dist/sources.verify.json")]
    pub out: PathBuf,
}

struct Asset {
    kind: &'static str,
    id: String,
    url: String,
    local: PathBuf,
    expected_sha256: String,
    expected_size: Option<u64>,
}

pub async fn run(args: VerifyArgs) -> Result<()> {
    let manifest_text = tokio::fs::read_to_string(&args.manifest)
        .await
        .with_context(|| format!("read {}", args.manifest.display()))?;
    let manifest: Manifest = serde_json::from_str(&manifest_text)
        .with_context(|| format!("parse {}", args.manifest.display()))?;

    let mut assets = vec![Asset {
        kind: "taxonomy",
        id: format!("taxonomy-v{}", manifest.taxonomy_version),
        url: manifest.taxonomy.url.clone(),
        local: PathBuf::from("taxonomy.json"),
        expected_sha256: manifest.taxonomy.sha256.clone(),
        expected_size: Some(manifest.taxonomy.size),
    }];

    for source in &manifest.sources {
        assets.push(Asset {
            kind: "bundle",
            id: source.id.clone(),
            url: source.bundle_url.clone(),
            local: PathBuf::from(&source.bundle),
            expected_sha256: source.sha256.clone(),
            expected_size: Some(source.size),
        });
        assets.push(Asset {
            kind: "crosswalk",
            id: source.id.clone(),
            url: source.crosswalk_url.clone(),
            local: PathBuf::from("crosswalks").join(format!("{}.json", source.id)),
            expected_sha256: source.crosswalk_sha256.clone(),
            expected_size: None,
        });
    }

    let client = util::http_client(60)?;
    let mut results = Vec::new();
    for asset in assets {
        let bytes_result: Result<Vec<u8>> = if let Some(root) = &args.local_root {
            let path = root.join(&asset.local);
            tokio::fs::read(&path)
                .await
                .with_context(|| format!("read {}", path.display()))
        } else {
            async {
                let response = client
                    .get(&asset.url)
                    .send()
                    .await
                    .with_context(|| format!("fetch {}", asset.url))?;
                anyhow::ensure!(
                    response.status().is_success(),
                    "{} returned {}",
                    asset.url,
                    response.status()
                );
                response
                    .bytes()
                    .await
                    .map(|bytes| bytes.to_vec())
                    .context("read asset body")
            }
            .await
        };

        let mut entry = VerifyAsset {
            kind: asset.kind.to_string(),
            id: asset.id.clone(),
            url: asset.url.clone(),
            expected_sha256: asset.expected_sha256.clone(),
            actual_sha256: None,
            ok: false,
            error: None,
        };

        match bytes_result {
            Ok(bytes) => {
                let actual = util::sha256_hex(&bytes);
                let size_ok = asset
                    .expected_size
                    .is_none_or(|expected| expected == bytes.len() as u64);
                entry.ok = actual.eq_ignore_ascii_case(&asset.expected_sha256) && size_ok;
                entry.actual_sha256 = Some(actual);
                if !entry.ok {
                    entry.error = Some(if size_ok {
                        "sha256 mismatch".to_string()
                    } else {
                        format!(
                            "size mismatch (expected {} bytes, got {} bytes)",
                            asset.expected_size.unwrap_or_default(),
                            bytes.len()
                        )
                    });
                }
            }
            Err(error) => {
                entry.error = Some(format!("{error:#}"));
            }
        }

        println!(
            "{:<8} {:<10} {:<28} {}",
            if entry.ok { "ok" } else { "FAIL" },
            entry.kind,
            entry.id,
            entry.error.as_deref().unwrap_or("hash matched")
        );
        results.push(entry);
    }

    let ok = results.iter().all(|entry| entry.ok);
    let report = VerifyReport {
        checked_at: util::now_iso(),
        manifest: args.manifest.to_string_lossy().to_string(),
        ok,
        assets: results,
    };
    util::write_json(&args.out, &report).await?;

    if !ok {
        let failed = report.assets.iter().filter(|entry| !entry.ok).count();
        anyhow::bail!(
            "{} of {} assets failed verification; see {}",
            failed,
            report.assets.len(),
            args.out.display()
        );
    }

    println!(
        "verified {} assets from {}",
        report.assets.len(),
        args.manifest.display()
    );
    Ok(())
}
