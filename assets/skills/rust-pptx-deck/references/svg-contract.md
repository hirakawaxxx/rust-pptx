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

## 4. 禁止事項
- 許可リスト外の要素: `foreignObject`, `script`, `style`, `filter`, `fe*`, `animate*`, `clipPath`, `mask`, `pattern`, `marker`, `switch`, `iframe` 等。
- イベントハンドラ属性: `onclick`, `onload` など `on` で始まる属性全般。
- `javascript:` スキームを含む `href` / `xlink:href`。

## 5. スタイル・テキスト推奨事項
- 色指定は `#RRGGBB` または `rgb(...)`、透明度は `fill-opacity` / `stroke-opacity` / `opacity` を使用してください。
- フォントサイズは `px` 単位で指定してください（DrawingML 出力時に `1px = 0.75pt` として換算されます）。
- 複数行テキストは `<text>` 内で `<tspan dy="...">` を用いて行分割してください。
