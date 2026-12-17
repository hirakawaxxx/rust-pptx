<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/banner-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="docs/assets/banner-light.svg" />
  <img alt="rust-pptx — Single-binary Rust CLI, MCP Server & Local Workbench for SVG-to-PPTX" src="docs/assets/banner-dark.svg" width="100%" />
</picture>

<p><strong>構造化された 16:9 SVG から、PowerPoint で直接編集できる「修復警告ゼロ」の <code>.pptx</code> を生成する静的シングルバイナリ。</strong></p>

<p>
  <a href="https://github.com/hirakawaxxx/rust-pptx/actions/workflows/ci.yml"><img src="https://github.com/hirakawaxxx/rust-pptx/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/hirakawaxxx/rust-pptx/actions/workflows/audit.yml"><img src="https://github.com/hirakawaxxx/rust-pptx/actions/workflows/audit.yml/badge.svg" alt="Security Audit" /></a>
  <a href="https://github.com/hirakawaxxx/rust-pptx/releases"><img src="https://img.shields.io/github/v/release/hirakawaxxx/rust-pptx" alt="Release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-orange.svg" alt="License: MIT" /></a>
  <img src="https://img.shields.io/badge/Rust-Edition_2024-DEA584.svg?logo=rust&logoColor=white" alt="Rust Edition 2024" />
  <img src="https://img.shields.io/badge/MCP-stdio_%2F_HTTP_%2B_Skills-18181B.svg" alt="MCP" />
</p>

<p>
  <a href="README.md">English</a> | <strong>日本語</strong> · <a href="https://hirakawaxxx.github.io/rust-pptx/">ドキュメント (GitHub Pages)</a>
</p>

</div>

---

