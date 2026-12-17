# 図解（フロー・マトリクス・構造図などのポンチ絵）

文字で関係を説明するより、図で見せたほうが早く伝わる場面がある。図はすべて `rect` / `circle` / `line` / `path` / `polygon` / `text` で描き、PowerPoint で動かせる図形として出力される。

## いつ図にするか

本文が次の形になったら、箇条書きをやめて図にする。

| 本文の形 | 図の型 |
|---|---|
| 「A → B → C」の手順・段階・時系列 | フロー（横並びの箱＋矢印） |
| 「A が B を生み、B が A を強める」の循環 | サイクル（円周上のノード＋弧の矢印） |
| 2 つの軸で対象を位置づける | 2x2 マトリクス（軸の十字＋象限ラベル） |
| 全体と部分、組織、原因の分解 | ツリー（親の箱＋かぎ線＋子の箱） |
| 共通部分と固有部分 | ベン図（半透明の円 2〜3 個） |
| 現状と打ち手、課題と解決 | ビフォー／アフター（左右の対比＋太い矢印） |
| 関係者・お金・情報の流れ | 関係図（主体の箱＋ラベル付き矢印） |

- 10〜15 枚のデッキなら、図解ページを **2 枚以上** 入れる。グラフや表とは別に数える。
- レベル 3 のページを作るたびに「この箇条書きは図にできないか」を一度考える。
- 図のページの `page_rhythm` は 2〜3 が基本。図に注釈や数値を足して説明するなら 4。

## 描き方の共通ルール

- 色はアクセント 1 色＋グレー階調。強調したいノードか矢印 1 か所だけをアクセントにする（`color_noise` を避ける）。
- ノード内の文字は 1 行 12 字程度まで。2 行目は `<tspan x="..." dy="1.3em">` で改行する。
- 矢印は `<line>` か `<path>`（`M`/`L`/`H`/`V`/`C` の開いた線）＋小さな三角形 `<polygon>`。線の端は箱の辺から 24px 以内に置く。
- 箱どうしを線や矢印でつなぐと、その箱は「図のノード」として `card_overload` の数に入らない。どこにもつながらない同サイズの箱が並ぶと、これまで通りカードとして数える。
- 2x2 マトリクスなど、矢印でつながない図は `<g data-diagram="matrix">` で囲み、軸の `<line>` を中に描く。線を 1 本も含まない `data-diagram` グループは除外されない。
- 図の主張は見出しに書く（例：「受注までの 4 段階のうち、見積もり回答で 4 割が離脱」）。図の中で一番伝えたい箇所をアクセント色にする。

## 型ごとの骨組み

### フロー

```svg
<rect x="80" y="300" width="220" height="120" rx="4" fill="#F3F4F6" stroke="#9CA3AF"/>
<text x="190" y="368" font-size="20" text-anchor="middle">問い合わせ</text>
<line x1="300" y1="360" x2="372" y2="360" stroke="#6B7280" stroke-width="2"/>
<polygon points="372,352 386,360 372,368" fill="#6B7280"/>
<rect x="390" y="300" width="220" height="120" rx="4" fill="#FFFFFF" stroke="#D9480F" stroke-width="2"/>
<!-- 以降同様。強調する段階だけアクセント色 -->
```

### サイクル

```svg
<circle cx="640" cy="200" r="70" fill="#F3F4F6" stroke="#9CA3AF"/>
<circle cx="820" cy="460" r="70" fill="#F3F4F6" stroke="#9CA3AF"/>
<circle cx="460" cy="460" r="70" fill="#F3F4F6" stroke="#9CA3AF"/>
<path d="M705 230 A230 230 0 0 1 820 385" fill="none" stroke="#6B7280" stroke-width="2"/>
<!-- 弧の終点に三角形の矢じりを置く。残り 2 本も同様 -->
```

### 2x2 マトリクス

```svg
<g data-diagram="matrix">
  <line x1="640" y1="160" x2="640" y2="620" stroke="#9CA3AF"/>
  <line x1="260" y1="390" x2="1020" y2="390" stroke="#9CA3AF"/>
  <text x="1020" y="420" font-size="14" text-anchor="end">市場の伸び →</text>
  <text x="660" y="180" font-size="14">↑ 自社の強み</text>
  <rect x="660" y="170" width="340" height="200" fill="#FFF4E6"/>
  <text x="830" y="280" font-size="20" text-anchor="middle">注力領域</text>
</g>
```

### ツリー

```svg
<rect x="540" y="160" width="200" height="80" fill="#FFFFFF" stroke="#D9480F" stroke-width="2"/>
<polyline points="640,240 640,280 320,280 320,320" fill="none" stroke="#6B7280"/>
<polyline points="640,240 640,280 960,280 960,320" fill="none" stroke="#6B7280"/>
<rect x="220" y="320" width="200" height="80" fill="#F3F4F6" stroke="#9CA3AF"/>
<rect x="860" y="320" width="200" height="80" fill="#F3F4F6" stroke="#9CA3AF"/>
```

### ベン図

```svg
<circle cx="560" cy="380" r="180" fill="#D9480F" fill-opacity="0.12" stroke="#D9480F"/>
<circle cx="720" cy="380" r="180" fill="#6B7280" fill-opacity="0.12" stroke="#6B7280"/>
<text x="640" y="388" font-size="18" text-anchor="middle">共通の顧客層</text>
```

## よくある失敗

- 箱を並べただけで矢印がない（関係が読めず、カードの羅列に戻る）。
- ノードごとに色を変える（色の意味が伝わらず `color_noise` になる）。
- 図の横に同じ内容の箇条書きを残す。説明は注釈 1〜2 行と `speaker_notes` に寄せる。
