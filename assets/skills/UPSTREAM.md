# Upstream ledger: ppt-master → rust-pptx-deck skill

This file tracks which parts of the ppt-master skill were taken into
`assets/skills/rust-pptx-deck/`, and why the rest was left out. It lives outside the
skill folder on purpose: it is a maintenance record, not something agents read, so it
may name upstream scripts that the skill itself must not mention.

- Upstream: <https://github.com/hugohe3/ppt-master>, folder `skills/ppt-master/`
- Pinned commit: `d82568fa82e669350e27e44cbc08c145e1c7751b` (`d82568f`, 2026-12-17)
- License: MIT, Copyright (c) 2025-2026 Hugo He. The notice ships with the skill in
  [`rust-pptx-deck/NOTICE.md`](rust-pptx-deck/NOTICE.md).

## Rules

1. A ported file keeps its upstream relative path inside the skill folder. Status is
   `ported` (translated or lightly edited) or `adapted` (rewritten for rust-pptx: MCP tools
   instead of scripts, SVG contract limits, and so on).
2. Every upstream file gets one row below; this table is the only record of provenance.
   `excluded` rows need a reason, and only they may name a folder (path ending in `/`).
3. To sync with a newer upstream commit: diff upstream between the pinned commit and the new
   one, update the affected files and rows, then bump the pinned commit above.

## Files

