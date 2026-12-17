rust-pptx local MCP server: builds natively editable 16:9 PPTX decks from SVG (ppt-master compatible SVG-to-DrawingML).

## まず読む

スライドを作る前に必ず `get_deck_guide(topic: "overview")` を読むこと（Skills 対応クライアントでは `skill://rust-pptx-deck/SKILL.md` と同じ内容）。overview の索引から、必要になった詳細ガイドを `get_deck_guide(topic: "<topic または相対パス>")` で読む。`get_deck_guide(topic: "index")` で全ファイルの一覧が返る。

## 必ず守るルール

- MCP ツールのみで完結させる：`list_design_assets` → `create_project` → `upsert_slide`（1 枚ずつ）→ `preview_slide` → `export_pptx`。ローカルファイル書き出しや CLI（`rust-pptx build`）へ迂回しない（SQLite に保存されず Web UI に出なくなる）。
- スライドは `viewBox="0 0 1280 720"` の SVG。`upsert_slide` が返す `validation_errors` は必ずゼロにする。
- `validation_warnings`（`card_overload`・`flat_hierarchy`・`text_wall`・`color_noise`・`emoji_clutter`・`ai_copy_fragment`・`ai_buzzword`・`slide_pause_comma`・`generic_font_only` など）が出たら `get_deck_guide(topic: "anti-slop")` を読んで直す。
- テンプレートの丸写しや全ページ同一レイアウトを避け、内容に合わせて図解とレイアウトを設計する。
- 各ページを `preview_slide` で目視確認してから次へ進む。
- 出力は `export_pptx`（パスは `.pptx` で終わり、`..` を含めない）。ネイティブグラフは `native_charts: true`。グラフ・表・アイコン・既存 PPTX への追加は、使う前に該当ガイドを読む。
