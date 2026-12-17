# `rust-pptx` SVG Contract (MVP / `ppt-master` Compatible)

本ドキュメントは `rust-pptx` が受理し、PowerPoint / Keynote 向けの編集可能なネイティブ DrawingML 図形へ変換する SVG の規約です。

## 1. 基本方針（Fail-Closed）
- 本規約で許可されていない要素・属性が含まれる SVG は、無視して続行せず検証エラー（`invalid`）として拒否します。
- すべてのスライドは 16:9 キャンバス（`1280 x 720`、1px = 9,525 EMU → `12,192,000 x 6,858,000 EMU`）を基準とします。

## 2. ルート要素の必須条件
- ルート要素は `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">` としてください。
- `viewBox` 属性は必須であり、4 つの有限数値（`minX minY width height`、`width > 0`、`height > 0`）で指定してください。

## 3. 許可要素（MVP）
| カテゴリ | 要素 | DrawingML 変換の扱い |
|---|---|---|
| 構造・メタデータ | `svg`, `defs`, `g`, `a`, `title`, `desc` | `<g>` はスタイルと `transform` を子要素へ継承、`<a href="https://...">` は DrawingML 外部リンク（`a:hlinkClick`）へ変換 |
| 基本図形 | `rect`, `circle`, `ellipse` | ネイティブプリセット図形（`rect` / `roundRect` / `ellipse`、回転時は 3 次ベジェ曲線へ厳密変換） |
| 線・パス | `line`, `polygon`, `polyline`, `path` | ネイティブカスタム図形（`a:custGeom`、楕円弧含む） |
| テキスト | `text`, `tspan` | ネイティブテキストボックス（`p:sp txBox="1"` + `p:txBody`、全角/半角幅推定および独立 `tspan x/y` 対応） |
| 画像 | `image` | `ppt/media/` 埋め込み + `<p:pic>`（PNG / JPEG / GIF の data URI または `project_dir` 内のローカルファイル） |
| グラデーション・定義 | `linearGradient`, `radialGradient`, `stop`, `use` | `fill="url(#id)"` を `<a:gradFill>`、`<use href="#id">` を対象要素展開へ変換 |
| 線端マーカー | `marker` | `marker-start` / `marker-end` を `<a:headEnd>` / `<a:tailEnd>` へ変換（§5.1） |

## 4. 禁止事項
- 許可リスト外の要素: `foreignObject`, `script`, `style`, `filter`, `fe*`, `animate*`, `clipPath`, `mask`, `pattern`, `switch`, `iframe` 等。
- イベントハンドラ属性: `onclick`, `onload` など `on` で始まる属性全般。
- `javascript:` スキームを含む `href` / `xlink:href`。

## 5. スタイル・テキスト推奨事項
- 色指定は `#RRGGBB` または `rgb(...)`、透明度は `fill-opacity` / `stroke-opacity` / `opacity` を使用してください。
- フォントサイズは `px` 単位で指定してください（DrawingML 出力時に `1px = 0.75pt` として換算されます）。
- 複数行テキストは `<text>` 内で `<tspan dy="...">` を用いて行分割してください。

### 5.1 線端マーカー・破線・角の処理
`marker-start` / `marker-end` は `<line>` / `<path>` / `<polyline>` の直接属性としてのみ指定できます（インライン `style` や `<g>` からの継承は不可、`marker-mid` は不可）。参照先は `url(#id)` 形式のローカル `<marker>` で、次の形に限りネイティブの線端へ変換します。どれにも当てはまらないマーカーは検証エラーになります。

| マーカーの子要素（1 つだけ） | DrawingML |
|---|---|
| 3 頂点の `<polygon>`、または `M`/`L` 3 点 + `Z` の `<path>` | `triangle` |
| `M`/`L` 3 点で閉じない `<path>`（`fill="none"` 必須） | `arrow` |
| 凸の 4 頂点 `<polygon>` / 閉じた `<path>` | `diamond` |
| 凹の 4 頂点 `<polygon>` / 閉じた `<path>` | `stealth` |
| `<circle>` / `<ellipse>` | `oval` |

- `orient` は `auto` か `auto-start-reverse`。PowerPoint の線端は常に外向きなので、先端は右向き（+x）に描き、`marker-start` には `orient="auto-start-reverse"` を使ってください。内向きになる指定はエラーです。
- サイズは `markerWidth`（線方向）/ `markerHeight`（幅方向）を線幅の倍数として `sm`（2 以下）/ `med` / `lg`（3.5 以上）に丸めます。`markerUnits="userSpaceOnUse"` は線幅で割って換算します。
- PowerPoint は線端を線の色で描くため、マーカーの色が線の色と違うと警告（`marker_color_mismatch`）が出ます。

`stroke-dasharray` は SVG では絶対長、DrawingML では線幅の倍数なので、値を線幅で割って変換します。比が DrawingML のプリセット（`sysDot` 1:1、`sysDash` 3:1、`dot` 1:3、`dash` 4:3、`lgDash` 8:3、`dashDot` 4:3:1:3 など）に一致すれば `<a:prstDash>`、それ以外はすべての区間を `<a:custDash>` で再現します。負の値や全部 0 の配列はエラーです。

`stroke-miterlimit`（1〜21474.83647）は `<a:miter lim>`（1 = 100000）へ変換します。`stroke-linejoin="miter"` で上限の指定がない場合は `lim="800000"` を出力します。
