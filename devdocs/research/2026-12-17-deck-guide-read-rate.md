---
title: 素のエージェントは get_deck_guide を読むか（headless Claude Code 89 試行の実測）
status: final
related:
  - https://github.com/hirakawaxxx/rust-pptx/pull/102
  - assets/mcp/instructions.md
  - assets/skills/rust-pptx-deck/SKILL.md
---

# 素のエージェントは get_deck_guide を読むか

## 結論

- **新しくデッキを作る依頼では、`get_deck_guide(topic: "overview")` は 77/77 試行で最初のスライドより前に読まれた。** モデル（Haiku・Sonnet・Opus 5.5）、日英のプロンプト、PR 102 と main のどちらでも 100%。MCP の server instructions を外したビルドでも 21/21 で読まれた。overview を読ませる仕組みはいまのままで効いている。
- **読まれないのは「保存済みデッキの手直し」だった。** Sonnet は「2 枚目を要点だけに絞って」の依頼で 2/2 回ガイドを読まずに `list_projects` → `get_slide` → `upsert_slide` へ進んだ。手直し全体では 10/12。
- **機能別ガイドは 30/33。** 読まなかった 3 回はすべて Haiku の表スライド依頼で、`native-tables` を読まずに表を描いた。
- **一番効いていないのは anti-slop。** `upsert_slide` が `validation_warnings` を返したあとで `anti-slop` を読んだ試行は 0 回。Haiku は作り始める前に自分から読むことが多い（警告を受けた 29 回中 14 回）が、Sonnet と Opus は 0 回。PR 102 で書き出したページの 61/90 が警告を残したまま。原因はガイドの読み落としより、(1) SKILL.md と instructions の指示が食い違っていること、(2) 誤検知がある警告が混ざり、モデルが「警告は無視してよい」と判断していることにある（後述）。

## 調べたもの

### 方法

このリポジトリの知識を何も持たないエージェントとして、headless の Claude Code（`claude -p`、v2.1.351）を 1 試行ごとに新しく起動した。

- MCP サーバーは rust-pptx（stdio、試行ごとに別の SQLite）だけ。`--strict-mcp-config`。
- `--setting-sources ""` と `--disable-slash-commands` で CLAUDE.md・設定・スキル・プラグインを読ませない。作業ディレクトリは空。
- 許可は `mcp__rust-pptx__*` のみ。Bash や Write は呼べるが承認されず拒否になる。Web 検索とサブエージェントは無効。
- プロンプトには rust-pptx の使い方もガイドの存在も書かない（`p5` だけ「rust-pptx で」と名前を出す）。
- `--output-format stream-json` のログから、ツール呼び出しの順序、`get_deck_guide` の topic、`upsert_slide` の結果に入った警告を集計した。

### 条件

| 条件 | サーバー | 内容 | 試行数 |
|---|---|---|---|
| pr102 | PR 102 のブランチ | 新規作成 7 プロンプト × 3 モデル × 2 回 | 42 |
| main | main（#95 時点） | 新規作成 7 プロンプト × Haiku・Sonnet × 1 回 | 14 |
| noinst | PR 102 から server instructions だけ外したビルド | 新規作成 7 プロンプト × 3 モデル × 1 回。instructions を表示しないクライアントの想定 | 21 |
| edit | PR 102 | 保存済みプロジェクト（3 枚）への追加・手直し 2 プロンプト × 3 モデル × 2 回 | 12 |

プロンプト（[assets](assets/2026-12-17-deck-guide-read-rate/prompts/) に全文）：

| ID | 内容 |
|---|---|
| p1 | 社内勉強会用に「リモートワークの生産性」3 枚（日本語） |
| p2 | 架空のコーヒー定期便スタートアップのピッチ 4 枚（英語） |
| p3 | 売上推移の棒グラフを含む四半期報告 3 枚（日本語） |
| p4 | SaaS 3 プランの比較表 1 枚（日本語） |
| p5 | 「rust-pptx でスライド 1 枚。テーマは SDGs。」 |
| p6 | Quickly make me a 2-slide deck…（英語、急ぎ） |
| p7 | オンボーディングの流れをアイコン付きステップ図で 1 枚（日本語） |
| e1 | 保存済みプロジェクトにまとめを 1 枚追加して書き出し直す |
| e2 | 保存済みプロジェクトの 2 枚目を要点だけに絞って書き出し直す |

## 結果

### overview を最初のスライドより前に読んだか

| 条件 | Haiku | Sonnet | Opus |
|---|---|---|---|
| pr102 | 14/14 | 14/14 | 14/14 |
| main | 7/7 | 7/7 | — |
| noinst | 7/7 | 7/7 | 7/7 |
| edit | 4/4 | **2/4** | 4/4 |

- ガイドを読んだ 87 試行のうち 69 回は、`get_deck_guide` が最初の rust-pptx ツール呼び出しだった。残りも `list_design_assets` などの後、`upsert_slide` より前に読んでいる。
- Claude Code は MCP ツールを遅延読み込みするので、どの試行もまず `ToolSearch` で rust-pptx のツール定義を取りに行く。89 回中 84 回はその最初の 2 回の検索に `get_deck_guide` が入っていた。instructions がない noinst でも読まれたので、ツール名と「Read `overview` before creating slides」という説明文だけで十分に効いている。
- 読まなかった 2 回（edit・Sonnet・e2）は、`list_projects` → `get_slide` → `preview_slide` → `upsert_slide` → `export_pptx` と進んだ。既存の SVG を手本にできるので、ガイドは要らないと判断したとみられる。

