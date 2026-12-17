# rust-pptx 開発ドキュメント

rust-pptx の設計ドキュメントと調査レポートの置き場です。利用者向けの説明は [README](../README.md) に、GitHub Pages のサイトは [`docs/`](../docs/) にあり、ここには置きません。エージェントが読むデッキ作成ガイド（スキル）は [`assets/skills/`](../assets/skills/) にあります。

## 置き場所

| フォルダ | 置くもの |
|---|---|
| [`design/`](design/) | 設計ドキュメント。何をどう作るか・なぜそう決めたか（ADR を含む） |
| [`research/`](research/) | 調査レポート。検証結果、他製品や事例の分析、計測 |
| [`templates/`](templates/) | 新しく書くときのひな形（[design](templates/design.md) / [research](templates/research.md)） |

画像は `research/assets/<文書のファイル名>/`（design も同様）に置き、本文から相対パスで参照します。

## 決まり

- **ファイル名**：`YYYY-MM-DD-<英小文字とハイフンの slug>.md`。日付は書き始めた日。
- **先頭の front matter**：`title`・`kind`（design / research）・`status`・`date`・`related` を書く。ひな形をコピーして使う。
- **status**
  - design：`draft`（書きかけ）→ `proposed`（PR でレビュー中）→ `accepted`（採用・実装済みまたは実装中）。採らなかったものは `rejected`、後の文書に置き換えたものは `superseded`（`superseded_by` に置き換え先を書く）。
  - research：`draft` → `final`。final になったら本文は直さず、追加の調査は新しい文書にする。
- **消さない**：古くなった設計も消さずに status を変える。決めた経緯を後から辿れるようにする。
- **公開リポジトリ**：第三者の画像や資料の原寸、社外秘の情報、個人情報は入れない。出典は書くが、取得したデータは置かない。
- **索引**：文書を足したら、下の一覧に 1 行足す（新しいものを上に）。

## 設計ドキュメント

| 日付 | 題名 | status |
|---|---|---|
| 2026-12-17 | [スキル文書を 1 フォルダで管理し、MCP とプラグインで丸ごと配信する](design/2026-12-17-skill-docs-delivery.md) | proposed |

## 調査レポート

| 日付 | 題名 | status |
|---|---|---|
| 2026-12-17 | [ppt-master 原本スキルと rust-pptx 同梱ガイドの比較](research/2026-12-17-ppt-master-skill-comparison.md) | final |
| 2026-12-17 | [slideland 図解事例の分析と rust-pptx への提案](research/2026-12-17-slideland-diagram-study.md) | final |
| 2026-12-17 | [rust-pptx v0.2.0 リリース前検証レポート](research/2026-12-17-v0.2.0-release-verification.md) | final |
