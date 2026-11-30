use anyhow::{Context, Result};
use clap::Args;
use std::path::PathBuf;
use word_taxonomy::map_raw;

use crate::validate::{load_crosswalk, load_taxonomy};

#[derive(Debug, Clone, Args)]
pub struct ClassifyArgs {
    /// Canonical taxonomy file.
    #[arg(long, default_value = "taxonomy/master.json")]
    pub taxonomy: PathBuf,

    /// Root containing per-source crosswalk directories.
    #[arg(long, default_value = "plugins")]
    pub plugins: PathBuf,

    /// Source/plugin id, matching its crosswalk directory.
    #[arg(long)]
    pub plugin: String,

    /// Raw labels reported by the source. Repeat or comma-separate.
    #[arg(long, value_delimiter = ',', required = true)]
    pub raw: Vec<String>,
}

pub fn run(args: ClassifyArgs) -> Result<()> {
    let taxonomy = load_taxonomy(&args.taxonomy)?;
    let crosswalk = load_crosswalk(&args.plugins, &args.plugin, &taxonomy)?.with_context(|| {
        format!(
            "no crosswalk for '{}' under {}",
            args.plugin,
            args.plugins.display()
        )
    })?;
    let mapped =
        map_raw(&args.raw, &taxonomy, &crosswalk).map_err(|error| anyhow::anyhow!(error))?;
    println!("{}", serde_json::to_string_pretty(&mapped)?);
    Ok(())
}
