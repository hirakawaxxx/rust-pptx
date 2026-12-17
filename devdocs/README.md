# rust-pptx 開発ドキュメント

rust-pptx の設計ドキュメントと調査レポートの置き場です。利用者向けの説明は [README](../README.md)、GitHub Pages のサイトは [`docs/`](../docs/)、エージェント向けのデッキ作成ガイドは [`assets/skills/`](../assets/skills/) にあり、ここには置きません。

| フォルダ | 置くもの |
|---|---|
| [`design/`](design/) | 設計ドキュメント。何をどう作るか、なぜそう決めたか |
| [`research/`](research/) | 調査レポート。検証結果、他製品や事例の分析、計測 |

## 書き方

- ファイル名は `YYYY-MM-DD-<英小文字とハイフンの slug>.md`。日付は書き始めた日。画像は `<design|research>/assets/<ファイル名から .md を除いたもの>/` に置く。
- 先頭に front matter を書く。

  ```yaml
  ---
  title: 何を決めた／調べたかが分かる題名
  status: draft
  related: []   # PR・issue・他の文書へのリンク
  ---
  ```

- status
  - design：`draft` → `proposed`（PR でレビュー中）→ `accepted`。採らなかったものは `rejected`、後の文書に置き換えたものは `superseded` にして、本文の冒頭に置き換え先へのリンクを書く。
  - research：`draft` → `final`。final の後で追加の調査をしたら新しい文書にする。
- 見出しの目安
  - design：背景 / 決めたこと / 検討した他の案 / 影響 / 未決事項
  - research：結論 / 調べたもの / 結果 / 提案 / 注意
- 古くなった文書も消さずに status を変える。
- 公開リポジトリなので、第三者の画像や資料の原寸、社外秘、個人情報は入れない。出典は書くが、取得したデータは置かない。
- 文書を足したら下の索引に 1 行足す（新しいものを上に）。

## 索引

### 設計ドキュメント

- 2026-12-17 [スキル文書を 1 フォルダで管理し、MCP とプラグインで丸ごと配信する](design/2026-12-17-skill-docs-delivery.md)

### 調査レポート

- 2026-12-17 [素のエージェントは get_deck_guide を読むか（headless Claude Code 89 試行の実測）](research/2026-12-17-deck-guide-read-rate.md)
- 2026-12-17 [ppt-master 原本スキルと rust-pptx 同梱ガイドの比較](research/2026-12-17-ppt-master-skill-comparison.md)
- 2026-12-17 [slideland 図解事例の分析と rust-pptx への提案](research/2026-12-17-slideland-diagram-study.md)
- 2026-12-17 [rust-pptx v0.2.0 リリース前検証レポート](research/2026-12-17-v0.2.0-release-verification.md)
