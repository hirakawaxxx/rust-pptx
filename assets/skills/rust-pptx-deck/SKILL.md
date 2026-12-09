---
name: rust-pptx-deck
description: Create and refine natively editable 16:9 PowerPoint (.pptx) presentations via rust-pptx MCP tools using the ppt-master SVG-to-DrawingML workflow.
---

# rust-pptx Deck Authoring Skill

`rust-pptx` MCP サーバーを使って、PowerPoint / Keynote で直接編集可能な 16:9 PPTX スライドを作成する標準ワークフローです。

## 必須ルール（MCP 完結）

- 必ず **MCP ツールのみ**（`create_project` → `upsert_slide` → `preview_slide` → `export_pptx`）で完結させること。
- ローカルファイル書き出しや CLI（`rust-pptx build -i`）へ迂回しないこと（SQLite に保存されず Web UI に表示されなくなるため）。

## 1. 構成設計（Strategist）

1. `create_project` でプロジェクトを作成し、目的・対象読者・ページ構成・配色・各ページのレイアウト種別を `design_spec` に記録する。
2. 必要に応じて `skill://rust-pptx-deck/references/svg-contract.md` を確認する。

## 2. 自由記述によるビジュアル設計（Executor）

- **テンプレートの丸写しや全ページ同一レイアウト（2カラムの連続など）を避けること。**
- `templates/*.svg` は余白（左右 80px）や文字サイズの参考基準としてのみ使い、各スライドの内容に合わせて **SVG で自由に図解・レイアウトを設計する**。
- 表現バリエーションの例（すべてネイティブ DrawingML へ変換可能）：
  - **KPI ハイライト**: 大きな数値（`font-size="48"`〜`64"`）＋ラベル＋単位カード
  - **比較テーブル / マトリクス**: `<rect>` ヘッダー行・区切り `<line>`・複数列テキスト
  - **横棒グラフ / 構成比バー**: 数値に比例した幅の `<rect>`＋データラベル
  - **プロセス図 / フロー**: 角丸ボックス（`rx="8"`）＋矢印（`<polygon>` / `<path>`）
  - **2x2 マトリクス / タイムライン**: 軸線（`<line>`）＋ノード（`<circle>`）＋注釈
- キャンバス全体の情報密度と余白のバランスを保ち、カードの半分以上が空白にならないよう高さを内容に合わせる。
- フォントは `font-family="Hiragino Sans, Yu Gothic, Noto Sans JP, sans-serif"` を推奨。

## 3. 検証・視覚確認・PPTX 出力

1. 各スライド（`viewBox="0 0 1280 720"`）とスピーカーノートを `upsert_slide` で保存する。
2. `valid == true`（`validation_errors` が空）かつ `validation_warnings`（`canvas_overflow`, `small_font_size`, `low_contrast`, `text_overlap`）がゼロになるよう修正する。
3. `preview_slide` で PNG レンダリング結果を目視確認し、レイアウトの偏りや空白過多があれば調整する。
4. 全ページ完了後に `export_pptx` で `.pptx` を出力する（出力先は `.pptx` 拡張子・`..` 禁止）。
