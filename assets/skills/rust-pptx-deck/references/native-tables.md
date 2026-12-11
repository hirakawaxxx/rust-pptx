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
