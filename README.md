# rust-pptx

[![CI](https://github.com/hirakawaxxx/rust-pptx/actions/workflows/ci.yml/badge.svg)](https://github.com/hirakawaxxx/rust-pptx/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/hirakawaxxx/rust-pptx)](https://github.com/hirakawaxxx/rust-pptx/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-orange.svg)](LICENSE)

SVG ベースのスライド設計からネイティブ DrawingML の PowerPoint（`.pptx`）を生成する、静的シングルバイナリの CLI / MCP サーバーです。  
[ppt-master](https://github.com/hugohe3/ppt-master) のワークフロー・品質チェック思想をベースに、外部ランタイム不要の単一バイナリとして再構築しています。

- ドキュメント: https://hirakawaxxx.github.io/rust-pptx/

## 主な機能

- **SVG → ネイティブ PPTX 変換**: `1280×720`（16:9）の SVG を編集可能な DrawingML シェイプ・テキスト・グラデーション・埋め込み画像・スピーカーノートへ変換
- **SVG コントラクト検証 & 品質リント**: 必須属性・禁止要素の fail-closed 検証と、視認性・レイアウトに関する非ブロッキング警告
- **OOXML ポストフライト検証**: `.pptx` 書き出し前に XML 整形式・`.rels` 参照整合性・`[Content_Types].xml`・`cNvPr` ID 重複・`srgbClr` 値を自動検証
- **SQLite 永続化 & リビジョン管理**: プロジェクト・スライド・エクスポート履歴を `~/.rust-pptx/store.db`（`--db` / `RUST_PPTX_DB` で変更可）に保存し、履歴確認やロールバックに対応
- **内蔵 Web UI**: プロジェクト・スライド一覧、PNG プレビュー、`.pptx` ダウンロード、および Design Kits / Brands / Layouts の一覧・詳細ビューをローカルブラウザで提供
- **Design Kit / Brand / Layout システム**: 内蔵 Brand 3 種＋無彩色ワイヤーフレーム Layout 11 種（`data-pptx-bounds` 付き）に加え、手元の参考資料や既存 `.pptx` から Brand / Layout を抽出・保存して再利用可能
- **MCP サーバー（stdio / Streamable HTTP）**:
  - ツール: `ping`, `create_project`, `list_projects`, `upsert_slide`, `get_slide`, `preview_slide`, `export_pptx`, `list_design_assets`, `get_design_asset`, `save_design_asset`, `import_pptx_kit`
  - リソース・プロンプト・**Skills over MCP**（`skills/list`, `skills/get`）に対応し、エージェントへスライド作成ワークフローやテンプレートを配布可能

## インストール

### GitHub Releases から取得

[Releases](https://github.com/hirakawaxxx/rust-pptx/releases) から対象 OS/アーキテクチャ向けのアーカイブを取得し、パスの通ったディレクトリへ配置してください。

- macOS (Apple Silicon): `rust-pptx-aarch64-apple-darwin.tar.gz`
- macOS (Intel): `rust-pptx-x86_64-apple-darwin.tar.gz`
- Linux (x86_64): `rust-pptx-x86_64-unknown-linux-gnu.tar.gz`
- Windows (x86_64): `rust-pptx-x86_64-pc-windows-msvc.zip`

### Cargo でソースからインストール

```bash
cargo install --git https://github.com/hirakawaxxx/rust-pptx
```

### アップデート

```bash
# GitHub Releases から最新バイナリへ更新
rust-pptx update

# main ブランチから cargo install で更新
rust-pptx update --from-source
```

## MCP サーバー設定

### stdio モード（推奨）

各エージェントセッションから `rust-pptx stdio` を起動します。デフォルトで共有のバックグラウンド Web UI（`http://127.0.0.1:3000/`）を 1 プロセスだけ自動起動します（無効化する場合は `--no-web`）。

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

バックグラウンドで起動した Web UI サーバーを停止するには以下を実行します。

```bash
rust-pptx stop
```

### Streamable HTTP モード

常駐サーバーとして起動し、HTTP 経由で接続する場合:

```bash
rust-pptx serve --port 3000
```

- MCP エンドポイント: `http://127.0.0.1:3000/mcp`
- Web UI: `http://127.0.0.1:3000/`

## CLI コマンド

```bash
# SVG の検証
rust-pptx check slide1.svg slide2.svg [--json]

# SVG の PNG プレビュー生成
rust-pptx preview -i slide1.svg -o preview.png [--scale 1.0]

# ローカル SVG 群、または SQLite 上のプロジェクトから PPTX を生成（--native-charts でネイティブグラフ出力）
rust-pptx build -o deck.pptx -i slide1.svg -i slide2.svg [--native-charts]
rust-pptx build -o deck.pptx --project <project_id> [--native-charts]

# 既存 PPTX テンプレートを維持したままスライドを差し替え・追加（ラウンドトリップ）
rust-pptx build -o out.pptx --base template.pptx --replace 2=slide2.svg -i append.svg [--native-charts]

# 保存済みプロジェクト・履歴の確認
rust-pptx project list
rust-pptx project show <project_id>
rust-pptx project history <project_id> <page_index>
```

## 開発・テスト

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
