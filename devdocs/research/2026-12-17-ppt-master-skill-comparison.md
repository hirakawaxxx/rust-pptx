---
title: ppt-master 原本スキルと rust-pptx 同梱ガイドの比較
kind: research
status: final
date: 2026-12-17
related:
  - 2026-12-17-slideland-diagram-study.md
---

# ppt-master 原本スキルと rust-pptx 同梱ガイドの比較

2026-12-17、`hugohe3/ppt-master` の `d82568f`（同日の最新）を読み取りのみで確認した。

## 分量

| | ppt-master `skills/ppt-master/` | rust-pptx 同梱 |
|---|---|---|
| SKILL.md | 9.6KB（入口とルーティングだけ） | 4.7KB（instructions の 3,600 字制限に合わせている） |
| references/ | 約 684KB（`.md` 50 本以上） | 約 5KB（6 本） |
| workflows/ | 約 288KB | なし |
| テンプレート | グラフ 36 種（matrix_2x2・sankey・gantt・funnel など）、表、レイアウト 8 系統、スタイル 14 種、アイコン 12,027 個 | 内蔵レイアウト 11 種 |
| 合計 | `.md` 231 本、フォルダ全体 80MB（Python スクリプト・アイコン込み） | 約 18KB |

## 図解が出ない理由に直結する違い

1. **関係から形を決める文法が抜けている。** ppt-master では、Strategist が各ページの `Relationships` を `order` / `link` / `parent` / `membership` / `contrast` / `overlap` の 6 つで書く。それを受けて Executor が `executor-structure.md` と `topology-assembly.md` で図の形（spine → nodes → connectors → labels → garnish の順）を組む。rust-pptx にはこの仕組みがない。
2. **カードの判定が全ページに広がっている。** ppt-master の `visual-review.md` で「3 枚以上の角丸カード」が問題になるのは、`breathing`（余白を楽しむ一息のページ）だけ（S10）。Soft ルール全体も「迷ったら触らない」方針になっている。rust-pptx の `card_overload` は全ページに効き、さらに SKILL.md で「警告は原則ゼロ」としている。
3. **色の判定の考え方が違う。** ppt-master の S7 で問題にするのは、「意味を持たない装飾色どうしが競合しているとき」だけ。ブランド色・データ系列・ステータスなど意味のある色は対象外。rust-pptx の `color_noise` は RGB の種類の数で判定している。
4. **ページリズムと読み方のモード。** ppt-master にはすでに `page_rhythm`（anchor / dense / breathing）がある。加えて `consumption_mode`（text：配布して読む / balanced / presentation：投影）を決め、同じ原稿でもページ数・密度・文の書き方を変える。指定がないページは `dense` として扱う。PR 89 はこの一部を作り直した形になっている。
5. 注意点：ppt-master にも「機構図（目に見えない仕組みの図解）はデッキあたり 0〜2 枚」という制限はある。ただしこれはイラスト的な機構図の話で、関係を表す図解は `Relationships` があれば描く前提になっている。

## そのまま移植できない理由

- 原本は Python スクリプト群（`attribution_guard.py`, `visualization_recall.py`, `icon_sync.py` など）とファイルの工程（`design_spec.md`, `spec_lock.md`）を前提にしている。rust-pptx の MCP ツール体系に合わせて書き直す必要がある。
- ライセンスは MIT。出典を明記すれば翻案してよい。

## 移植の優先度（案）

1. `executor-structure.md` と `topology-assembly.md`：rust-pptx の `diagrams` ガイドの骨格にする。slideland の型と寸法レシピは、ここに肉付けする。
2. `plan-core.md` §4（Roster and Rhythm）と、`consumption_mode` の表：`strategist` と `page-rhythm` に入れる。
3. `visual-review.md` §2（Soft ルール S1〜S10）：Anti-Slop の判定条件を見直すときの手本にする。
4. `templates/charts/chart-vocabulary.md`：関係からグラフを選ぶ表として使う。
