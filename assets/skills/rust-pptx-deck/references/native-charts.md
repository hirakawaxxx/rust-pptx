# ネイティブグラフ（PowerPoint でデータ編集可能なグラフ）

グラフを PowerPoint のネイティブチャート（埋め込み Excel 付き）として出力したい場合は、`<g data-pptx-replace-with="chart">` の中に `<metadata type="application/json">` とフォールバック用の視覚 SVG を並べて記述する。

- 対応 `type`: `column`（縦棒）, `bar`（横棒）, `line`（折れ線）, `pie`（円・1 系列のみ）
- 必須属性: `data-x`, `data-y`, `data-width`, `data-height`（または JSON 内 `bounds` / 子 `<rect>`）
- `preview_slide`（PNG）ではフォールバック SVG が描画され、`export_pptx(native_charts: true)` 時のみネイティブグラフへ置換される。

```xml
<g data-pptx-replace-with="chart" data-x="80" data-y="180" data-width="540" data-height="360">
  <metadata type="application/json">
    {"type":"column","title":"売上推移","categories":["2023","2024","2025"],"series":[{"name":"A社","values":[120,145,168],"color":"#2563EB"}]}
  </metadata>
  <rect x="80" y="180" width="540" height="360" fill="#F8FAFC" rx="8"/>
</g>
```
