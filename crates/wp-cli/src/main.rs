use std::fs;
use std::path::Path;
use word_taxonomy::{map_raw, validate_crosswalk, Crosswalk, Taxonomy};

fn usage() -> ! {
    eprintln!("usage: wp <validate|map|build|registry>");
    std::process::exit(2);
}

fn main() {
    let command = std::env::args().nth(1).unwrap_or_else(|| usage());
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let taxonomy_path = root.join("taxonomy/master.json");

    let taxonomy: Taxonomy = serde_json::from_slice(
        &fs::read(&taxonomy_path).expect("taxonomy/master.json must exist"),
    ).expect("taxonomy/master.json must be valid JSON");

    match command.as_str() {
        "validate" => {
            let mut count = 0;
            visit_plugin_dir(&root.join("plugins"), &taxonomy, &mut count);
            println!("validated {count} plugin crosswalk(s)");
        }
        "map" => {
            fs::create_dir_all(root.join(".dist/mappings")).unwrap();
            let mut count = 0;
            for crosswalk in crosswalks(root.join("plugins"), &taxonomy) {
                // Future fixture metadata can supply real raw values. This command currently
                // writes a schema-valid empty mapping for crosswalk snapshot structure.
                let mapped = map_raw(&[], &taxonomy, &crosswalk).unwrap();
                fs::write(
                    root.join(".dist/mappings").join(format!("{}.json", crosswalk.plugin_id)),
                    serde_json::to_vec_pretty(&mapped).unwrap(),
                ).unwrap();
                count += 1;
            }
            println!("wrote {count} mapping snapshot(s)");
        }
        "build" => println!("plugin build pipeline: scaffolding only; source bundles are intentionally not generated yet"),
        "registry" => println!("registry build pipeline: scaffolding only; upstream manifest integration is intentionally deferred"),
        _ => usage(),
    }
}

fn visit_plugin_dir(dir: &Path, taxonomy: &Taxonomy, count: &mut usize) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            visit_plugin_dir(&path, taxonomy, count);
        } else if path.file_name().is_some_and(|name| name == "crosswalk.json") {
            let crosswalk: Crosswalk = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap_or_else(|e| {
                panic!("invalid crosswalk at {}: {e}", path.display())
            });
            validate_crosswalk(taxonomy, &crosswalk).unwrap_or_else(|e| panic!("{e}"));
            *count += 1;
        }
    }
}

fn crosswalks(dir: impl AsRef<Path>, taxonomy: &Taxonomy) -> Vec<Crosswalk> {
    let mut found = Vec::new();
    collect_crosswalks(dir.as_ref(), taxonomy, &mut found);
    found
}

fn collect_crosswalks(dir: &Path, taxonomy: &Taxonomy, found: &mut Vec<Crosswalk>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() { collect_crosswalks(&path, taxonomy, found); }
        else if path.file_name().is_some_and(|name| name == "crosswalk.json") {
            let crosswalk: Crosswalk = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            validate_crosswalk(taxonomy, &crosswalk).unwrap();
            found.push(crosswalk);
        }
    }
}
