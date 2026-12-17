# スキル文書の管理

`assets/skills/rust-pptx-deck/` が、デッキ作成ガイド（スキル）の唯一の原本です。
このフォルダの中身は丸ごとバイナリに埋め込まれ、次の 4 経路から同じものが配信されます。

| 経路 | 使うクライアント | 中身 |
|---|---|---|
| `get_deck_guide` ツール | すべての MCP クライアント | `overview`（SKILL.md 本文）、`index`（全ファイル一覧）、短い名前（`anti-slop`）、相対パス（`references/anti-slop.md`、`templates/01_cover.svg`） |
| `skill://rust-pptx-deck/<path>` リソース | リソースを読めるクライアント | 全ファイルを `resources/list` に列挙 |
| MCP Skills 拡張（`skills/list`・`skills/get`、SEP-2640） | Skills 拡張に対応したクライアント | 全ファイルを SHA-256 付きで列挙 |
| Claude Code プラグイン | Claude Code | このフォルダをそのままスキルとして読み込み、`rust-pptx stdio` を MCP サーバーとして起動 |

MCP の `instructions` は別ファイル（`assets/mcp/instructions.md`）です。Claude Code が 4,096 字で切るため 3,600 字以内に収め、必ず守るルールと「まず `get_deck_guide(topic: "overview")` を読む」だけを書きます。SKILL.md と references には字数制限がありません。

## ファイルを足すとき

1. `assets/skills/rust-pptx-deck/` の下に置く。階層は自由、テキストファイル（`.md`・`.svg` など UTF-8）に限る。コードの変更は不要（`build.rs` が自動で埋め込む）。
2. SKILL.md から、またはそこから辿れるファイルからリンクする。相対リンク `[..](references/x.md)` か、バッククォートの相対パス `` `references/x.md` `` のどちらでもよい。フォルダ名（`` `templates/charts/` ``）を書くと、その下の全ファイルを指したことになる。
3. ppt-master から持ってきたファイルは、先頭に `<!-- upstream: skills/ppt-master/<path> @ d82568f; status: ported|adapted -->` を書き、[UPSTREAM.md](UPSTREAM.md) に行を足す。

## `cargo test` が見ていること（`src/assets/skill_checks.rs`）

- すべてのファイルが SKILL.md から辿れる。
- 相対リンクと、`references/`・`templates/`・`workflows/`・`skill://` で始まるバッククォートのパスが、実在するファイルかフォルダを指している。
- スキルの中に ppt-master のスクリプト名（`*.py`）や Python の呼び出しが残っていない。スクリプトの工程は rust-pptx の MCP ツールに書き換える。
- UPSTREAM.md の表と、各ファイル先頭の upstream ヘッダーが一致している。
- `assets/mcp/instructions.md` が 3,600 字以内。
