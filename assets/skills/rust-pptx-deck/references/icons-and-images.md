# 内蔵ベクターアイコン（36 種）と画像クロップ

- アイコンを手描きせず `<use href="#icon-shield" x="80" y="120" width="32" height="32" stroke="#18181B" stroke-width="2"/>` で参照可能（`arrow-right`, `trending-up`, `check-circle`, `shield`, `target`, `users`, `bar-chart`, `database`, `cpu`, `cloud`, `zap`, `clock`, `sparkles` 等 36 種を内蔵）。
- `<image>` に `preserveAspectRatio="xMidYMid slice"` を指定すると、比率の異なる写真も歪まずに `<a:srcRect>` で自動クロップされる。
