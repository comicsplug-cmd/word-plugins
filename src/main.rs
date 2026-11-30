mod classify;
mod domains;
mod import;
mod model;
mod pack;
mod probe;
mod util;
mod validate;
mod verify;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "word",
    version,
    about = "WORD source toolchain: probe, classify, build, verify and monitor the curated source pack"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the headless probe matrix against the curated sources.
    Probe(probe::ProbeArgs),
    /// Import an upstream LNReader plugin into sources/<id>.
    Import(import::ImportArgs),
    /// Build dist/sources.manifest.json, taxonomy and crosswalks.
    Build(pack::BuildArgs),
    /// Check canonical sites for redirects, outages and domain moves.
    Domains(domains::DomainsArgs),
    /// Verify manifest hashes against local files or published assets.
    Verify(verify::VerifyArgs),
    /// Validate the taxonomy, crosswalks and source descriptors.
    Validate(validate::ValidateArgs),
    /// Classify raw source labels through a crosswalk.
    Classify(classify::ClassifyArgs),
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Probe(args) => probe::run(args).await,
        Command::Import(args) => import::run(args).await,
        Command::Build(args) => pack::run(args).await,
        Command::Domains(args) => domains::run(args).await,
        Command::Verify(args) => verify::run(args).await,
        Command::Validate(args) => validate::run(args),
        Command::Classify(args) => classify::run(args),
    }
}
