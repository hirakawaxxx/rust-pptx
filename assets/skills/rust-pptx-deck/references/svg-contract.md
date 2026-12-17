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
| 構造・メタデータ | `svg`, `defs`, `g`, `a`, `title`, `desc` | `<g>` はスタイルと `transform` を子要素へ継承、`<a href="https://...">` は DrawingML 外部リンク（`a:hlinkClick`）、`href="#slide-N"` はスライド内ジャンプへ変換（§5.6） |
| 基本図形 | `rect`, `circle`, `ellipse` | ネイティブプリセット図形（`rect` / `roundRect` / `ellipse`、回転時は 3 次ベジェ曲線へ厳密変換） |
| 線・パス | `line`, `polygon`, `polyline`, `path` | ネイティブカスタム図形（`a:custGeom`、楕円弧含む） |
| テキスト | `text`, `tspan` | ネイティブテキストボックス（`p:sp txBox="1"` + `p:txBody`、全角/半角幅推定および独立 `tspan x/y` 対応） |
| 画像 | `image` | `ppt/media/` 埋め込み + `<p:pic>`（PNG / JPEG / GIF の data URI または `project_dir` 内のローカルファイル） |
| グラデーション・定義 | `linearGradient`, `radialGradient`, `stop`, `use` | `fill="url(#id)"` を `<a:gradFill>`、`<use href="#id">` を対象要素展開へ変換 |
| Office プリセット図形 | `rect` / `g` に `data-pptx-preset` | 187 種の `<a:prstGeom>`（調整値付き、コネクタは `p:cxnSp`）へ変換（§5.2） |
| 画像の切り抜き | `clipPath` | `<image clip-path>` を図形で切り抜いた画像（`ellipse` / `roundRect` / プリセット / 自由図形のピクチャ）へ変換（§5.3） |
| 影・グロー | `filter` と `feDropShadow` ほか | 図形・画像・テキスト・プリセットの `filter` を `<a:outerShdw>` / `<a:glow>` へ変換（§5.4） |
| パターン塗り | `pattern` | `data-pptx-pattern` のプリセット 54 種を `<a:pattFill>` へ、`data-pptx-text-image-fill` を文字の画像塗りへ変換（§5.5） |
| 線端マーカー | `marker` | `marker-start` / `marker-end` を `<a:headEnd>` / `<a:tailEnd>` へ変換（§5.1） |

## 4. 禁止事項
- 許可リスト外の要素: `foreignObject`, `script`, `style`, §5.4 以外の `fe*`（`feTurbulence` など）, `animate*`, `mask`, `switch`, `iframe` 等。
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

### 5.2 Office プリセット図形（`data-pptx-preset`）
PowerPoint の 187 種のプリセット図形（`ST_ShapeType`）を、調整ハンドル付きの編集可能な図形として出力できます。空の `<rect>` に名前と枠を書きます。

```xml
<rect data-pptx-preset="chevron" x="100" y="100" width="240" height="120"
      fill="#2563EB" data-pptx-adj="adj=40%"/>
```

- `data-pptx-adj` は `ガイド名=値` を `;` 区切りで並べます。値は DrawingML の整数（`50000` = 50%）、`25%`（×1000）、`90deg`（×60000）のいずれかです。図形にないガイド名はエラーです。
- 保存（MCP `upsert_slide` / Web UI）・プレビュー・書き出しの前に、`<g data-pptx-preset="..." data-pptx-frame="x y w h">` と、ECMA の形状定義から計算したプレビュー用 `<path>` 群へ展開します。展開済みの `<g>` は再展開のたびに `data-pptx-*` から子パスを作り直すので、形を変えるときはパスではなく属性を編集してください。PPTX には子パスではなく `<a:prstGeom>` 1 つだけが出力されます。
- 塗り・線・破線・`opacity` などは通常の図形と同じ属性で指定します。`transform` の回転・反転は `<a:xfrm rot / flipH / flipV>` になります。
- `straightConnector1` / `bentConnector2〜5` / `curvedConnector2〜5` はコネクタ（`p:cxnSp`、端点の接続なし）として出力し、`fill="none"` が必須です。`marker-start` / `marker-end`（§5.1）も指定できます。
- 文字は図形の中に入れず、別の `<text>` として重ねてください。
- ppt-master の展開形式（`<g data-pptx-authoring="preset" data-pptx-prst="..." data-pptx-frame="..." data-pptx-av-*>`）もそのまま読み込めます。
- 形状定義は Apache POI 5.4.1 の `presetShapeDefinitions.xml`（Apache License 2.0、`assets/presets/NOTICE.md`）を同梱しています。

