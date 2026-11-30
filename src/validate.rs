use anyhow::{Context, Result};
use clap::Args;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use word_taxonomy::{validate_crosswalk, validate_taxonomy, Crosswalk, Taxonomy};

use crate::model::SourceDescriptor;
use crate::util;

#[derive(Debug, Clone, Args)]
pub struct ValidateArgs {
    /// Canonical taxonomy file.
    #[arg(long, default_value = "taxonomy/master.json")]
    pub taxonomy: PathBuf,

    /// Root containing per-source crosswalk directories.
    #[arg(long, default_value = "plugins")]
    pub plugins: PathBuf,

    /// Root containing one directory per source.
    #[arg(long, default_value = "sources")]
    pub sources: PathBuf,
}

pub fn load_taxonomy(path: &Path) -> Result<Taxonomy> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("read taxonomy {}", path.display()))?;
    let taxonomy: Taxonomy = serde_json::from_str(&text)
        .with_context(|| format!("parse taxonomy {}", path.display()))?;
    validate_taxonomy(&taxonomy).map_err(|error| anyhow::anyhow!("{}: {error}", path.display()))?;
    Ok(taxonomy)
}

pub fn find_crosswalk(root: &Path, id: &str) -> Result<Option<PathBuf>> {
    if !root.exists() {
        return Ok(None);
    }
    let mut directories = vec![root.to_path_buf()];
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(&directory)
            .with_context(|| format!("read {}", directory.display()))?
        {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                directories.push(path);
            } else if path
                .file_name()
                .is_some_and(|name| name == "crosswalk.json")
                && path
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|name| name == id)
            {
                return Ok(Some(path));
            }
        }
    }
    Ok(None)
}

pub fn load_crosswalk(root: &Path, id: &str, taxonomy: &Taxonomy) -> Result<Option<Crosswalk>> {
    let Some(path) = find_crosswalk(root, id)? else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("read crosswalk {}", path.display()))?;
    let crosswalk: Crosswalk = serde_json::from_str(&text)
        .with_context(|| format!("parse crosswalk {}", path.display()))?;
    anyhow::ensure!(
        crosswalk.plugin_id == id,
        "{} declares pluginId '{}' but lives under '{}'",
        path.display(),
        crosswalk.plugin_id,
        id
    );
    validate_crosswalk(taxonomy, &crosswalk)
        .map_err(|error| anyhow::anyhow!("{}: {error}", path.display()))?;
    Ok(Some(crosswalk))
}

pub fn validate_descriptor(descriptor: &SourceDescriptor, directory: &Path) -> Result<()> {
    util::validate_source_id(&descriptor.id)?;
    anyhow::ensure!(
        directory
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name == descriptor.id),
        "{} declares id '{}'",
        directory.display(),
        descriptor.id
    );
    anyhow::ensure!(
        util::is_http_url(&descriptor.site),
        "{} has invalid site '{}'",
        descriptor.id,
        descriptor.site
    );
    anyhow::ensure!(
        !descriptor.name.trim().is_empty(),
        "{} has an empty name",
        descriptor.id
    );
    anyhow::ensure!(
        !descriptor.version.trim().is_empty(),
        "{} has an empty version",
        descriptor.id
    );
    anyhow::ensure!(
        !descriptor.language.trim().is_empty(),
        "{} has an empty language",
        descriptor.id
    );

    let bundle_relative = Path::new(&descriptor.bundle);
    anyhow::ensure!(
        !bundle_relative.is_absolute()
            && !bundle_relative
                .components()
                .any(|component| matches!(component, Component::ParentDir)),
        "{} has unsafe bundle path '{}'",
        descriptor.id,
        descriptor.bundle
    );
    let bundle_path = directory.join(bundle_relative);
    let metadata = std::fs::metadata(&bundle_path)
        .with_context(|| format!("read bundle {}", bundle_path.display()))?;
    anyhow::ensure!(
        metadata.is_file(),
        "{} is not a file",
        bundle_path.display()
    );
    anyhow::ensure!(
        metadata.len() > 0 && metadata.len() < 5 * 1024 * 1024,
        "{} has an unexpected size ({} bytes)",
        bundle_path.display(),
        metadata.len()
    );
    Ok(())
}

pub fn load_descriptors(root: &Path) -> Result<Vec<(SourceDescriptor, PathBuf)>> {
    let entries = std::fs::read_dir(root).with_context(|| format!("read {}", root.display()))?;
    let mut directories = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            directories.push(entry.path());
        }
    }
    directories.sort();

    let mut descriptors = Vec::new();
    for directory in directories {
        let descriptor_path = directory.join("source.toml");
        if !descriptor_path.exists() {
            continue;
        }
        let text = std::fs::read_to_string(&descriptor_path)
            .with_context(|| format!("read {}", descriptor_path.display()))?;
        let descriptor: SourceDescriptor = toml::from_str(&text)
            .with_context(|| format!("parse {}", descriptor_path.display()))?;
        validate_descriptor(&descriptor, &directory)?;
        descriptors.push((descriptor, directory));
    }
    Ok(descriptors)
}

pub fn run(args: ValidateArgs) -> Result<()> {
    let taxonomy = load_taxonomy(&args.taxonomy)?;
    println!(
        "taxonomy v{}: {} anchors, {} tags",
        taxonomy.version,
        taxonomy.anchors.len(),
        taxonomy.tags.len()
    );

    let mut crosswalk_count = 0usize;
    let mut seen_crosswalks = HashSet::new();
    let mut stack = vec![args.plugins.clone()];
    while let Some(directory) = stack.pop() {
        if !directory.exists() {
            continue;
        }
        for entry in std::fs::read_dir(&directory)
            .with_context(|| format!("read {}", directory.display()))?
        {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                stack.push(path);
                continue;
            }
            if path.file_name().is_none_or(|name| name != "crosswalk.json") {
                continue;
            }
            let Some(id) = path
                .parent()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
            else {
                anyhow::bail!("{} has no parent directory", path.display());
            };
            anyhow::ensure!(
                seen_crosswalks.insert(id.to_string()),
                "duplicate crosswalk id '{}' under {}",
                id,
                args.plugins.display()
            );
            load_crosswalk(&args.plugins, id, &taxonomy)?;
            crosswalk_count += 1;
        }
    }
    anyhow::ensure!(
        crosswalk_count > 0,
        "no crosswalks found under {}",
        args.plugins.display()
    );

    let descriptors = load_descriptors(&args.sources)?;
    anyhow::ensure!(
        !descriptors.is_empty(),
        "no source descriptors found under {}",
        args.sources.display()
    );

    for (descriptor, _) in &descriptors {
        anyhow::ensure!(
            load_crosswalk(&args.plugins, &descriptor.id, &taxonomy)?.is_some(),
            "source '{}' has no crosswalk under {}",
            descriptor.id,
            args.plugins.display()
        );
    }

    println!(
        "validated {} crosswalks and {} sources",
        crosswalk_count,
        descriptors.len()
    );
    Ok(())
}
