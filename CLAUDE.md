# CLAUDE.md

## ドキュメントの置き場

- 設計ドキュメントと調査レポートは [`devdocs/`](devdocs/README.md) に書く。決まり（ファイル名、front matter、status、索引への追記）は `devdocs/README.md` に従い、`devdocs/templates/` のひな形から始める。
- `docs/` は GitHub Pages のサイト専用。Markdown の文書を置かない。
- エージェント向けのデッキ作成ガイド（スキル）は `assets/skills/rust-pptx-deck/` に置く。管理の決まりは `assets/skills/README.md`。
- このリポジトリは公開。第三者の画像・資料、社外秘、個人情報はコミットしない。

## 検証

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```
