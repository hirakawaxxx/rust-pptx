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
   - ユーザーから手元の `.pptx` を渡されたら `import_pptx_kit`、参考画像やブランドガイドを渡されたら `save_design_asset` で `kit` / `brand` / `layout` として登録して再利用できる。
   - テンプレなしの完全自由生成も引き続き可能（`brand_id` / `layout_id` は任意）。
2. `create_project` でプロジェクトを作成する（Brand を使う場合は `brand_id` を指定し、プロジェクト固有の補足・構成を `design_spec` に記録する）。
3. Brand や Layout の中身は `get_design_asset` で取得し、**機械的な穴埋めではなく、Brand トークンと Layout 骨格（`data-pptx-bounds`）を参考に SVG 全体を柔軟に生成**する。
4. 必要に応じて `skill://rust-pptx-deck/references/svg-contract.md` を確認する。

## 2. 自由記述によるビジュアル設計（Executor）

- **テンプレートの丸写しや全ページ同一レイアウト（2カラムの連続など）を避けること。**
- `templates/*.svg` は余白（左右 80px）や文字サイズの参考基準としてのみ使い、各スライドの内容に合わせて **SVG で自由に図解・レイアウトを設計する**。
- 表現バリエーションの例（すべてネイティブ DrawingML へ変換可能）：
  - **KPI ハイライト**: 大きな数値（`font-size="48"`〜`64"`）＋ラベル＋単位カード
  - **比較テーブル / マトリクス**: `<rect>` ヘッダー行・区切り `<line>`・複数列テキスト
  - **横棒グラフ / 構成比バー**: 数値に比例した幅の `<rect>`＋データラベル
  - **プロセス図 / フロー**: 各工程の見出し＋矢印（`<polygon>` / `<path>`）
  - **2x2 マトリクス / タイムライン**: 軸線（`<line>`）＋ノード（`<circle>`）＋注釈
- キャンバス全体の情報密度と余白のバランスを保ち、カードの半分以上が空白にならないよう高さを内容に合わせる。
- フォントは `font-family="Hiragino Sans, Yu Gothic, Noto Sans JP, sans-serif"` を推奨。

## 3. 検証・Anti-Slop 引き算・視覚確認・PPTX 出力

1. 各スライド（`viewBox="0 0 1280 720"`）とスピーカーノートを `upsert_slide` で保存する。
2. `valid == true`（`validation_errors` が空）かつ `validation_warnings` が **原則ゼロ** になるよう修正する。
   - **視覚 Anti-Slop**: `card_overload`（角丸/同サイズカード乱発を避け余白と細い罫線を使う）、`flat_hierarchy`（主役フォントを本文の 1.6 倍以上に）、`text_wall`（文字を削って `speaker_notes` へ逃がす）、`color_noise`（90% 無彩色＋アクセント 1〜2 色）、`emoji_clutter`（絵文字の代わりに内蔵 `<use href="#icon-..."/>` を使う）。
   - **言語 Anti-Slop（`yomiyasu` スライド原則）**: `ai_copy_fragment`（「速い。軽い。安い。」「〇〇は、△△。」の標語・コピー調をやめ事実を書く）、`ai_buzzword`（`シームレス`・`シナジー`・`圧倒的`・`解像度`・`腹落ち`・`本質的`・`〜を実現することができます` 等の空疎な語を平易な事実表現へ）、`slide_pause_comma`（一目で読む見出しから間を作るだけの読点「、」を外す）。短い体言止めやラベルと値の項目は自然なスライド表現として維持する。
   - **タイポグラフィ**: `generic_font_only`（`sans-serif` 単体任せにせず、見出し/本文は `Hiragino Sans, Noto Sans JP, sans-serif`、KPI 数字やラベルは `Helvetica Neue, JetBrains Mono` 等で意図的に使い分ける）。
3. `preview_slide` で PNG レンダリング結果を目視確認し、**「今ある枠線・装飾・文字から最低 1 つ削れないか」** を自問する引き算修正を行ってから次ページへ進む。
4. 全ページ完了後に `export_pptx` で `.pptx` を出力する（出力先は `.pptx` 拡張子・`..` 禁止）。ネイティブグラフを使う場合は `native_charts: true` を指定する。

