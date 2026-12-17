# ページリズム（`page_rhythm`）

`upsert_slide` 呼び出し時に任意引数 `page_rhythm`（`anchor` / `dense` / `breathing`）を付与し、各ページの役割を宣言する。`anchor` は表紙・章扉・目次・締め、`dense` は複数要素の統合・データ・参照情報、`breathing` は一つの焦点だけを置く軽いページ。配分は傾向であってノルマではなく、間を作るための空ページは足さない。ロースター全体の確認方法は [plan-core.md](plan-core.md) §4 にある。Web UI 上では 6 本の縦バー計器（`dense`: 6/6、`anchor`: 4/6、`breathing`: 2/6）として可視化される。