### 5.3 画像の切り抜き（`clip-path`）
`clip-path="url(#id)"` は `<image>` の直接属性としてのみ使えます。`<defs>` 内の `<clipPath>` には図形を 1 つだけ入れてください（`<circle>` / `<ellipse>` / `<rect>`（`rx` 可）/ `<path>` / `<polygon>`）。`transform`・`clip-rule`・`fill-rule` は使えません。`clipPathUnits` は `userSpaceOnUse`（既定、画像と同じ座標系）か `objectBoundingBox`（0〜1）です。

```xml
<clipPath id="avatar"><circle cx="230" cy="200" r="120"/></clipPath>
<image href="photo.png" x="80" y="80" width="300" height="240"
       preserveAspectRatio="xMidYMid slice" clip-path="url(#avatar)"/>
```

- 画像は切り抜き形状の外接矩形にトリミング（`a:srcRect`）され、形状はピクチャの図形になります。円・楕円は `ellipse`、縦横の角丸が等しい `rect` は `roundRect`、角丸なしは `rect`、それ以外は自由図形（`a:custGeom`）です。PowerPoint の「図形に合わせてトリミング」と同じ構造なので、後から図形を差し替えられます。
- プリセット図形でも切り抜けます: `<clipPath id="hex" data-pptx-preset="hexagon" data-pptx-frame="x y w h" data-pptx-adj="..."/>`（§5.2）。プレビュー用の `<path>` は保存時に自動で入ります。
- 切り抜き形状が画像からはみ出す場合は、画像の範囲で切った自由図形になります。画像と重ならない切り抜きはエラーです。

### 5.4 影とグロー（`filter`）
`filter="url(#id)"` は直接属性として、図形（`rect` / `circle` / `ellipse` / `line` / `polyline` / `polygon` / `path`）、`<image>`、`<text>`、プリセット図形（§5.2）に付けられます。切り抜いた画像（§5.3）は `clip-path` と同じ要素には付けず、その画像だけを入れた `<g filter>` に付けてください。1 つの `<filter>` が 1 つの効果になります。

```xml
<filter id="card"><feDropShadow dx="0" dy="8" stdDeviation="10" flood-color="#0F172A" flood-opacity="0.35"/></filter>
<filter id="glow"><feGaussianBlur in="SourceAlpha" stdDeviation="10" result="b"/>
  <feFlood flood-color="#38BDF8" flood-opacity="0.9"/><feComposite operator="in" in2="b"/>
  <feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge></filter>
```

- ずらし量（`dx` / `dy`）があれば外側の影 `a:outerShdw`（`blurRad` = `stdDeviation`×2、`dist` = ずらし量、`dir` = 向き）、なければ光彩 `a:glow`（`rad` = `stdDeviation`）です。
- 使える要素は `feDropShadow`、`feGaussianBlur`、`feOffset`、`feFlood`、`feComposite`、`feMerge`、`feMergeNode`、`feComponentTransfer`、`feFuncA`（`type="linear"` の `slope` のみ）です。ぼかしは 1 つだけにしてください。色と不透明度は `flood-color` / `flood-opacity`（と `slope`）から取ります。
- 見た目は近似です。PowerPoint の影はぼかしの付き方が SVG と少し異なります。テキストの影は文字ごとの効果（`a:rPr` の `a:effectLst`）として出力します。

