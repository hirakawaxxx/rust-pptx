# Upstream ledger: ppt-master → rust-pptx-deck skill

This file tracks which parts of the ppt-master skill were taken into
`assets/skills/rust-pptx-deck/`, and why the rest was left out. It lives outside the
skill folder on purpose: it is a maintenance record, not something agents read, so it
may name upstream scripts that the skill itself must not mention.

- Upstream: <https://github.com/hugohe3/ppt-master>, folder `skills/ppt-master/`
- Pinned commit: `d82568fa82e669350e27e44cbc08c145e1c7751b` (`d82568f`, 2026-12-17)
- License: MIT, Copyright (c) 2025-2026 Hugo He. The notice ships with the skill in
  [`rust-pptx-deck/NOTICE.md`](rust-pptx-deck/NOTICE.md).

## Rules

1. A ported file keeps its upstream relative path inside the skill folder and starts with
   a header line: `<!-- upstream: skills/ppt-master/<path> @ d82568f; status: ported|adapted -->`.
   `ported` means translated or lightly edited; `adapted` means rewritten for rust-pptx
   (MCP tools instead of scripts, SVG contract limits, and so on).
2. Every upstream file or folder gets one row below. `excluded` rows need a reason.
   A folder row (path ending in `/`) covers everything under it.
3. `cargo test` checks this table against the headers (`src/assets/skill_checks.rs`):
   ported/adapted rows must point at an existing file whose header matches, and every file
   with a header must have a row.
4. To sync with a newer upstream commit: diff upstream between the pinned commit and the new
   one, update the affected files and rows, then bump the pinned commit above.

## Files

| upstream path | status | local path | note |
|---|---|---|---|
| `scripts/` | excluded | | Python tooling (SVG finalize, export, image and icon helpers). rust-pptx replaces it with its own binary and MCP tools. |
