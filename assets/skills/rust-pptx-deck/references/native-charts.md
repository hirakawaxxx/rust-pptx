# ネイティブグラフ（PowerPoint でデータ編集可能なグラフ）

グラフを PowerPoint のネイティブチャート（埋め込み Excel 付き）として出力したい場合は、`<g data-pptx-replace-with="chart">` の中に `<metadata type="application/json">` とフォールバック用の視覚 SVG を並べて記述する。

- 必須属性: `data-x`, `data-y`, `data-width`, `data-height`（または JSON 内 `bounds` / 子 `<rect>`）
- `preview_slide`（PNG）ではフォールバック SVG が描画され、`export_pptx(native_charts: true)` 時のみネイティブグラフへ置換される。置換されるのはグループ全体なので、グラフ外の注記や出典はグループの外に置く。
- JSON の未知のキーはエラー（タイプミスを黙って無視しない）。色は `#RRGGBB` / `RRGGBB` / CSS 色名。

```xml
<g data-pptx-replace-with="chart" data-x="80" data-y="180" data-width="540" data-height="360">
  <metadata type="application/json">
    {"type":"column","title":"売上推移","categories":["2023","2024","2025"],"series":[{"name":"A社","values":[120,145,168],"color":"#2563EB"}]}
  </metadata>
  <rect x="80" y="180" width="540" height="360" fill="#F8FAFC" rx="8"/>
</g>
```

## 対応 `type` とデータの形

| type | データ | 主なオプション |
|---|---|---|
| `column` / `bar` | `categories` + `series[].values` | `grouping`: `clustered`(既定) / `stacked` / `percentStacked`、`gap_width` 0..500、`overlap` -100..100、`series[].point_colors` |
| `line` | 同上（`null` で線を途切れさせる） | `grouping`: `standard` / `stacked` / `percentStacked`、`line_style`: `lineMarker`(既定) / `line`、`point_colors` で特定点だけ強調 |
| `area` | 同上 | `grouping` は line と同じ、`series[].fill_opacity` 0..1 |
| `pie` / `doughnut` / `pieOfPie` / `barOfPie` | 1 系列のみ | `hole_size` 10..90（doughnut）。スライス色は `style.colors` か `point_colors` |
| `radar` / `radarMarkers` / `radarFilled` | `categories` + `series[].values` | |
| `scatter` | `series[].x` + `series[].y` | `scatter_style`: `marker`(既定) / `lineMarker` / `line` / `smoothMarker` / `smooth` |
| `bubble` | `series[].x` + `y` + `size` | |
| `combo` | `categories` + 各系列に `type`（`column` / `line` / `area`） | `series[].axis: "secondary"` で右側の第 2 軸 |
| `stock` | `categories`（日付文字列可）+ 4 系列（始値・高値・安値・終値の順） | |
| `treemap` / `sunburst` | `levels[階層][点]`（上位階層が先）+ `values` | |
| `histogram` | `values` | |
| `pareto` / `funnel` | `categories` + `values` | |
| `waterfall` | `categories` + `values` | `subtotals`: 合計として描く点の index |
| `boxWhisker` | `series[].values`（任意で `series[].categories`） | |

`treemap` 以下の 7 種は Office 2016 以降の拡張グラフ（ChartEx）。PowerPoint 2016 以降 / Microsoft 365 では表示・編集できるが、LibreOffice・Keynote・Google スライドでは表示されない。

## 共通オプション

- `title`: グラフタイトル
- `show_legend`（既定: 通常グラフは `true`、ChartEx は `false`）、`legend_position`: `bottom` / `top` / `left` / `right`
- `data_labels`（column / bar / line / area / combo のみ）: `true` または `{"position": …, "number_format": "0.0"}`。`position` は 集合縦横棒 `outside_end` / `inside_end` / `inside_base` / `center`、積み上げ棒は `outside_end` 以外、折れ線 `above` / `below` / `center` / `left` / `right`、面は指定不可
- `axes`: `category` / `value` / `secondary_value`（scatter・bubble は `x` / `y`）。各軸に `title`, `minimum`, `maximum`, `major_unit`, `number_format`, `reverse`, `visible`, `major_gridlines`
- `style`: `colors`（系列・スライス・タイルの配色順）, `text_color`, `axis_color`, `grid_color`

```json
{"type":"combo","title":"売上と利益率","categories":["Q1","Q2","Q3"],
 "series":[{"name":"売上","type":"column","values":[30,40,50]},
           {"name":"利益率","type":"line","axis":"secondary","values":[0.10,0.15,0.12]}],
 "axes":{"value":{"title":"百万円"},"secondary_value":{"number_format":"0%"}}}
```
