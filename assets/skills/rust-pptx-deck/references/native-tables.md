# ネイティブテーブル（PowerPoint で編集可能な表）

比較表やマトリクスを PowerPoint ネイティブの表（`<a:tbl>`）として出力したい場合は、`<g data-pptx-replace-with="table">` の中に `<metadata type="application/json">` とフォールバック SVG を記述する。

```xml
<g data-pptx-replace-with="table" data-x="64" data-y="160" data-width="1152" data-height="400">
  <metadata type="application/json">
    {"headers":["項目","案A","案B"],"rows":[["速度","高速","中"],["コスト","低","高"]],"header_bg":"#18181B","header_text":"#FFFFFF"}
  </metadata>
  <rect x="64" y="160" width="1152" height="400" fill="#F4F4F5"/>
</g>
```

- `headers`（見出し行、省略可）と `rows` は同じ列数。JSON の未知のキーはエラー。
- 表全体: `col_widths` / `row_heights`（相対比。`row_heights` は見出し行を含む）、`header_bg`, `header_text`, `row_bg`, `alt_row_bg`, `band_row`（`false` で縞なし）, `text_color`, `border_color`, `border_width`（px）, `font_size`（px）, `font_family`。
- セルは文字列、`null`、またはオブジェクト: `text`（`\n` で改行）, `fill`, `fill_opacity`, `color`, `align`（`l` / `ctr` / `r`。数値列は `r`）, `valign`（`top` / `middle` / `bottom`）, `bold`, `font_size`, `borders`。
- 結合: 左上のセルに `col_span` / `row_span`、覆われるセルはすべて `{"merge_continuation": true}`（空のまま）。
- 辺ごとの罫線: `"borders": {"left"|"right"|"top"|"bottom"|"diagonal_down"|"diagonal_up": {"style": "none"} または {"style": "solid", "color": "#DC2626", "width": 2}}`。
- 書式の混在: `text` の代わりに `paragraphs`。要素は文字列か `{"align": …, "text": …}` か `{"runs": [{"text", "bold", "italic", "underline", "strike", "color", "font_size"}]}`。

```json
{"headers":[{"text":"項目"},{"text":"2024","col_span":2,"align":"ctr"},{"merge_continuation":true}],
 "rows":[[{"text":"売上","row_span":2},{"text":"120","align":"r"},{"text":"135","align":"r"}],
         [{"merge_continuation":true},{"paragraphs":[{"runs":[{"text":"12","bold":true,"color":"#16A34A"},{"text":" (+3)"}]}],"align":"r"},"—"]]}
```