### 修正例

| 修正前 | 修正後 |
|---|---|
| 比較項目を同じ角丸カードで囲む | 項目の位置を揃え、行の間を余白か薄い罫線で区切る |
| 「新しい手順では、申請が1画面で完結」 | 「新しい手順では申請が1画面で完結」 |
| 見出し・本文・KPI をすべて同じ書体とサイズにする | 見出しと本文のサイズに差をつけ、KPI の数字に欧文書体を指定する |

## ネイティブグラフ（PowerPoint でデータ編集可能なグラフ）

グラフを PowerPoint のネイティブチャート（埋め込み Excel 付き）として出力したい場合は、`<g data-pptx-replace-with="chart">` の中に `<metadata type="application/json">` とフォールバック用の視覚 SVG を並べて記述する。

- 対応 `type`: `column`（縦棒）, `bar`（横棒）, `line`（折れ線）, `pie`（円・1 系列のみ）
- 必須属性: `data-x`, `data-y`, `data-width`, `data-height`（または JSON 内 `bounds` / 子 `<rect>`）
- `preview_slide`（PNG）ではフォールバック SVG が描画され、`export_pptx(native_charts: true)` 時のみネイティブグラフへ置換される。

```xml
<g data-pptx-replace-with="chart" data-x="80" data-y="180" data-width="540" data-height="360">
  <metadata type="application/json">
    {"type":"column","title":"売上推移","categories":["2023","2024","2025"],"series":[{"name":"A社","values":[120,145,168],"color":"#2563EB"}]}
  </metadata>
  <rect x="80" y="180" width="540" height="360" fill="#F8FAFC" rx="8"/>
</g>
```

## 既存 PPTX ラウンドトリップ

既存の PowerPoint テンプレートや資料のマスター・テーマ・他スライドを保持したままスライドを追加したい場合は、`export_pptx` に `base_pptx_path` を指定する（CLI では `rust-pptx build --base template.pptx --replace 2=slide2.svg -i append.svg -o out.pptx` で差し替え・追加が可能）。

## ページリズム（`page_rhythm`）

`upsert_slide` 呼び出し時に任意引数 `page_rhythm`（`anchor` / `dense` / `breathing`）を付与し、デッキ全体で `dense` が 3 ページ以上連続しないよう `breathing`（余白の大きい呼吸ページ）を意図的に挟む。Web UI 上では 6 本の縦バー計器（`dense`: 6/6、`anchor`: 4/6、`breathing`: 2/6）として可視化される。

## ネイティブテーブル（PowerPoint で編集可能な表）

比較表やマトリクスを PowerPoint ネイティブの表（`<a:tbl>`）として出力したい場合は、`<g data-pptx-replace-with="table">` の中に `<metadata type="application/json">` とフォールバック SVG を記述する。

```xml
<g data-pptx-replace-with="table" data-x="64" data-y="160" data-width="1152" data-height="400">
  <metadata type="application/json">
    {"headers":["項目","案A","案B"],"rows":[["速度","高速","中"],["コスト","低","高"]],"header_bg":"#18181B","header_text":"#FFFFFF"}
  </metadata>
  <rect x="64" y="160" width="1152" height="400" fill="#F4F4F5"/>
</g>
```

## 内蔵ベクターアイコン（36 種）と画像クロップ

- アイコンを手描きせず `<use href="#icon-shield" x="80" y="120" width="32" height="32" stroke="#18181B" stroke-width="2"/>` で参照可能（`arrow-right`, `trending-up`, `check-circle`, `shield`, `target`, `users`, `bar-chart`, `database`, `cpu`, `cloud`, `zap`, `clock`, `sparkles` 等 36 種を内蔵）。
- `<image>` に `preserveAspectRatio="xMidYMid slice"` を指定すると、比率の異なる写真も歪まずに `<a:srcRect>` で自動クロップされる。
