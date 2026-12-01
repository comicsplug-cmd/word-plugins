# WORD Plugins — Handover

> Keep this file current. It is the first thing a new session should read.
> Last updated: 2026-12-01

## What this repository is

The curated source pack and toolchain for **WORD** (`comicsplug-cmd/word-reader`),
an Android-first novel and fanfiction reader.

**Architecture decision (do not drift):**

- The app runs on React Native/Hermes. Hermes cannot execute Rust or WebAssembly.
- Source bundles are **JavaScript** and stay LNReader-compatible.
- Rust owns the **toolchain only**: probing, taxonomy/crosswalk validation,
  manifest generation, hashes, health state and domain monitoring.
- No Rust source adapters are compiled into the APK. The old
  `plugin-api` / `sources` / `registry` / `wp-cli` crates were removed for this
  reason.
- Plugins report **raw labels**. The app maps them through a crosswalk. Taxonomy
  IDs never appear in a plugin bundle.
- A work has **exactly one anchor genre**. Tags are details.
- A mapped `fanfiction` tag moves a work to the Fanfiction space. Detection is
  metadata/tag based, never domain or title based.
- Captcha/Cloudflare-gated sources are **not broken**. They stay in the pack with
  `needsVerification: true` and a verification hint.

## Layout

```text
src/                    Rust CLI (`word`)
  probe.rs              headless probe matrix
  import.rs             import an upstream LNReader bundle
  pack.rs               build dist manifest, taxonomy and crosswalks
  verify.rs             verify hashes/sizes of published assets
  domains.rs            detect moved/dead source domains
  validate.rs           validate taxonomy, crosswalks and descriptors
  classify.rs           debug a raw-label mapping
  model.rs              shared types
crates/taxonomy/        taxonomy + crosswalk library
taxonomy/master.json    canonical anchors/tags
taxonomy/*.schema.json  JSON schemas
plugins/<lang>/<id>/    per-source crosswalk.json
sources/<id>/           source.toml + bundle.js + NOTICE
probes/                 Node runner for LNReader bundles
matrix/latest.json      latest probe matrix
dist/                   built app-facing artifacts (committed)
```

## Commands

```bash
cargo run -- validate
cargo run -- probe --sources sources
cargo run -- probe --only storyseedling
cargo run -- import --id storyseedling --tier a --enabled
cargo run -- classify --plugin storyseedling --raw "Comedy, Fantasy, Romance"
cargo run -- build
cargo run -- verify --local-root dist
cargo run -- domains
```

Node 22+ is required only for `probe`. Install with:

```bash
npm ci --prefix probes
```

## Current state

- Repo: `https://github.com/comicsplug-cmd/word-plugins` (public, `main`).
- The consolidation to the JS-runtime + Rust-toolchain design is complete and
  the full pipeline is green locally and in CI:
  `fmt`, `clippy -D warnings`, `test` (10 taxonomy tests), `validate`,
  `probe`, `build`, `verify` (25 assets).
- Public pack base URL (verified HTTP 200, no auth):
  `https://raw.githubusercontent.com/comicsplug-cmd/word-plugins/main/dist`
  - manifest: `.../dist/sources.manifest.json`
  - bundles: `.../dist/bundles/<id>.js`
  - crosswalks: `.../dist/crosswalks/<id>.json`
  - taxonomy: `.../dist/taxonomy.json`
- `crates/plugin-api`, `crates/sources`, `crates/registry`, `crates/wp-cli`
  have been removed. `src/` and `probes/` came from the local `word-sources`
  scaffold.
- All twelve curated bundles are imported into `sources/<id>/` with
  `source.toml` + `bundle.js` + `NOTICE`.
- `dist/` is generated and committed: `sources.manifest.json`,
  `sources.manifest.sha256`, `taxonomy.json`, `bundles/*.js` and
  `crosswalks/*.json` (manifest schema 2).
- `matrix/latest.json` holds per-source probe evidence. The three additions were checked by GitHub Actions on 2026-12-01 and each returned a Cloudflare 403 challenge; their latest rows are marked `gated`.
- CI is rewritten for the new workspace (`ci.yml`, `probe.yml`).
- GitHub repo is public and CI is green. Raw `dist` URLs are fetchable
  unauthenticated; the app can consume the pack directly.

