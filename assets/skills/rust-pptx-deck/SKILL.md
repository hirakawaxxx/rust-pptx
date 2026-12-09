---
name: rust-pptx-deck
description: Create and refine natively editable 16:9 PowerPoint (.pptx) presentations via rust-pptx MCP tools using the ppt-master SVG-to-DrawingML workflow.
---

# rust-pptx Deck Authoring Skill

`rust-pptx` MCP サーバーを使って、PowerPoint / Keynote で直接編集可能な 16:9 PPTX スライドを作成する標準ワークフローです。

## 1. 事前準備と構成設計（Strategist）

1. 必要に応じて `references/strategist.md` と `references/svg-contract.md` を読む。
2. `create_project` でプロジェクトを作成し、目的・対象読者・ページ構成・配色を `design_spec` に保存する。
3. ゼロから骨格を書かず、`templates/01_cover.svg`・`02_section.svg`・`03_two_column.svg`・`04_summary.svg` をベースにする。

## 2. スライド生成と品質検証（Executor）

1. 各ページの SVG（`viewBox="0 0 1280 720"`）とスピーカーノートを `upsert_slide` で保存する。
2. レスポンスを確認し、以下を満たすまで修正する：
   - `valid == true`（`validation_errors` が空であること。fail-closed のため `invalid` が 1 枚でもあるとエクスポート不可）
   - `validation_warnings`（`canvas_overflow`, `small_font_size`, `low_contrast`, `text_overlap`）を可能な限り解消すること
3. `preview_slide` で内蔵 `resvg` の PNG レンダリング結果を目視確認する。

## 3. PPTX 出力

1. 全ページが `valid` になったら `export_pptx` で `.pptx` を書き出す。
2. 出力先には `.pptx` 拡張子を指定し、`..` を含めないこと。

## 同梱リファレンス

- `references/svg-contract.md`: 許可要素・禁止要素・DrawingML 変換規約
- `references/strategist.md`: 構成設計ガイド
- `references/executor.md`: SVG 生成ガイド
- `templates/01_cover.svg`, `02_section.svg`, `03_two_column.svg`, `04_summary.svg`: 16:9 標準テンプレート
