---
name: rust-pptx-deck
description: Create and refine natively editable 16:9 PowerPoint (.pptx) presentations via rust-pptx MCP tools using the ppt-master SVG-to-DrawingML workflow.
---

# rust-pptx Deck Authoring Skill

`rust-pptx` MCP サーバーを使って、PowerPoint / Keynote で直接編集可能な 16:9 PPTX スライドを作成する標準ワークフローです。

## 必須ルール（MCP 完結）

- 必ず **MCP ツールのみ**（`create_project` → `upsert_slide` → `preview_slide` → `export_pptx`）で完結させること。
- ローカルファイル書き出しや CLI（`rust-pptx build -i`）へ迂回しないこと（SQLite に保存されず Web UI に表示されなくなるため）。

## 1. 構成設計（Strategist）と Design Kit / Brand / Layout

1. まず `list_design_assets` で利用可能な **Brand**（色・書体・余白・トーン）と **Layout**（無彩色骨格 SVG）を確認する。
   - 内蔵 Brand（`builtin:editorial-light` / `builtin:corporate-clean` / `builtin:technical-dark`）や内蔵 Layout（`builtin:cover-editorial`, `builtin:content-kpi-hero` など 11 種）を使うと AI Slop を防げる。
   - 手元の `.pptx` は `import_pptx_kit`、参考画像やブランドガイドは `save_design_asset` で `kit` / `brand` / `layout` として登録して再利用できる。
   - テンプレなしの完全自由生成も可能（`brand_id` / `layout_id` は任意）。
2. `create_project` でプロジェクトを作成する（Brand を使う場合は `brand_id` を指定し、固有の補足・構成を `design_spec` に記録する）。
3. Brand や Layout の中身は `get_design_asset` で取得し、**機械的な穴埋めではなく、Brand トークンと Layout 骨格（`data-pptx-bounds`）を参考に SVG 全体を柔軟に生成**する。

## 2. 自由記述によるビジュアル設計（Executor）

- **テンプレートの丸写しや全ページ同一レイアウト（2カラムの連続など）を避けること。**
- テンプレート SVG は余白（左右 80px）や文字サイズの参考としてのみ使い、内容に合わせて **SVG で自由に図解・レイアウトを設計する**。
- 表現の例：KPI ハイライト（48〜64px の数値＋ラベル）、比較表、横棒グラフ、タイムライン。
- 手順・循環・2 軸・階層の説明は箇条書きでなく図解（フロー／サイクル／2x2／ツリー）にし、デッキに 2 枚以上入れる。線や矢印でつないだ箱は `card_overload` に数えない。
- 各ページに `page_rhythm`（文字量レベル 1〜5）を付ける。1 一言（表紙・章扉・写真＋1 メッセージ、80 字まで）、2 要点（160 字）、3 標準（300 字）、4 詳細（550 字）、5 上限なし。`text_wall` と `card_overload` の上限がレベルで変わる。1〜2 と 4〜5 を混ぜて緩急をつける。
- カードの半分以上が空白にならないよう高さを内容に合わせる。
- フォントは `font-family="Hiragino Sans, Yu Gothic, Noto Sans JP, sans-serif"` を推奨。

## 3. 検証・Anti-Slop 引き算・視覚確認・PPTX 出力

1. 各スライド（`viewBox="0 0 1280 720"`）とスピーカーノートを `upsert_slide` で保存する。
2. `valid == true`（`validation_errors` が空）かつ `validation_warnings` が **原則ゼロ** になるよう修正する。警告は `card_overload`・`flat_hierarchy`（主役は本文の 1.6 倍以上）・`text_wall`・`rhythm_underfilled`・`color_noise`・`emoji_clutter`・`ai_copy_fragment`・`ai_buzzword`・`slide_pause_comma`・`generic_font_only`。直し方は `anti-slop` を読む。
3. `preview_slide` で PNG を目視確認し、**「今ある枠線・装飾・文字から最低 1 つ削れないか」** を自問して引き算してから次ページへ進む（図解の箱と矢印は残す）。
4. 全ページ完了後に `export_pptx` で `.pptx` を出力する（`.pptx` 拡張子・`..` 禁止）。ネイティブグラフを使う場合は `native_charts: true` を指定する。

## 詳細ガイド（必要になったら読む）

`get_deck_guide(topic: "<topic>")` で取得する（Skills 対応クライアントでは `skill://rust-pptx-deck/` 以下の同名ファイルでも読める）。

- `anti-slop`：警告が出たとき（`references/anti-slop.md`）
- `native-charts`：グラフを PowerPoint で編集可能にするとき（`references/native-charts.md`）
- `native-tables`：表を PowerPoint で編集可能にするとき（`references/native-tables.md`）
- `icons-and-images`：アイコンや写真を使うとき（`references/icons-and-images.md`）
- `diagrams`：図解を描くとき（`references/diagrams.md`）
- `page-rhythm`：`page_rhythm` のレベルを決めるとき（`references/page-rhythm.md`）
- `pptx-roundtrip`：既存の PPTX にスライドを追加するとき（`references/pptx-roundtrip.md`）
- `svg-contract`：SVG の契約仕様を確かめるとき（`references/svg-contract.md`）
- `strategist` / `executor`：構成設計とスライド生成の詳しい役割指示（`references/strategist.md` / `references/executor.md`）
