use std::error::Error;
use std::fs;
use std::io::{Error as IoError, ErrorKind};
use std::path::{Path, PathBuf};

use word_taxonomy::{validate_crosswalk, Crosswalk, Taxonomy};

fn main() -> Result<(), Box<dyn Error>> {
    let command = std::env::args().nth(1).unwrap_or_default();
    if command != "validate" {
        eprintln!("usage: wp validate");
        std::process::exit(2);
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let taxonomy: Taxonomy =
        serde_json::from_slice(&fs::read(root.join("taxonomy/master.json"))?)?;
    let mut count = 0;
    validate_directory(&root.join("plugins"), &taxonomy, &mut count)?;
    println!("validated {count} plugin crosswalk(s)");
    Ok(())
}

fn validate_directory(
    directory: &Path,
    taxonomy: &Taxonomy,
    count: &mut usize,
) -> Result<(), Box<dyn Error>> {
    if !directory.exists() {
        return Ok(());
    }

    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path: PathBuf = entry.path();
        if entry.file_type()?.is_dir() {
            validate_directory(&path, taxonomy, count)?;
        } else if path.file_name().is_some_and(|name| name == "crosswalk.json") {
            let crosswalk: Crosswalk = serde_json::from_slice(&fs::read(&path)?)?;
            validate_crosswalk(taxonomy, &crosswalk).map_err(|error| {
                IoError::new(
                    ErrorKind::InvalidData,
                    format!("{}: {error}", path.display()),
                )
            })?;
            *count += 1;
        }
    }
    Ok(())
}
