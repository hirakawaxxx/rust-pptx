# 既存 PPTX ラウンドトリップ

既存の PowerPoint テンプレートや資料のマスター・テーマ・他スライドを保持したままスライドを追加したい場合は、`export_pptx` に `base_pptx_path` を指定する（CLI では `rust-pptx build --base template.pptx --replace 2=slide2.svg -i append.svg -o out.pptx` で差し替え・追加が可能）。
