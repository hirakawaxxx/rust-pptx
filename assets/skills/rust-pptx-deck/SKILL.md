---
name: rust-pptx-deck
description: Create and refine natively editable 16:9 PowerPoint (.pptx) presentations via rust-pptx MCP tools using the ppt-master SVG-to-DrawingML workflow.
---

# rust-pptx Deck Authoring Skill

`rust-pptx` MCP サーバーを使って、PowerPoint / Keynote で直接編集できる 16:9 PPTX を作るためのスキル。入口はこのファイルで、詳しい手順と技法は ppt-master から移植した `workflows/`・`references/`・`templates/` にある。移植部分は英語のまま。ppt-master の用語・成果物・スクリプト手順は、[rust-pptx-mapping.md](references/rust-pptx-mapping.md) で rust-pptx のツールに読み替える。

## 必須ルール（MCP 完結）

- **MCP ツールのみ**で完結させる：`list_design_assets` → `create_project` → `upsert_slide`（1 枚ずつ）→ `preview_slide` → `export_pptx`。ローカルファイル書き出しや CLI（`rust-pptx build`）へ迂回しない（SQLite に保存されず Web UI に出なくなる）。
- スライドは `viewBox="0 0 1280 720"` の SVG。変換できる要素は [svg-contract.md](references/svg-contract.md) が決める。`upsert_slide` の `validation_errors` は必ずゼロにする。
- ppt-master の参照には、rust-pptx がまだ変換できない表現（矢印の線端 `marker`、`clipPath` による画像の切り抜き、影、パターン塗り、プリセット図形など）も書かれている。使う前に [rust-pptx-mapping.md](references/rust-pptx-mapping.md) §3 で対応状況と代わりの描き方を確かめる。
- `⛔ BLOCKING` と書かれた確認は、ユーザーの返事があるまで進めない。

## 1. ルートを選ぶ

最初に [routing.md](workflows/routing.md) でルートを一つ選び、そのルートのファイルだけを読む。

| 依頼 | 読むもの |
|---|---|
| 新しく資料を作る（標準） | [generate-pptx.md](workflows/generate-pptx.md)：2 段階の確認 → Design Spec → 1 枚ずつ作成 → 品質ゲート → 出力 |
| 急ぎ・確認なしで作る | [quick-generate.md](workflows/profiles/quick-generate.md) |
| 既存資料の文言をそのままにレイアウトを作り直す | [beautify-pptx.md](workflows/profiles/beautify-pptx.md) |
| 画像（スクリーンショット等）を編集可能なスライドに起こす | [image-to-pptx.md](workflows/profiles/image-to-pptx.md) |
| 既存 PPTX のデザインを保ったまま追加・差し替え | [edit-native-pptx.md](workflows/edit-native-pptx.md)、[pptx-roundtrip.md](references/pptx-roundtrip.md) |
| 再利用するブランド・レイアウトを登録する | [create-template.md](workflows/create-template.md) |

ルートとステージの一覧は [index.md](workflows/index.md)、止まったときの再開は [failure-recovery.md](workflows/governance/failure-recovery.md)。

## 2. 構成を設計する（Strategist）

- 役割と確認の進め方：[strategist.md](references/strategist.md)。計画の中核（伝達契約・読み方のモード・ページリズム・関係の記述・配色・文字組み）：[plan-core.md](references/plan-core.md)。
- 各ページの `Relationships`（`order` / `link` / `parent` / `membership` / `contrast` / `overlap`）を必ず書く。図にするかどうかは Executor が [executor-structure.md](references/executor-structure.md) で決める。文章で書ける内容でも、関係が図で伝わるなら図にする。
- `page_rhythm`（`anchor` / `dense` / `breathing`）は [page-rhythm.md](references/page-rhythm.md) と [plan-core.md](references/plan-core.md) §4。
- モードと見た目のスタイル：[modes/_index.md](references/modes/_index.md)、[visual-styles/_index.md](references/visual-styles/_index.md)。グラフと表の選び方：[chart-vocabulary.md](templates/charts/chart-vocabulary.md)、[table-vocabulary.md](templates/tables/table-vocabulary.md)。
- Design Spec と Execution Lock の書式：[design_spec_reference.md](templates/design_spec_reference.md)、[spec_lock_reference.md](templates/spec_lock_reference.md)。どちらも `create_project` の `design_spec` に入れる。
- 登録済みの Brand・Layout・Kit は `list_design_assets` / `get_design_asset` で確認し、`brand_id` と `layout_id` で使う。内蔵 Brand（`builtin:editorial-light` など）と内蔵 Layout（`builtin:cover-editorial` など 11 種）もある。

## 3. スライドを作る（Executor）

- 役割：[executor.md](references/executor.md)。P01 の前に [executor-base.md](references/executor-base.md) が指定する一式をまとめて読む。図解は [executor-structure.md](references/executor-structure.md) と [topology-assembly.md](references/topology-assembly.md)、画像の配置は [image-layout-patterns.md](references/image-layout-patterns.md)、効果と幾何は [svg-effects.md](references/svg-effects.md)。
- テンプレートや見本 SVG（`templates/`）は余白と比率の参考で、丸写ししない。全ページ同じレイアウトにしない。
- グラフと表を PowerPoint で編集可能にする：[native-charts.md](references/native-charts.md)、[native-tables.md](references/native-tables.md)（rust-pptx の現在の書式）。ppt-master の完全な書式は [native-data-interface.md](references/native-data-interface.md) と [native-data.md](references/native-data.md)。
- アイコンと写真：[icons-and-images.md](references/icons-and-images.md)。画像の準備方針：[image-base.md](references/image-base.md)。
- 1 枚ごとに `upsert_slide` で保存し、`preview_slide` で目視する。7 枚以上のデッキは P05 の後に早期ゲートを入れる（[generate-pptx.md](workflows/generate-pptx.md) Step 6）。

## 4. 確認して出力する

1. `validation_errors` をゼロにする。`validation_warnings` は判断材料として読み、意図した図解や意味のある色は残す（[anti-slop.md](references/anti-slop.md)）。
2. 全ページを `preview_slide` で確認する。見方の基準は [visual-review.md](references/visual-review.md)。データのグラフがあれば [verify-charts.md](workflows/stages/verify-charts.md)。
3. `export_pptx` で出力する（パスは `.pptx` で終わり、`..` を含めない）。ネイティブグラフは `native_charts: true`。

## 出典

`workflows/`・`references/` の英語ファイル・`templates/charts/`・`templates/tables/`・`templates/layouts/`・`templates/styles/` などは ppt-master（MIT）からの移植。ライセンスは [NOTICE.md](NOTICE.md) にある。rust-pptx 独自のガイドは日本語のファイル（`anti-slop`・`page-rhythm`・`native-charts`・`native-tables`・`icons-and-images`・`pptx-roundtrip`・`executor`）。見本 SVG は `templates/`。
