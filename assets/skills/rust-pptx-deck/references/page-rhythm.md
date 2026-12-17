# ページリズム（`page_rhythm`：文字量レベル 1〜5）

`page_rhythm` は各ページの **文字量レベル** を 1〜5 の整数で宣言する引数。`upsert_slide` に渡すと、Anti-Slop の `text_wall`（文字の詰め込み）と `card_overload`（カードの乱立）の上限がそのレベルに合わせて変わる。デッキ全体では、一言だけのページと情報を詰めたページを意図的に混ぜて緩急をつける。

## レベル定義

文字数は「CJK 換算」：日本語・全角は 1 字、ASCII（英数字）は 0.5 字。空白は数えない。

| レベル | 名前 | 典型ページ | 文字量の上限 | カードの上限 |
|---|---|---|---|---|
| 1 | 一言（statement） | 表紙、章扉、背景写真の上に 1 メッセージ、締めの一言 | 80 字 | 角丸カード 1 枚まで（同サイズ 1 枚まで） |
| 2 | 要点（focus） | KPI ヒーロー、引用、目次、主張 1 つ＋補足 2〜3 行 | 160 字 | 角丸 2 枚まで（同サイズ 2 枚まで） |
| 3 | 標準（standard） | 主張＋要点 3〜5 個、グラフや図 1 つ＋注釈 | 300 字 | 角丸 3 枚まで（同サイズ 2 枚まで） |
| 4 | 詳細（dense） | 比較表、注釈つきの分析グラフ、2〜3 カラムの解説 | 550 字（200 字未満なら `rhythm_underfilled`） | 角丸 5 枚まで（同サイズ 4 枚まで） |
| 5 | 自由（free） | 参考資料、付録、配布用の読み物ページ | 上限なし（300 字未満なら `rhythm_underfilled`） | 上限なし |

- 省略時は、そのページに保存済みのレベル → `layout_id` の推奨レベル → 3 の順で決まる。
- `rhythm_underfilled` は「4〜5 を宣言したのに中身が薄い」ページへの警告。根拠の数字・出典・注釈を足すか、レベルを下げる。
- レベル 4〜5 でも `flat_hierarchy`（見出しは本文の 1.6 倍以上）などほかの警告はそのまま効く。詰めるほど見出しと本文の差をはっきりさせる。
- レベル 4〜5 では詳細を `speaker_notes` に逃がしすぎない。読み物として配る資料なら、スライド上に書いてよい。

## デッキ全体の組み立て

- 1 ページ目の表紙と章扉は 1。結論ページは 2〜3。
- 中身のページは 3 を基本にし、根拠を見せるページは 4、配布資料の付録は 5 にする。
- 4〜5 が 3 ページ以上続くと `consecutive_dense_slides`。間に 1〜2 を挟んで一息つかせる。
- 1〜2 が 4 ページ以上続くと `consecutive_light_slides`。スカスカに見えるので、根拠を 3〜4 のページにまとめる。
- 目安の配分（10〜15 枚の報告資料）：1 が 2〜3 枚、2 が 2〜3 枚、3 が 4〜6 枚、4 が 2〜4 枚。

## 内蔵 Layout の推奨レベル

| Layout | レベル |
|---|---|
| `builtin:cover-editorial`、`builtin:section-split` | 1 |
| `builtin:toc-numbered`、`builtin:content-kpi-hero`、`builtin:content-quote-focus` | 2 |
| `builtin:content-asymmetric-split`、`builtin:content-timeline`、`builtin:content-process-flow`、`builtin:ending-summary` | 3 |
| `builtin:content-comparison-table`、`builtin:content-two-column-prose` | 4 |

## MCP 以外での指定

- Web UI：SOURCE タブの RHYTHM セレクタで選んで保存する。スライド一覧には 5 本バーで表示される。
- CLI：`rust-pptx check --rhythm 4 slide.svg` で全ファイルのレベルを指定する。ファイルごとに変えるときは `<svg data-page-rhythm="4" ...>` を書く（`--rhythm` が優先）。
- 旧形式の `anchor` / `breathing` / `dense` も受け付け、それぞれ 1 / 2 / 4 として扱う。