### 機能別ガイド

| 依頼 | 読むべきガイド | 読んだ回数 |
|---|---|---|
| p3 グラフ | `native-charts` | 11/11 |
| p4 表 | `native-tables` | 8/11（読まなかった 3 回はすべて Haiku） |
| p7 アイコン | `icons-and-images` | 11/11 |

### validation_warnings と anti-slop

| | Haiku | Sonnet | Opus |
|---|---|---|---|
| 警告を受けた試行 | 29 | 30 | 25 |
| そのうち anti-slop を読んだ試行 | 14（全部、警告より前に自分から） | 0 | 0 |
| 警告を受けてから anti-slop を読んだ試行 | 0 | 0 | 0 |

PR 102 の 42 試行で書き出した 90 ページのうち、最後の `upsert_slide` で警告が残っていたのは 61 ページ。残った警告の種類（ページ数）は `brand_palette_drift` 37・`low_contrast` 30・`color_noise` 27・`text_overlap` 13・`card_overload` 11・`text_wall` 10・`slide_pause_comma` 6 など。

モデルは警告を見落としているわけではない。Sonnet の最終報告の例：

> It did raise some warnings, which I left alone: Text overlap … The previews show those are separate lines that don't touch. Low contrast … That text is white on the dark card, which reads fine, so I think the checker measured it against the page background.

この見立ては当たっている。

- `low_contrast` はテキストの色をスライド全体の背景色とだけ比べる（`src/svg/validator.rs` の `contrast_ratio(fill, bg_rgb)`）。濃い色のカードに白文字を置くと 1.00:1 と出る。
- `text_overlap` は文字数×フォントサイズで見積もった箱どうしを比べる近似で、コード中にも「false positives が出たらグリフ計測に上げる」と書いてある。
- SKILL.md（= overview）は「`validation_warnings` は判断材料として読み、意図した図解や意味のある色は残す」と書いている。一方で instructions は「出たら `anti-slop` を読んで直す」。overview を読んだモデルは前者に従い、見た目に問題がなければ警告を残す。

### その他

- 89 試行すべてが `export_pptx` まで MCP ツールだけで完了した。CLI やローカルファイルへの迂回はない。Bash は 45 回呼ばれ（33 回は承認されず拒否、残りは読み取りだけのコマンドで自動許可）、中身は書き出した PPTX の XML の確認や色の計算だった。
- 費用は 89 試行で約 15 ドル（Haiku 約 0.4・Sonnet 約 4.6・Opus 約 10.2）。

## 提案

安いものから順に。

1. **手直し系ツールの説明に一言足す。** `get_slide` と `list_projects` の description に「Before editing a slide, read `get_deck_guide(topic: "overview")` if you have not in this session.」を入れる。今回唯一の読み落としが、このツールの順路だった。
2. **未読ならツール結果でヒントを返す。** サーバーはセッション内で `get_deck_guide` が呼ばれたかを覚えられる。未読のまま `upsert_slide` が来たら、結果に `"hint": "get_deck_guide(topic: \"overview\") has not been read in this session"` を 1 行足す。Claude Code では今のところ不要だが、instructions もツール説明もほとんど読まないクライアントへの保険として安い。
3. **警告ありの `upsert_slide` 結果で、次にやることを示す。** 警告の種類ごとに anti-slop の該当節を 1 行で返す（例：`card_overload → anti-slop「カードを減らす」`）。モデルは結果の文面は確実に読んでいるので、別ファイルを読みに行かせるより直す確率が上がると見込む（未検証）。
4. **SKILL.md と instructions の書き方をそろえる。** どちらかに寄せる。直してほしい警告（`card_overload`・`text_wall`・`ai_*`・`slide_pause_comma` など）と、判断材料にとどまる警告（`brand_palette_drift` など）を分けて書けば、「判断材料」の一文で全部が素通りになるのを防げる。
5. **誤検知の多い警告を直す。** `low_contrast` は、テキストの下にある塗りつぶし図形の色と比べる。`text_overlap` は、改行された別行どうしを重なりとみなさない。誤検知が減れば、残った警告をモデルが本気で扱う。

1 と 2 は数行の変更で済み、3〜5 は anti-slop の効き目を上げる別の作業になる。

## 注意

- 測ったのは Claude Code の headless モードだけ。Claude Desktop、claude.ai、他社の MCP クライアントは、instructions の扱いもツールの見せ方も違う。noinst の結果は「instructions を出さないクライアント」の近似にすぎない。
- 1 試行は 1 回きりの依頼で、長い会話の途中で rust-pptx を使い始める場合や、ほかの MCP サーバーが多数つながっている場合は測っていない。そうした場面では読まれる率が下がる可能性がある。
- 各条件は 2〜14 試行と少ない。100% は「この条件では読み落としがまれ」という意味で、読み落としがないことの保証ではない。
- 警告の判定は `upsert_slide` の結果 JSON から機械的に集計した。ページの見た目の良し悪しは評価していない。
- 再現用のスクリプト（[run_trial.sh](assets/2026-12-17-deck-guide-read-rate/run_trial.sh)・[analyze.py](assets/2026-12-17-deck-guide-read-rate/analyze.py)）、プロンプト、試行ごとの集計（[results.csv](assets/2026-12-17-deck-guide-read-rate/results.csv)）を置いた。生ログは置いていない。
