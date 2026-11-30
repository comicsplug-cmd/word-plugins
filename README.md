# WORD Plugins

A separate plugin and metadata-classification system for WORD.

WORD Plugins is LNReader-ABI compatible, but its registry and taxonomy are owned by this project. The reader remains responsible only for plugin execution and presentation.

## Classification model

- **Anchors** are the canonical reader genres.
- **Tags** are curated source metadata labels.
- A tag with `route: "fanfic"` routes mapped results to the fanfiction section.
- Fanfiction routing is never inferred from titles or heuristics.

## Layout

```text
taxonomy/       Canonical master list and JSON Schema
plugins/        LNReader-compatible plugins and crosswalks
crates/         Rust taxonomy, registry, and CLI tooling
.tools/         Build and test tooling
.github/        CI and publishing workflows
.dist/          Generated release artifacts (published on dist)
```

## Starter sources

- Baka-Tsuki
- NovelFire
- Archive of Our Own
- NovelFull

The registry remains LNReader-compatible while extending each source record with anchors, tags, crosswalk URLs, and mapping URLs.

## Development

```bash
cargo test --workspace
cargo run -p wp-cli -- validate
cargo run -p wp-cli -- build
cargo run -p wp-cli -- registry
```

## Reader contract

Plugin execution keeps the LNReader `exports.default` ABI:

- `popularNovels`
- `searchNovels`
- `parseNovel`
- `parseChapter`

Plugin metadata is mapped at build time. Runtime readers consume precomputed anchors and tags without implementing the taxonomy themselves.
