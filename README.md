# WORD Plugins

A separate Rust crate workspace containing the source adapters and metadata classification used by WORD Reader. It is designed for the Android APK in `comicsplug-cmd/word-reader`; LNReader is reference material only, not a runtime or compatibility target.

## Runtime model

All executable source code is Rust and is compiled into the APK. The reader depends on this workspace at a pinned revision. Source updates therefore ship with an app release; no downloaded executable code, JavaScript runtime, or QuickJS bridge is used.

Each source implements the shared `word-plugin-api` contract. The `word-sources` crate owns the compiled source registry and Rust scraper adapters. Adapters use the shared HTTP context and return typed raw metadata. The taxonomy crate maps raw source genres and tags through source-specific crosswalk data into canonical anchors and curated tags. A mapped `fanfiction` tag routes a work to the fanfiction shelf; there are no title or source-name heuristics in the mapping engine.

## Workspace

```text
taxonomy/                 Canonical anchor/tag master list and schema
plugins/                   Per-source metadata crosswalks
crates/plugin-api/         Typed Rust source contract and shared HTTP client
crates/sources/            Compiled source adapters and registry
crates/taxonomy/           Crosswalk validation and metadata mapping
crates/registry/           Reader-facing registry data contract
crates/wp-cli/             Validation and generation tooling
```

## Performance and reliability

- Reuse a configured HTTP client so connection pools and timeouts are shared.
- Keep site-specific parsing in small Rust adapters; keep taxonomy decisions in crosswalk data.
- Treat network, HTTP status, rate limits, missing content, and parse failures as distinct errors.
- Test adapters against saved HTML fixtures, then use small live smoke checks separately.
- Validate all crosswalk IDs against the canonical taxonomy in CI.

## Development

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p wp-cli -- validate
```

Changing scraper implementation requires publishing a new APK. Taxonomy and crosswalks can be reviewed and regenerated independently, but are included in the app build so the runtime behavior stays versioned and deterministic.
