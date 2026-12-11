# ページリズム（`page_rhythm`）

`upsert_slide` 呼び出し時に任意引数 `page_rhythm`（`anchor` / `dense` / `breathing`）を付与し、デッキ全体で `dense` が 3 ページ以上連続しないよう `breathing`（余白の大きい呼吸ページ）を意図的に挟む。Web UI 上では 6 本の縦バー計器（`dense`: 6/6、`anchor`: 4/6、`breathing`: 2/6）として可視化される。
