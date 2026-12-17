---
title: スキル文書を 1 フォルダで管理し、MCP とプラグインで丸ごと配信する
status: accepted
related:
  - https://github.com/hirakawaxxx/rust-pptx/pull/90
  - https://github.com/hirakawaxxx/rust-pptx/pull/93
  - ../research/2026-12-17-ppt-master-skill-comparison.md
---

# スキル文書を 1 フォルダで管理し、MCP とプラグインで丸ごと配信する

## 背景

- デッキ作成ガイド（`rust-pptx-deck` スキル）は約 18KB。ppt-master の原本は references 約 684KB と workflows 約 288KB あり、ナレッジの大半が入っていない（[比較レポート](../research/2026-12-17-ppt-master-skill-comparison.md)）。
- ガイドは `include_str!` で 1 本ずつ埋め込み、`get_deck_guide` のトピックもコードに手書きしていた。ファイルを足すたびにコード変更が要る。
- SKILL.md の本文をそのまま MCP の `instructions` にしていたため、Claude Code の 4,096 字の切り詰めに合わせて SKILL.md を 3,600 字以内に抑えるしかなかった。
- MCP では SKILL.md だけがリソースとして列挙され、ほかのファイルはクライアントから見つけにくかった。

## 決めたこと

1. `assets/skills/rust-pptx-deck/` を唯一の原本にする。`build.rs` がフォルダ内の全ファイル（階層・拡張子を問わない UTF-8 テキスト）を自動で埋め込む。
2. 同じ中身を 4 経路で配る。`get_deck_guide`（`overview`・`index`・短い名前・相対パス）、`skill://rust-pptx-deck/<path>` リソース（全ファイルを列挙）、MCP Skills 拡張（`skills/list` / `skills/get`）、Claude Code プラグイン（`.claude-plugin/marketplace.json`。スキルフォルダを読み込み、`rust-pptx stdio` を起動）。
3. MCP の `instructions` を `assets/mcp/instructions.md` に分ける。中身は必ず守るルールと「まず `get_deck_guide(topic: "overview")` を読む」だけ。3,600 字の上限はこのファイルにだけかける。
4. ppt-master からの取り込みは `assets/skills/UPSTREAM.md` で管理する。固定したコミット（`d82568f`）と、ファイルごとの状態（ported / adapted / excluded と理由）を表にする。出典の記録はこの表だけにする（各ファイルへのヘッダーは要らない）。MIT の表記はスキル内の `NOTICE.md` に置く。
5. `cargo test` で、全ファイルが SKILL.md から辿れること、リンク切れがないこと、ppt-master のスクリプト名が残っていないこと、UPSTREAM.md の ported / adapted 行が実在するファイルを指すことを確かめる。

## 検討した他の案

- **`include_dir` クレートで埋め込む**：依存が増える割に、`build.rs` 数十行と変わらない。
- **SKILL.md を instructions に入れたまま要約を工夫する**：スキルを伸ばすたびに字数と戦うことになり、根本の解決にならない。
- **プラグイン用にスキルフォルダを複製する**：原本が 2 つになる。marketplace の `source: "./"` と `skills` パス指定で、複製なしに同じフォルダを読める。

## 影響

- `get_deck_guide` の `topic` は enum から文字列になる。従来の 10 トピック名はそのまま使える。
- `assets/prompts/`・`assets/docs/svg-contract.md`・`assets/templates/` はスキルフォルダに移る。
- プラグインは `rust-pptx` バイナリが `PATH` にある前提。

## 未決事項

- Skills 拡張に対応したクライアントとプラグインの両方を入れた場合、同じスキルが 2 回見える。実害が出たら、どちらかを既定で無効にする。
