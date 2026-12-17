# スキル文書の管理

`assets/skills/rust-pptx-deck/` が、デッキ作成ガイド（スキル）の唯一の原本です。
中身は丸ごとバイナリに埋め込まれ、`get_deck_guide`・`skill://` リソース・MCP Skills 拡張・Claude Code プラグインから同じものが配信されます（設計は `devdocs/design/2026-12-17-skill-docs-delivery.md`）。MCP の `instructions` は別ファイル `assets/mcp/instructions.md` で、3,600 字以内です。

## ファイルを足すとき

1. `assets/skills/rust-pptx-deck/` の下に置く。階層は自由、テキストファイル（`.md`・`.svg` など UTF-8）に限る。コードの変更は不要（`build.rs` が自動で埋め込む）。
2. SKILL.md から、またはそこから辿れるファイルからリンクする。相対リンク `[..](references/x.md)` か、バッククォートの相対パス `` `references/x.md` `` のどちらでもよい。フォルダ名（`` `templates/charts/` ``）を書くと、その下の全ファイルを指したことになる。
3. ppt-master から持ってきたファイルは [UPSTREAM.md](UPSTREAM.md) に行を足す。

`cargo test` が、全ファイルが SKILL.md から辿れること、リンク切れ、スクリプト名の残り、UPSTREAM.md の行を確かめます（`src/assets/skill_checks.rs`）。
