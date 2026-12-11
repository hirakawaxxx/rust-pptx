# Anti-Slop 警告の直し方

`upsert_slide` の `validation_warnings` は **原則ゼロ** にする。警告ごとの直し方は次の通り。

## 視覚

- `card_overload`：角丸や同サイズのカードを乱発しない。余白と細い罫線で区切る。
- `flat_hierarchy`：主役のフォントを本文の 1.6 倍以上にする（警告文に目標サイズが出る）。
- `text_wall`：文字を削り、詳細は `speaker_notes` へ逃がす。
- `color_noise`：90% を無彩色にし、アクセントは 1〜2 色に絞る。
- `emoji_clutter`：絵文字の代わりに内蔵アイコン `<use href="#icon-..."/>` を使う（`get_deck_guide(topic: "icons-and-images")`）。

## 言語（`yomiyasu` スライド原則）

- `ai_copy_fragment`：「速い。軽い。安い。」「〇〇は、△△。」のような標語・コピー調をやめ、事実を書く。
- `ai_buzzword`：`シームレス`・`シナジー`・`圧倒的`・`解像度`・`腹落ち`・`本質的`・`〜を実現することができます` などの空疎な語を、平易な事実表現に置き換える。
- `slide_pause_comma`：一目で読む見出しから、間を作るだけの読点「、」を外す。

短い体言止めや、ラベルと値の項目は自然なスライド表現として維持する。

## タイポグラフィ

- `generic_font_only`：`sans-serif` 単体に任せない。見出しと本文は `Hiragino Sans, Noto Sans JP, sans-serif`、KPI の数字やラベルは `Helvetica Neue, JetBrains Mono` などで意図的に使い分ける。

## 修正例

| 修正前 | 修正後 |
|---|---|
| 比較項目を同じ角丸カードで囲む | 項目の位置を揃え、行の間を余白か薄い罫線で区切る |
| 「新しい手順では、申請が1画面で完結」 | 「新しい手順では申請が1画面で完結」 |
| 見出し・本文・KPI をすべて同じ書体とサイズにする | 見出しと本文のサイズに差をつけ、KPI の数字に欧文書体を指定する |