### 5.5 テキスト装飾・パターン塗り・グラデーション
| SVG | DrawingML |
|---|---|
| `letter-spacing`（px、`pt`、`em` も可） | `a:rPr@spc` |
| `<tspan baseline-shift="super|sub">` | `a:rPr@baseline`（+30% / -25%） |
| `text-decoration="underline"` / `"line-through"`（両方も可） | `u="sng"` / `strike="sngStrike"` |
| テキストの `stroke` | 文字の輪郭 `a:ln`（`fill="none"` なら輪郭だけの文字） |
| テキストの `fill="url(#グラデーション)"` | 文字のグラデーション塗り |
| `xml:space="preserve"` | 連続する空白をそのまま残します。既定では改行・タブを空白にし、連続した空白を 1 つにまとめ、行頭と行末の空白を除きます |
| 行頭の `•` `·` `●` `▪` `■` `◆` `◇` `◦` `‣` + 空白 | 段落の箇条書き `a:buChar`（記号の色は先頭の文字色） |
| `radialGradient` の `fx` / `fy` | 焦点位置 `a:fillToRect` |
| `stroke="url(#グラデーション)"` | 線のグラデーション（破線などの指定は保たれます） |

**パターン塗り**: `<pattern data-pptx-pattern="プリセット名">` は DrawingML のプリセット模様（`pct5`〜`pct90`、`horz`、`vert`、`ltUpDiag`、`wdUpDiag`、`dkDnDiag`、`dashHorz`、`cross`、`diagCross`、`smCheck`、`lgGrid`、`dotGrid`、`smConfetti`、`horzBrick`、`weave`、`plaid`、`sphere`、`zigZag`、`wave`、`trellis` など全 54 種）になります。タイルの中身はプレビュー専用です。前景色と背景色は `data-pptx-fg` / `data-pptx-bg`、指定がなければ最初の `<rect>` の塗りを背景、その他の最初の線または塗りを前景とします。名前のない `<pattern>`、未知のプリセット名、`patternTransform` はエラーです。

**文字の画像塗り**: `<pattern data-pptx-text-image-fill="stretch|tile">` の中に `<image>` を 1 つ置き、`<text fill="url(#id)">` で参照すると、文字を画像で塗れます（`a:blipFill`）。

### 5.6 数式とリンク
**数式（ブロック）**: `<g data-pptx-replace-with="formula" data-x data-y data-width data-height>` に `<metadata type="application/json">{"latex": "…", "font_size": 40, "color": "#173B57", "align": "left|center|right"}</metadata>` と、見た目用の通常の SVG（テキストや線）を入れます。PowerPoint 2010 以降では編集できる数式（Office Math）になり、ほかのアプリでは SVG のプレビューが表示されます。

**数式（文中）**: `<text>` の中の `<tspan data-pptx-inline-formula="\frac{a}{b}">a/b</tspan>`。子要素と `x` / `y` / `dx` / `dy` を持たない `<tspan>` に限ります。

**使える LaTeX**: `\frac` `\dfrac` `\binom` `\sqrt[n]{}`、上付き・下付き、`\sum` `\prod` `\int` などの大型演算子、`\lim` `\sin` `\log` などの関数と `\operatorname`、`\left…\middle…\right`、`\hat` `\bar` `\vec` などのアクセント、`\overline` `\underline`、`\text` `\mathrm` `\mathbf` `\mathbb` `\mathcal`、ギリシャ文字と主な記号、`\,` `\quad` などの空白、`matrix` / `pmatrix` / `bmatrix` / `Bmatrix` / `vmatrix` / `Vmatrix`、`cases`、`aligned`。外側の `$…$` などは外れます。未知のコマンド、`%` コメント、トップレベルの `\\` はエラーです。メタデータの JSON では `\` を `\\`、`&` を `&amp;` と書きます。

**リンク**: `<a href="https://…">` で囲んだ図形はクリックでリンク先を開きます。`<text>` の中の `<a href="…"><tspan>…</tspan></a>` は、その文字だけのリンクになります。`href="#slide-N"`（1 始まり）はデッキ内の N 枚目へのジャンプです。`#slide-N` 以外の `#…` はエラー、デッキの枚数を超える N は出力時のエラーです。