**`rust-pptx`** は、[ppt-master](https://github.com/hugohe3/ppt-master) の SVG → DrawingML ワークフローと品質ゲート思想をベースに、**外部ランタイム不要の静的シングルバイナリ CLI / MCP サーバー / ローカル Web ワークベンチ** として Rust で再構築したツールです。以下に掲載しているスライド画像は、すべて `rust-pptx` 自身で生成し内蔵 `resvg` でレンダリングした実出力です。

<table>
  <tr>
    <td width="50%"><img src="docs/assets/slides/slide-01.png" alt="Cover // rust-pptx LAB-01" /></td>
    <td width="50%"><img src="docs/assets/slides/slide-04.png" alt="1 Binary. Zero Repair." /></td>
  </tr>
</table>

## 主な特徴

<table>
  <thead>
    <tr>
      <th align="left">機能領域</th>
      <th align="left">できること</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><strong>ネイティブ DrawingML 変換</strong></td>
      <td><code>1280×720</code>（16:9）の SVG を画像貼り付けではなく、PowerPoint で編集可能なシェイプ・テキスト・グラデーション・ハイパーリンク・埋め込み画像・スピーカーノートへ変換。</td>
    </tr>
    <tr>
      <td><strong>修復警告ゼロの OOXML ポストフライト</strong></td>
      <td>fail-closed の SVG コントラクト検証に加え、書き出し前に <code>[Content_Types].xml</code>・<code>.rels</code> 参照・<code>cNvPr</code> ID 重複・<code>srgbClr</code>・<code>notesMaster</code> / <code>theme</code> 整合を自動監査。</td>
    </tr>
    <tr>
      <td><strong>ネイティブグラフ &amp; テーブル</strong></td>
      <td><code>&lt;g data-pptx-replace-with="chart"&gt;</code> を埋め込み <code>.xlsx</code> 付きの <code>column</code>/<code>bar</code>/<code>line</code>/<code>pie</code> グラフへ、<code>table</code> マーカーを編集可能なネイティブ PowerPoint 表（<code>&lt;a:tbl&gt;</code>）へ自動置換。</td>
    </tr>
    <tr>
      <td><strong>厳選ベクターアイコン &amp; 画像クロップ</strong></td>
      <td>MIT ライセンスの厳選アイコン 36 種（<code>&lt;use href="#icon-..."/&gt;</code>）を同梱。さらに <code>preserveAspectRatio</code> による歪みゼロクロップ（<code>&lt;a:srcRect&gt;</code>）と <code>data-pptx-bounds</code> 枠反映に対応。</td>
    </tr>
    <tr>
      <td><strong>既存 PPTX ラウンドトリップ</strong></td>
      <td>既存 <code>.pptx</code> テンプレートのマスター・テーマ・他スライドを保持したまま、指定ページの差し替え・末尾追加を実行（<code>--base</code> / <code>--replace</code> / <code>base_pptx_path</code>）。</td>
    </tr>
    <tr>
      <td><strong>Design Kits（Brand × Layout）</strong></td>
      <td>見た目（<strong>Brand</strong>: 色・書体・余白・指針）と無彩色骨格（<strong>Layout</strong>: <code>data-pptx-bounds</code> 付き）を分離。内蔵 Brand 3 種＋Layout 11 種を同梱し、既存 <code>.pptx</code> からの自動抽出にも対応。</td>
    </tr>
    <tr>
      <td><strong>Anti-Slop エンジン &amp; ページリズム</strong></td>
      <td>視覚（<code>card_overload</code> / <code>flat_hierarchy</code> / <code>text_wall</code> / <code>color_noise</code> / <code>emoji_clutter</code>）・言語（<code>ai_copy_fragment</code> / <code>ai_buzzword</code> / <code>slide_pause_comma</code>）・フォント（<code>generic_font_only</code>）の 9 ルール静的 Linter と、6 バー <code>page_rhythm</code> 計器・パレット逸脱警告を内蔵。</td>
    </tr>
    <tr>
      <td><strong>SQLite 永続化 &amp; ローカル Web UI</strong></td>
      <td>プロジェクト・スライド履歴（ロールバック対応）・出力履歴・Design Kits を <code>~/.rust-pptx/store.db</code> に保存し、ローカルブラウザでプレビュー・確認・<code>.pptx</code> ダウンロードが可能。</td>
    </tr>
    <tr>
      <td><strong>MCP サーバー &amp; Skills over MCP</strong></td>
      <td><code>stdio</code>（共有 Web UI デーモン自動起動）と Streamable HTTP の両方に対応。<code>skills/list</code>・<code>skills/get</code> でエージェントへ手順を自動配布。</td>
    </tr>
  </tbody>
</table>

<table>
  <tr>
    <td width="50%"><img src="docs/assets/slides/slide-02.png" alt="01 // Why rust-pptx" /></td>
    <td width="50%"><img src="docs/assets/slides/slide-05.png" alt="03 // Core Capabilities" /></td>
  </tr>
</table>

## アーキテクチャ

```mermaid
flowchart LR
    Agent["AI エージェント / IDE<br/>(MCP クライアント)"] -->|stdio / Streamable HTTP| MCP["rust-pptx MCP サーバー<br/>(Tools · Prompts · Resources · Skills)"]
    CLI["ターミナル"] -->|check / preview / build / update| Core
    Browser["ローカルブラウザ<br/>127.0.0.1:3000"] -->|REST API + SPA| Web["内蔵 Web UI<br/>(Projects · Kits · Brands · Layouts)"]

    MCP --> Core["コアエンジン"]
    Web --> Core

    subgraph Core["静的シングルバイナリ（Rust）"]
      direction TB
      SQLite[("SQLite WAL ストア<br/>projects · slides · revisions<br/>kits · brands · layouts")]
      Val["SVG バリデータ &amp; Slop リンタ"]
      Resvg["resvg PNG レンダラー"]
      OOXML["DrawingML · ネイティブグラフ (.xlsx)<br/>ラウンドトリップ · OOXML ポストフライト"]
    end

    OOXML --> PPTX["編集可能な .pptx<br/>（PowerPoint 修復警告ゼロ）"]
```

<table>
  <tr>
    <td width="50%"><img src="docs/assets/slides/slide-03.png" alt="02 // System Architecture" /></td>
    <td width="50%"><img src="docs/assets/slides/slide-06.png" alt="04 // Zero-Repair Pipeline" /></td>
  </tr>
</table>

## クイックスタート

### 1. インストール

**GitHub Releases から取得**（[最新リリース](https://github.com/hirakawaxxx/rust-pptx/releases)）:

- macOS (Apple Silicon): `rust-pptx-aarch64-apple-darwin.tar.gz`
- macOS (Intel): `rust-pptx-x86_64-apple-darwin.tar.gz`
- Linux (x86_64): `rust-pptx-x86_64-unknown-linux-gnu.tar.gz`
- Windows (x86_64): `rust-pptx-x86_64-pc-windows-msvc.zip`

**または Cargo でソースからインストール:**

```bash
cargo install --git https://github.com/hirakawaxxx/rust-pptx
```

**セルフアップデート:**

```bash
rust-pptx update                # GitHub Releases の最新バイナリへ更新
rust-pptx update --from-source  # main ブランチ最新からビルドして更新
```

### 2. MCP サーバー設定（推奨: `stdio` モード）

MCP クライアントに以下を追加します。`stdio` 起動時は共有バックグラウンド Web UI（`http://127.0.0.1:3000/`）を 1 プロセスだけ自動起動します（無効化は `--no-web`）：

```json
{
  "mcpServers": {
    "rust-pptx": {
      "command": "rust-pptx",
      "args": ["stdio"]
    }
  }
}
```

Streamable HTTP サーバーとして常駐起動する場合：

```bash
rust-pptx serve --port 3000
# MCP:    http://127.0.0.1:3000/mcp
# Web UI: http://127.0.0.1:3000/
```

バックグラウンド Web UI サーバーの停止は `rust-pptx stop` を実行します。

**Claude Code プラグインとして入れる場合**（`rust-pptx-deck` スキルを同梱し、`rust-pptx stdio` を起動します。バイナリは `PATH` に置いてください）：

```text
/plugin marketplace add hirakawaxxx/rust-pptx
/plugin install rust-pptx@rust-pptx
```

デッキ作成ガイドの原本は [`assets/skills/rust-pptx-deck/`](assets/skills/rust-pptx-deck/) にあり、`get_deck_guide`・`skill://` リソース・MCP Skills 拡張（`skills/list` / `skills/get`）・プラグインのどれからでも同じ内容が届きます。管理の決まりは [`assets/skills/README.md`](assets/skills/README.md) を参照してください。

### 3. CLI コマンド

```bash
# SVG コントラクト検証
rust-pptx check slide1.svg slide2.svg [--json]

# 内蔵 resvg で PNG プレビュー生成
rust-pptx preview -i slide1.svg -o preview.png [--scale 1.0]

# SVG 群または SQLite プロジェクトからネイティブ PPTX を生成
rust-pptx build -o deck.pptx -i slide1.svg -i slide2.svg [--native-charts]
rust-pptx build -o deck.pptx --project <project_id> [--native-charts]

# 既存 PPTX テンプレートを保持したまま差し替え・追加（ラウンドトリップ）
rust-pptx build -o out.pptx --base template.pptx --replace 2=slide2.svg -i append.svg

# 保存済みプロジェクト・リビジョン履歴の確認
rust-pptx project list
rust-pptx project show <project_id>
rust-pptx project history <project_id> <page_index>
```

<div align="center">
  <img src="docs/assets/slides/slide-07.png" alt="05 // Quick Start" width="76%" />
</div>

---

## リファレンス詳細

<details>
<summary><strong>MCP ツール一覧（全 12 ツール）</strong></summary>

| ツール名 | 用途 |
|---|---|
| `ping` | 疎通・バージョン確認 |
| `create_project` | SQLite にプロジェクト作成（任意の `brand_id`・`design_spec` 指定可） |
| `list_projects` | 保存済みプロジェクト一覧 |
| `upsert_slide` | スライド SVG・ノート保存、リビジョン追加、SVG & Slop 検証を実行 |
| `get_slide` | 指定ページの現行 SVG・ノート・`page_rhythm`・`layout_id` を取得 |
| `preview_slide` | 内蔵 `resvg` で PNG プレビューを返却（目視 QA 用） |
| `export_pptx` | ネイティブ `.pptx` を出力（`native_charts`・`base_pptx_path` 対応） |
| `list_design_assets` | 内蔵＋保存済みの Design Kits / Brands / 無彩色 Layouts 一覧 |
| `get_design_asset` | Brand トークン・指針、Layout SVG＋`data-pptx-bounds` スロット、Kit 詳細を取得 |
| `save_design_asset` | ユーザー独自の Kit / Brand / Layout を SQLite に作成・更新 |
| `import_pptx_kit` | 既存 `.pptx` の `theme1.xml` とスライド配置枠から Kit（Brand + Layouts）を自動抽出 |
| `get_deck_guide` | デッキ作成スキルの任意のファイルを返す（`overview`、全ファイル一覧の `index`、`anti-slop` などの短い名前、`references/native-charts.md` などのパス） |

</details>

<details>
<summary><strong>内蔵 Design Kits（Brand 3 種 × 無彩色 Layout 11 種）</strong></summary>

- **内蔵 Brand（`builtin:*`）**: `builtin:editorial-light` / `builtin:corporate-clean` / `builtin:technical-dark`
- **内蔵 Layout（`builtin:*`、16:9・`data-pptx-bounds` 付き）**:
  - `cover`: `builtin:cover-editorial`
  - `toc`: `builtin:toc-numbered`
  - `section`: `builtin:section-split`
  - `content`: `builtin:content-kpi-hero`, `builtin:content-asymmetric-split`, `builtin:content-comparison-table`, `builtin:content-timeline`, `builtin:content-process-flow`, `builtin:content-two-column-prose`, `builtin:content-quote-focus`
  - `ending`: `builtin:ending-summary`

</details>

<details>
<summary><strong>開発・テスト</strong></summary>

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo audit
```

設計ドキュメントと調査レポートは [`devdocs/`](devdocs/README.md) にあります。

</details>

## ライセンス

MIT — 詳細は [LICENSE](LICENSE) を参照してください。
