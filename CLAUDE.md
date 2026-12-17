# CLAUDE.md

- 設計ドキュメントと調査レポートは `devdocs/` に、[devdocs/README.md](devdocs/README.md) の書き方で置く。`docs/` は GitHub Pages 専用。
- このリポジトリは公開。第三者の画像・資料、社外秘、個人情報はコミットしない。
- 検証：`cargo fmt --check` / `cargo clippy --all-targets --locked -- -D warnings` / `cargo test --locked`