| upstream path | status | local path | note |
|---|---|---|---|
| `scripts/` | excluded | | Upstream tooling, except the two grammar docs listed separately (SVG finalize, export, image and icon helpers). rust-pptx replaces it with its own binary and MCP tools. |
| `scripts/docs/svg-contract.md` | ported | `references/svg-contract-full.md` | Full upstream SVG grammar, kept as the target contract; rust-pptx's binding contract is references/svg-contract.md. |
| `scripts/docs/native-data.md` | ported | `references/native-data.md` | Full upstream native chart/table payload grammar; rust-pptx supports the subset in references/native-charts.md and native-tables.md. |
| `.env.example` | excluded | | Image-backend credentials for upstream scripts; rust-pptx does not generate images. |
| `LICENSE` | excluded | | Carried as rust-pptx-deck/NOTICE.md. |
| `SKILL.md` | excluded | | Replaced by rust-pptx's own entry point (rust-pptx-deck/SKILL.md), which routes into the ported files. |
| `SPONSORS.md` | excluded | | Upstream sponsor list; not deck-authoring knowledge. |
| `SPONSORS_CN.md` | excluded | | Upstream sponsor list (Chinese); not deck-authoring knowledge. |
| `references/animations.md` | excluded | | Animations and transitions are out of scope for rust-pptx. |
| `references/artifact-ownership.md` | excluded | | Ownership of upstream project-folder files; rust-pptx stores projects in its database (see references/rust-pptx-mapping.md). |
| `references/canvas-formats.md` | ported | `references/canvas-formats.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/confirm-surface.md` | excluded | | Upstream confirmation web UI and its payloads; rust-pptx confirms in the conversation. |
| `references/executor-base.md` | ported | `references/executor-base.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/executor-chart.md` | ported | `references/executor-chart.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/executor-image.md` | ported | `references/executor-image.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/executor-notes.md` | ported | `references/executor-notes.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/executor-structure.md` | ported | `references/executor-structure.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/executor-structured.md` | ported | `references/executor-structured.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `references/executor-table.md` | ported | `references/executor-table.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/executor-visualization.md` | ported | `references/executor-visualization.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/executor-web-image.md` | ported | `references/executor-web-image.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-base.md` | ported | `references/image-base.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-generator.md` | ported | `references/image-generator.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `references/image-layout-patterns.md` | ported | `references/image-layout-patterns.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-layout-spec.md` | ported | `references/image-layout-spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/_index.md` | ported | `references/image-palettes/_index.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/cool-corporate.md` | ported | `references/image-palettes/cool-corporate.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/dark-cinematic.md` | ported | `references/image-palettes/dark-cinematic.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/duotone.md` | ported | `references/image-palettes/duotone.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/earthy-dusty.md` | ported | `references/image-palettes/earthy-dusty.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/editorial-classic.md` | ported | `references/image-palettes/editorial-classic.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/frost-ice.md` | ported | `references/image-palettes/frost-ice.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/jewel-tone.md` | ported | `references/image-palettes/jewel-tone.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/macaron.md` | ported | `references/image-palettes/macaron.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/mono-ink.md` | ported | `references/image-palettes/mono-ink.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/nature-organic.md` | ported | `references/image-palettes/nature-organic.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/sunset-gradient.md` | ported | `references/image-palettes/sunset-gradient.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/tech-neon.md` | ported | `references/image-palettes/tech-neon.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/vivid-launch.md` | ported | `references/image-palettes/vivid-launch.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-palettes/warm-earth.md` | ported | `references/image-palettes/warm-earth.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/3d-isometric.md` | ported | `references/image-renderings/3d-isometric.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/_index.md` | ported | `references/image-renderings/_index.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/blueprint.md` | ported | `references/image-renderings/blueprint.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/chalkboard.md` | ported | `references/image-renderings/chalkboard.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/corporate-photo.md` | ported | `references/image-renderings/corporate-photo.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/digital-dashboard.md` | ported | `references/image-renderings/digital-dashboard.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/editorial.md` | ported | `references/image-renderings/editorial.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/fantasy-animation.md` | ported | `references/image-renderings/fantasy-animation.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/flat.md` | ported | `references/image-renderings/flat.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/glassmorphism.md` | ported | `references/image-renderings/glassmorphism.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/ink-notes.md` | ported | `references/image-renderings/ink-notes.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/minimalist-swiss.md` | ported | `references/image-renderings/minimalist-swiss.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/nature.md` | ported | `references/image-renderings/nature.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/paper-cut.md` | ported | `references/image-renderings/paper-cut.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/pixel-art.md` | ported | `references/image-renderings/pixel-art.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/screen-print.md` | ported | `references/image-renderings/screen-print.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/sketch-notes.md` | ported | `references/image-renderings/sketch-notes.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/vector-illustration.md` | ported | `references/image-renderings/vector-illustration.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/vintage-poster.md` | ported | `references/image-renderings/vintage-poster.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/warm-scene.md` | ported | `references/image-renderings/warm-scene.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-renderings/watercolor.md` | ported | `references/image-renderings/watercolor.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-searcher.md` | ported | `references/image-searcher.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `references/image-type-templates/_index.md` | ported | `references/image-type-templates/_index.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-type-templates/comparison.md` | ported | `references/image-type-templates/comparison.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-type-templates/cycle.md` | ported | `references/image-type-templates/cycle.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-type-templates/flowchart.md` | ported | `references/image-type-templates/flowchart.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-type-templates/framework.md` | ported | `references/image-type-templates/framework.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-type-templates/funnel.md` | ported | `references/image-type-templates/funnel.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-type-templates/infographic.md` | ported | `references/image-type-templates/infographic.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-type-templates/map.md` | ported | `references/image-type-templates/map.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-type-templates/matrix.md` | ported | `references/image-type-templates/matrix.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-type-templates/pyramid.md` | ported | `references/image-type-templates/pyramid.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-type-templates/scene.md` | ported | `references/image-type-templates/scene.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/image-type-templates/timeline.md` | ported | `references/image-type-templates/timeline.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/modes/_index.md` | ported | `references/modes/_index.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/modes/briefing.md` | ported | `references/modes/briefing.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/modes/instructional.md` | ported | `references/modes/instructional.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/modes/narrative.md` | ported | `references/modes/narrative.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/modes/pyramid.md` | ported | `references/modes/pyramid.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/modes/showcase.md` | ported | `references/modes/showcase.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/native-data-interface.md` | ported | `references/native-data-interface.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/native-formula.md` | ported | `references/native-formula.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/native-hyperlinks.md` | ported | `references/native-hyperlinks.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/native-shape-authoring.md` | ported | `references/native-shape-authoring.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/plan-core.md` | ported | `references/plan-core.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/pptx-structure-interface.md` | ported | `references/pptx-structure-interface.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `references/preset-shape-vocabulary.md` | ported | `references/preset-shape-vocabulary.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/semantic-svg.md` | ported | `references/semantic-svg.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/shared-standards-core.md` | ported | `references/shared-standards-core.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/shared-standards.md` | ported | `references/shared-standards.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/strategist-image.md` | ported | `references/strategist-image.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/strategist-template.md` | ported | `references/strategist-template.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/strategist.md` | adapted | `references/strategist.md` | Upstream role text plus a rust-pptx section (artifacts, canvas, native-chart limits, Japanese copy). Replaces the earlier short rust-pptx strategist prompt. |
| `references/svg-effects.md` | ported | `references/svg-effects.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/svg-image-embedding.md` | ported | `references/svg-image-embedding.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/template-designer.md` | ported | `references/template-designer.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/topology-assembly.md` | ported | `references/topology-assembly.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/video-design.md` | excluded | | Narrated and video delivery are out of scope for rust-pptx. |
| `references/visual-review.md` | ported | `references/visual-review.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/_index.md` | ported | `references/visual-styles/_index.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/blueprint.md` | ported | `references/visual-styles/blueprint.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/brutalist.md` | ported | `references/visual-styles/brutalist.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/chalkboard.md` | ported | `references/visual-styles/chalkboard.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/dark-tech.md` | ported | `references/visual-styles/dark-tech.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/data-journalism.md` | ported | `references/visual-styles/data-journalism.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/editorial.md` | ported | `references/visual-styles/editorial.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/glassmorphism.md` | ported | `references/visual-styles/glassmorphism.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/ink-notes.md` | ported | `references/visual-styles/ink-notes.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/ink-wash.md` | ported | `references/visual-styles/ink-wash.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/memphis.md` | ported | `references/visual-styles/memphis.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/paper-cut.md` | ported | `references/visual-styles/paper-cut.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/photo-editorial.md` | ported | `references/visual-styles/photo-editorial.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/pixel-art.md` | ported | `references/visual-styles/pixel-art.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/sketch-notes.md` | ported | `references/visual-styles/sketch-notes.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/soft-rounded.md` | ported | `references/visual-styles/soft-rounded.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/swiss-minimal.md` | ported | `references/visual-styles/swiss-minimal.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/vintage-poster.md` | ported | `references/visual-styles/vintage-poster.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `references/visual-styles/zine.md` | ported | `references/visual-styles/zine.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `requirements.txt` | excluded | | Upstream script dependencies. |
| `templates/README.md` | ported | `templates/README.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/VISUALIZATION_TEMPLATE_AUTHORING.md` | excluded | | Maintainer guide (Chinese) for authoring upstream catalog templates. |
| `templates/charts/README.md` | ported | `templates/charts/README.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/charts/area_chart.svg` | ported | `templates/charts/area_chart.svg` |  |
| `templates/charts/bar_of_pie_chart.svg` | ported | `templates/charts/bar_of_pie_chart.svg` |  |
| `templates/charts/box_plot_chart.svg` | ported | `templates/charts/box_plot_chart.svg` |  |
| `templates/charts/bubble_chart.svg` | ported | `templates/charts/bubble_chart.svg` |  |
| `templates/charts/bullet_chart.svg` | ported | `templates/charts/bullet_chart.svg` |  |
| `templates/charts/butterfly_chart.svg` | ported | `templates/charts/butterfly_chart.svg` |  |
| `templates/charts/chart-vocabulary.md` | ported | `templates/charts/chart-vocabulary.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/charts/charts_index.json` | ported | `templates/charts/charts_index.json` |  |
| `templates/charts/column_chart.svg` | ported | `templates/charts/column_chart.svg` |  |
| `templates/charts/donut_chart.svg` | ported | `templates/charts/donut_chart.svg` |  |
| `templates/charts/dual_axis_line_chart.svg` | ported | `templates/charts/dual_axis_line_chart.svg` |  |
| `templates/charts/dumbbell_chart.svg` | ported | `templates/charts/dumbbell_chart.svg` |  |
| `templates/charts/funnel_chart.svg` | ported | `templates/charts/funnel_chart.svg` |  |
| `templates/charts/gantt_chart.svg` | ported | `templates/charts/gantt_chart.svg` |  |
| `templates/charts/gauge_chart.svg` | ported | `templates/charts/gauge_chart.svg` |  |
| `templates/charts/grouped_bar_chart.svg` | ported | `templates/charts/grouped_bar_chart.svg` |  |
| `templates/charts/heatmap_chart.svg` | ported | `templates/charts/heatmap_chart.svg` |  |
| `templates/charts/histogram_chart.svg` | ported | `templates/charts/histogram_chart.svg` |  |
| `templates/charts/horizontal_bar_chart.svg` | ported | `templates/charts/horizontal_bar_chart.svg` |  |
| `templates/charts/line_chart.svg` | ported | `templates/charts/line_chart.svg` |  |
| `templates/charts/matrix_2x2.svg` | ported | `templates/charts/matrix_2x2.svg` |  |
| `templates/charts/pareto_chart.svg` | ported | `templates/charts/pareto_chart.svg` |  |
| `templates/charts/pie_chart.svg` | ported | `templates/charts/pie_chart.svg` |  |
| `templates/charts/pie_of_pie_chart.svg` | ported | `templates/charts/pie_of_pie_chart.svg` |  |
| `templates/charts/progress_bar_chart.svg` | ported | `templates/charts/progress_bar_chart.svg` |  |
| `templates/charts/radar_chart.svg` | ported | `templates/charts/radar_chart.svg` |  |
| `templates/charts/sankey_chart.svg` | ported | `templates/charts/sankey_chart.svg` |  |
| `templates/charts/scatter_chart.svg` | ported | `templates/charts/scatter_chart.svg` |  |
| `templates/charts/stacked_area_chart.svg` | ported | `templates/charts/stacked_area_chart.svg` |  |
| `templates/charts/stacked_bar_chart.svg` | ported | `templates/charts/stacked_bar_chart.svg` |  |
| `templates/charts/stock_chart.svg` | ported | `templates/charts/stock_chart.svg` |  |
| `templates/charts/sunburst_chart.svg` | ported | `templates/charts/sunburst_chart.svg` |  |
| `templates/charts/treemap_chart.svg` | ported | `templates/charts/treemap_chart.svg` |  |
| `templates/charts/waterfall_chart.svg` | ported | `templates/charts/waterfall_chart.svg` |  |
| `templates/charts/word_cloud.svg` | ported | `templates/charts/word_cloud.svg` |  |
| `templates/design_spec_reference.md` | ported | `templates/design_spec_reference.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/layouts/README.md` | ported | `templates/layouts/README.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/layouts/editorial_bleed/templates/01_hero_full.svg` | ported | `templates/layouts/editorial_bleed/templates/01_hero_full.svg` |  |
| `templates/layouts/editorial_bleed/templates/02_hero_side_scrim.svg` | ported | `templates/layouts/editorial_bleed/templates/02_hero_side_scrim.svg` |  |
| `templates/layouts/editorial_bleed/templates/03_split_bleed.svg` | ported | `templates/layouts/editorial_bleed/templates/03_split_bleed.svg` |  |
| `templates/layouts/editorial_bleed/templates/04_split_bleed_reverse.svg` | ported | `templates/layouts/editorial_bleed/templates/04_split_bleed_reverse.svg` |  |
| `templates/layouts/editorial_bleed/templates/05_chapter_full.svg` | ported | `templates/layouts/editorial_bleed/templates/05_chapter_full.svg` |  |
| `templates/layouts/editorial_bleed/templates/06_quote_over_image.svg` | ported | `templates/layouts/editorial_bleed/templates/06_quote_over_image.svg` |  |
| `templates/layouts/editorial_bleed/templates/07_triptych.svg` | ported | `templates/layouts/editorial_bleed/templates/07_triptych.svg` |  |
| `templates/layouts/editorial_bleed/templates/08_image_grid_four.svg` | ported | `templates/layouts/editorial_bleed/templates/08_image_grid_four.svg` |  |
| `templates/layouts/editorial_bleed/templates/09_full_statement.svg` | ported | `templates/layouts/editorial_bleed/templates/09_full_statement.svg` |  |
| `templates/layouts/editorial_bleed/templates/10_closing_full.svg` | ported | `templates/layouts/editorial_bleed/templates/10_closing_full.svg` |  |
| `templates/layouts/editorial_bleed/templates/design_spec.md` | ported | `templates/layouts/editorial_bleed/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/layouts/layouts_index.json` | ported | `templates/layouts/layouts_index.json` |  |
| `templates/layouts/moments_square/templates/01_cover.svg` | ported | `templates/layouts/moments_square/templates/01_cover.svg` |  |
| `templates/layouts/moments_square/templates/02_statement.svg` | ported | `templates/layouts/moments_square/templates/02_statement.svg` |  |
| `templates/layouts/moments_square/templates/03_title_content.svg` | ported | `templates/layouts/moments_square/templates/03_title_content.svg` |  |
| `templates/layouts/moments_square/templates/04_two_column.svg` | ported | `templates/layouts/moments_square/templates/04_two_column.svg` |  |
| `templates/layouts/moments_square/templates/05_three_row.svg` | ported | `templates/layouts/moments_square/templates/05_three_row.svg` |  |
| `templates/layouts/moments_square/templates/06_image_center.svg` | ported | `templates/layouts/moments_square/templates/06_image_center.svg` |  |
| `templates/layouts/moments_square/templates/07_image_full.svg` | ported | `templates/layouts/moments_square/templates/07_image_full.svg` |  |
| `templates/layouts/moments_square/templates/08_ending.svg` | ported | `templates/layouts/moments_square/templates/08_ending.svg` |  |
| `templates/layouts/moments_square/templates/design_spec.md` | ported | `templates/layouts/moments_square/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/layouts/presentation_core/templates/01_title_slide.svg` | ported | `templates/layouts/presentation_core/templates/01_title_slide.svg` |  |
| `templates/layouts/presentation_core/templates/02_title_content.svg` | ported | `templates/layouts/presentation_core/templates/02_title_content.svg` |  |
| `templates/layouts/presentation_core/templates/03_section_header.svg` | ported | `templates/layouts/presentation_core/templates/03_section_header.svg` |  |
| `templates/layouts/presentation_core/templates/04_two_content.svg` | ported | `templates/layouts/presentation_core/templates/04_two_content.svg` |  |
| `templates/layouts/presentation_core/templates/05_comparison.svg` | ported | `templates/layouts/presentation_core/templates/05_comparison.svg` |  |
| `templates/layouts/presentation_core/templates/06_title_only.svg` | ported | `templates/layouts/presentation_core/templates/06_title_only.svg` |  |
| `templates/layouts/presentation_core/templates/07_blank.svg` | ported | `templates/layouts/presentation_core/templates/07_blank.svg` |  |
| `templates/layouts/presentation_core/templates/08_content_caption.svg` | ported | `templates/layouts/presentation_core/templates/08_content_caption.svg` |  |
| `templates/layouts/presentation_core/templates/09_picture_caption.svg` | ported | `templates/layouts/presentation_core/templates/09_picture_caption.svg` |  |
| `templates/layouts/presentation_core/templates/10_hero_statement.svg` | ported | `templates/layouts/presentation_core/templates/10_hero_statement.svg` |  |
| `templates/layouts/presentation_core/templates/11_editorial_split.svg` | ported | `templates/layouts/presentation_core/templates/11_editorial_split.svg` |  |
| `templates/layouts/presentation_core/templates/12_three_card.svg` | ported | `templates/layouts/presentation_core/templates/12_three_card.svg` |  |
| `templates/layouts/presentation_core/templates/13_kpi_dashboard.svg` | ported | `templates/layouts/presentation_core/templates/13_kpi_dashboard.svg` |  |
| `templates/layouts/presentation_core/templates/14_process_timeline.svg` | ported | `templates/layouts/presentation_core/templates/14_process_timeline.svg` |  |
| `templates/layouts/presentation_core/templates/15_data_story.svg` | ported | `templates/layouts/presentation_core/templates/15_data_story.svg` |  |
| `templates/layouts/presentation_core/templates/16_title_picture.svg` | ported | `templates/layouts/presentation_core/templates/16_title_picture.svg` |  |
| `templates/layouts/presentation_core/templates/17_two_picture_caption.svg` | ported | `templates/layouts/presentation_core/templates/17_two_picture_caption.svg` |  |
| `templates/layouts/presentation_core/templates/18_screenshot_focus.svg` | ported | `templates/layouts/presentation_core/templates/18_screenshot_focus.svg` |  |
| `templates/layouts/presentation_core/templates/19_chart_insight.svg` | ported | `templates/layouts/presentation_core/templates/19_chart_insight.svg` |  |
| `templates/layouts/presentation_core/templates/20_table_summary.svg` | ported | `templates/layouts/presentation_core/templates/20_table_summary.svg` |  |
| `templates/layouts/presentation_core/templates/design_spec.md` | ported | `templates/layouts/presentation_core/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/layouts/presentation_core_43/templates/01_title_slide.svg` | ported | `templates/layouts/presentation_core_43/templates/01_title_slide.svg` |  |
| `templates/layouts/presentation_core_43/templates/02_title_content.svg` | ported | `templates/layouts/presentation_core_43/templates/02_title_content.svg` |  |
| `templates/layouts/presentation_core_43/templates/03_section_header.svg` | ported | `templates/layouts/presentation_core_43/templates/03_section_header.svg` |  |
| `templates/layouts/presentation_core_43/templates/04_two_content.svg` | ported | `templates/layouts/presentation_core_43/templates/04_two_content.svg` |  |
| `templates/layouts/presentation_core_43/templates/05_comparison.svg` | ported | `templates/layouts/presentation_core_43/templates/05_comparison.svg` |  |
| `templates/layouts/presentation_core_43/templates/06_title_only.svg` | ported | `templates/layouts/presentation_core_43/templates/06_title_only.svg` |  |
| `templates/layouts/presentation_core_43/templates/07_blank.svg` | ported | `templates/layouts/presentation_core_43/templates/07_blank.svg` |  |
| `templates/layouts/presentation_core_43/templates/08_content_caption.svg` | ported | `templates/layouts/presentation_core_43/templates/08_content_caption.svg` |  |
| `templates/layouts/presentation_core_43/templates/09_picture_caption.svg` | ported | `templates/layouts/presentation_core_43/templates/09_picture_caption.svg` |  |
| `templates/layouts/presentation_core_43/templates/10_hero_statement.svg` | ported | `templates/layouts/presentation_core_43/templates/10_hero_statement.svg` |  |
| `templates/layouts/presentation_core_43/templates/11_three_card.svg` | ported | `templates/layouts/presentation_core_43/templates/11_three_card.svg` |  |
| `templates/layouts/presentation_core_43/templates/12_kpi_grid.svg` | ported | `templates/layouts/presentation_core_43/templates/12_kpi_grid.svg` |  |
| `templates/layouts/presentation_core_43/templates/13_process_timeline.svg` | ported | `templates/layouts/presentation_core_43/templates/13_process_timeline.svg` |  |
| `templates/layouts/presentation_core_43/templates/14_stacked_split.svg` | ported | `templates/layouts/presentation_core_43/templates/14_stacked_split.svg` |  |
| `templates/layouts/presentation_core_43/templates/15_chart_insight.svg` | ported | `templates/layouts/presentation_core_43/templates/15_chart_insight.svg` |  |
| `templates/layouts/presentation_core_43/templates/16_table_summary.svg` | ported | `templates/layouts/presentation_core_43/templates/16_table_summary.svg` |  |
| `templates/layouts/presentation_core_43/templates/design_spec.md` | ported | `templates/layouts/presentation_core_43/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/layouts/report_core/templates/01_cover.svg` | ported | `templates/layouts/report_core/templates/01_cover.svg` |  |
| `templates/layouts/report_core/templates/02_section_divider.svg` | ported | `templates/layouts/report_core/templates/02_section_divider.svg` |  |
| `templates/layouts/report_core/templates/03_agenda.svg` | ported | `templates/layouts/report_core/templates/03_agenda.svg` |  |
| `templates/layouts/report_core/templates/04_title_content.svg` | ported | `templates/layouts/report_core/templates/04_title_content.svg` |  |
| `templates/layouts/report_core/templates/05_two_content.svg` | ported | `templates/layouts/report_core/templates/05_two_content.svg` |  |
| `templates/layouts/report_core/templates/06_three_block.svg` | ported | `templates/layouts/report_core/templates/06_three_block.svg` |  |
| `templates/layouts/report_core/templates/07_kpi_row.svg` | ported | `templates/layouts/report_core/templates/07_kpi_row.svg` |  |
| `templates/layouts/report_core/templates/08_chart_insight.svg` | ported | `templates/layouts/report_core/templates/08_chart_insight.svg` |  |
| `templates/layouts/report_core/templates/09_table_summary.svg` | ported | `templates/layouts/report_core/templates/09_table_summary.svg` |  |
| `templates/layouts/report_core/templates/10_process_timeline.svg` | ported | `templates/layouts/report_core/templates/10_process_timeline.svg` |  |
| `templates/layouts/report_core/templates/11_matrix_2x2.svg` | ported | `templates/layouts/report_core/templates/11_matrix_2x2.svg` |  |
| `templates/layouts/report_core/templates/12_appendix.svg` | ported | `templates/layouts/report_core/templates/12_appendix.svg` |  |
| `templates/layouts/report_core/templates/13_closing.svg` | ported | `templates/layouts/report_core/templates/13_closing.svg` |  |
| `templates/layouts/report_core/templates/design_spec.md` | ported | `templates/layouts/report_core/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/layouts/story_vertical/templates/01_cover.svg` | ported | `templates/layouts/story_vertical/templates/01_cover.svg` |  |
| `templates/layouts/story_vertical/templates/02_statement.svg` | ported | `templates/layouts/story_vertical/templates/02_statement.svg` |  |
| `templates/layouts/story_vertical/templates/03_title_content.svg` | ported | `templates/layouts/story_vertical/templates/03_title_content.svg` |  |
| `templates/layouts/story_vertical/templates/04_numbered_list.svg` | ported | `templates/layouts/story_vertical/templates/04_numbered_list.svg` |  |
| `templates/layouts/story_vertical/templates/05_image_full.svg` | ported | `templates/layouts/story_vertical/templates/05_image_full.svg` |  |
| `templates/layouts/story_vertical/templates/06_image_top_text.svg` | ported | `templates/layouts/story_vertical/templates/06_image_top_text.svg` |  |
| `templates/layouts/story_vertical/templates/07_two_block.svg` | ported | `templates/layouts/story_vertical/templates/07_two_block.svg` |  |
| `templates/layouts/story_vertical/templates/08_step_flow.svg` | ported | `templates/layouts/story_vertical/templates/08_step_flow.svg` |  |
| `templates/layouts/story_vertical/templates/09_ending.svg` | ported | `templates/layouts/story_vertical/templates/09_ending.svg` |  |
| `templates/layouts/story_vertical/templates/design_spec.md` | ported | `templates/layouts/story_vertical/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/layouts/xiaohongshu_post/templates/01_cover.svg` | ported | `templates/layouts/xiaohongshu_post/templates/01_cover.svg` |  |
| `templates/layouts/xiaohongshu_post/templates/02_statement.svg` | ported | `templates/layouts/xiaohongshu_post/templates/02_statement.svg` |  |
| `templates/layouts/xiaohongshu_post/templates/03_title_content.svg` | ported | `templates/layouts/xiaohongshu_post/templates/03_title_content.svg` |  |
| `templates/layouts/xiaohongshu_post/templates/04_numbered_list.svg` | ported | `templates/layouts/xiaohongshu_post/templates/04_numbered_list.svg` |  |
| `templates/layouts/xiaohongshu_post/templates/05_two_card_stack.svg` | ported | `templates/layouts/xiaohongshu_post/templates/05_two_card_stack.svg` |  |
| `templates/layouts/xiaohongshu_post/templates/06_image_top_text.svg` | ported | `templates/layouts/xiaohongshu_post/templates/06_image_top_text.svg` |  |
| `templates/layouts/xiaohongshu_post/templates/07_image_full_caption.svg` | ported | `templates/layouts/xiaohongshu_post/templates/07_image_full_caption.svg` |  |
| `templates/layouts/xiaohongshu_post/templates/08_quote.svg` | ported | `templates/layouts/xiaohongshu_post/templates/08_quote.svg` |  |
| `templates/layouts/xiaohongshu_post/templates/09_step_flow.svg` | ported | `templates/layouts/xiaohongshu_post/templates/09_step_flow.svg` |  |
| `templates/layouts/xiaohongshu_post/templates/10_ending.svg` | ported | `templates/layouts/xiaohongshu_post/templates/10_ending.svg` |  |
| `templates/layouts/xiaohongshu_post/templates/design_spec.md` | ported | `templates/layouts/xiaohongshu_post/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/scaffolds/design_spec.md` | ported | `templates/scaffolds/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/scaffolds/spec_lock.md` | ported | `templates/scaffolds/spec_lock.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/schemas/design_spec.schema.json` | ported | `templates/schemas/design_spec.schema.json` |  |
| `templates/schemas/spec_lock.schema.json` | ported | `templates/schemas/spec_lock.schema.json` |  |
| `templates/spec_lock_reference.md` | ported | `templates/spec_lock_reference.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/README.md` | ported | `templates/styles/README.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/academic-research/templates/design_spec.md` | ported | `templates/styles/academic-research/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/consulting-decision/templates/design_spec.md` | ported | `templates/styles/consulting-decision/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/creative-pitch/templates/design_spec.md` | ported | `templates/styles/creative-pitch/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/duty-manual/templates/design_spec.md` | ported | `templates/styles/duty-manual/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/incident-postmortem/templates/design_spec.md` | ported | `templates/styles/incident-postmortem/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/investor-pitch/templates/design_spec.md` | ported | `templates/styles/investor-pitch/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/mbb-consulting/templates/design_spec.md` | ported | `templates/styles/mbb-consulting/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/narrative-keynote/templates/design_spec.md` | ported | `templates/styles/narrative-keynote/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/operating-review/templates/design_spec.md` | ported | `templates/styles/operating-review/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/product-launch/templates/design_spec.md` | ported | `templates/styles/product-launch/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/science-explainer/templates/design_spec.md` | ported | `templates/styles/science-explainer/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/solution-proposal/templates/design_spec.md` | ported | `templates/styles/solution-proposal/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/styles_index.json` | ported | `templates/styles/styles_index.json` |  |
| `templates/styles/technical-deepdive/templates/design_spec.md` | ported | `templates/styles/technical-deepdive/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/styles/workshop-teaching/templates/design_spec.md` | ported | `templates/styles/workshop-teaching/templates/design_spec.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/tables/README.md` | ported | `templates/tables/README.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/tables/comparison_matrix.svg` | ported | `templates/tables/comparison_matrix.svg` |  |
| `templates/tables/feature_matrix.svg` | ported | `templates/tables/feature_matrix.svg` |  |
| `templates/tables/hierarchical_table.svg` | ported | `templates/tables/hierarchical_table.svg` |  |
| `templates/tables/metric_table.svg` | ported | `templates/tables/metric_table.svg` |  |
| `templates/tables/rating_matrix.svg` | ported | `templates/tables/rating_matrix.svg` |  |
| `templates/tables/record_table.svg` | ported | `templates/tables/record_table.svg` |  |
| `templates/tables/table-vocabulary.md` | ported | `templates/tables/table-vocabulary.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `templates/tables/tables_index.json` | ported | `templates/tables/tables_index.json` |  |
| `workflows/create-template.md` | ported | `workflows/create-template.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/create-template/create-brand.md` | ported | `workflows/create-template/create-brand.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/create-template/create-deck.md` | ported | `workflows/create-template/create-deck.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/create-template/create-layout.md` | ported | `workflows/create-template/create-layout.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/create-template/create-style.md` | ported | `workflows/create-template/create-style.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/edit-native-pptx.md` | ported | `workflows/edit-native-pptx.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/generate-pptx.md` | adapted | `workflows/generate-pptx.md` | Rewritten around MCP tools; gates, reading batches, and cadence kept. |
| `workflows/governance/failure-recovery.md` | ported | `workflows/governance/failure-recovery.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/index.md` | ported | `workflows/index.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `workflows/profiles/beautify-pptx.md` | ported | `workflows/profiles/beautify-pptx.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/profiles/image-to-pptx.md` | ported | `workflows/profiles/image-to-pptx.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/profiles/quick-generate.md` | adapted | `workflows/profiles/quick-generate.md` | Rewritten around MCP tools; profile boundary and cadence kept. |
| `workflows/routing.md` | ported | `workflows/routing.md` | Script steps replaced by step names; rust-pptx note at the top. |
| `workflows/stages/apply-template-workspace.md` | ported | `workflows/stages/apply-template-workspace.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/stages/customize-animations.md` | excluded | | Animations are out of scope for rust-pptx. |
| `workflows/stages/generate-audio.md` | excluded | | Narration audio is out of scope for rust-pptx. |
| `workflows/stages/live-preview.md` | excluded | | Upstream browser editor server; rust-pptx has its own Web UI and preview_slide. |
| `workflows/stages/refine-spec.md` | ported | `workflows/stages/refine-spec.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/stages/resume-execute.md` | ported | `workflows/stages/resume-execute.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/stages/topic-research.md` | ported | `workflows/stages/topic-research.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/stages/verify-charts.md` | ported | `workflows/stages/verify-charts.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/stages/visual-review.md` | ported | `workflows/stages/visual-review.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `workflows/stages/web-image-review.md` | ported | `workflows/stages/web-image-review.md` | rust-pptx note at the top on what applies and what does not; script steps replaced by step names. |
| `templates/icons/` | excluded | | Upstream icon libraries (12,000+ SVGs, about 49 MB); rust-pptx ships its own built-in icon set (references/icons-and-images.md). |
| `templates/sounds/` | excluded | | Sound cues; animations and sound are out of scope. |
| `templates/brands/` | excluded | | Presets imitating real companies' brand identities; not shipped. |
| `templates/decks/` | excluded | | Deck templates of real organizations; not shipped. |
| `references/ai-image-comparison/` | excluded | | Image-prompt comparison gallery whose images are not part of the skill. |