## Source plan

Latest per-source probe evidence (original sources checked 2026-11-30; additions checked from GitHub Actions 2026-12-01):

| id | name | tier | probe |
| --- | --- | --- | --- |
| storyseedling | StorySeedling | a | ready (12 results, 43 ch, 8306 chars) |
| novelbin | Novel Bin | a | ready (patched 3.0.3: `tocIndex` fallback) |
| novelarchive | Novel Archive | a | degraded (chapter is 1 paragraph) |
| wuxiaworld | Wuxia World | a | ready (5 results, 2276 ch, 9516 chars) |
| archiveofourown | Archive of Our Own | b | gated, `needsVerification` |
| royalroad | Royal Road | b | gated, `needsVerification` |
| scribblehub | Scribble Hub | b | gated, `needsVerification` |
| asianfanfics | Asianfanfics | c | gated, `needsVerification` |
| inkitt | Inkitt | c | gated (10 results), `needsVerification` |
| allnovel | AllNovel | b | gated, Cloudflare 403; `needsVerification` |
| novelfire | Novel Fire | b | gated, Cloudflare 403; `needsVerification` |
| novelping | Novel Ping | b | gated, Cloudflare 403; `needsVerification` |

`degraded` means the pipeline works but the chapter body is thin; it is still a
valid source. `gated` means the site served a challenge; the bundle is shipped
and the app must offer WebView verification.

### Upstream drift

Novel Bin's API changed `chapter.index` to `chapter.tocIndex`. Upstream 3.0.2
still reads `index`, so `sources/novelbin/bundle.js` carries a WORD 3.0.3 patch:
chapter paths and legacy lookups accept `tocIndex` first, then `index`. When an
upstream bundle is re-imported, re-apply or drop the patch after checking the live
API. Record any patch in `source.toml` under `[attribution] patched`.


Do not add hundreds of sources. Add a source only after a probe or a clear
curation reason, and add its crosswalk in the same change.

## Invariants to preserve

1. Every source has exactly one `source.toml`, one bundle, one crosswalk and one
   manifest row.
2. `pluginId` in a crosswalk must equal the source directory id.
3. Every crosswalk rule maps to at most one anchor. Multiple anchors in one rule
   are a validation error.
4. `general` is the final anchor fallback. `fanfiction` is a tag with
   `route: "fanfic"`.
5. Raw labels are matched case-insensitively after trim/whitespace collapse.
   Explicit rules win; taxonomy synonyms are the fallback; the wildcard adds
   `unsorted` only for unmatched labels.
6. Anchor choice: highest rule weight, then the source's label order, then
   taxonomy order, then id.
7. Hashes and sizes in the manifest are SHA-256 over the exact bytes shipped.
8. A domain move is accepted only after the full probe passes on the new host.

## Next steps

1. Commit and push `main`; confirm CI green. (Done: run 46488341310.)
2. Start app integration for v0.1.1: manifest loader, JS plugin runtime,
   storage/fetch shims, cookie jar, source lab, read a real chapter.
3. Add scheduled domain monitoring workflow if `probe.yml` is not enough
   (`domains` already runs inside it).

## App integration notes (v0.1.1)

- App repo: `comicsplug-cmd/word-reader`.
- Existing manifest code: `word/src/services/sources.ts`.
- Existing Sources UI: `word/app/settings/sources.tsx`.
- Existing types: `word/src/data/types.ts`.
- The app still only browses the upstream LNReader manifest. It has no plugin
  runtime yet.
- The manifest is the update channel. A source update (URL/domain/bundle) should
  not require an APK release.

## Known gotchas

- The project directory name has a space; quote paths in shell commands.
- PowerShell blocks `npm.ps1`; use `npm.cmd`.
- Local Windows Android builds hit Ninja object-path limits. CI Ubuntu remains
  the supported APK path.
- `word-sources` locally is not a git repo; its useful files have been folded
  into this repo, and it can be treated as stale.
- `classify --raw` takes one argument or a comma-separated list. In PowerShell,
  a list containing spaces must be quoted as one argument, or `--raw` repeated.
