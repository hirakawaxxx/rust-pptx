---
description: One-pass Generate profile in rust-pptx, where the agent decides preparation, authors SVG directly, and exports without a confirmation round.
---

# Quick Generate Profile

> A Generate profile, not a top-level route. The main agent finishes one uninterrupted run without the Strategist confirmation rounds. Speed removes interaction and durable planning, never source fidelity or authoring craft. Artifacts and tool steps translate through [`rust-pptx-mapping.md`](../../references/rust-pptx-mapping.md).

**Trigger**: an explicit quick or fast request, a request to skip planning or confirmation, or Image to PPTX activation. Page count never triggers or blocks Quick.

## 1. Profile Boundary

- **Authority and memory**: honor every explicit user constraint and decide everything else directly; pause only on user interruption or an unresolved hard prerequisite. Decisions live in the conversation. Still write a short `design_spec` on `create_project` (objective, canvas, palette, typography, roster with `page_rhythm`) so a later revision can recover the plan.
- **Production defaults**: speaker notes on for ordinary Quick (Image to PPTX keeps them off unless requested; Beautify Quick follows [`beautify-pptx.md`](./beautify-pptx.md) §5). Animations, transitions, and narration are not supported.

## 2. Source and Resource Preparation

1. **Source intake**: topic-only or critical factual gaps → [`topic-research`](../stages/topic-research.md) (gaps only). Image to PPTX frames → normalize the ordered frame roster ([`image-to-pptx.md`](./image-to-pptx.md) §2). Other sources → read what the host can read.
2. **Template branch** (Image to PPTX always uses free design): an exact registered asset the user names → [`apply-template-workspace`](../stages/apply-template-workspace.md). Otherwise free design; bare template or brand names are only a brief.
3. **Load the planning batch once**: [`plan-core.md`](../../references/plan-core.md), [`canvas-formats.md`](../../references/canvas-formats.md), [`modes/_index.md`](../../references/modes/_index.md), [`visual-styles/_index.md`](../../references/visual-styles/_index.md), [`image-renderings/_index.md`](../../references/image-renderings/_index.md), [`icons-and-images.md`](../../references/icons-and-images.md), [`chart-vocabulary.md`](../../templates/charts/chart-vocabulary.md), [`table-vocabulary.md`](../../templates/tables/table-vocabulary.md).
4. **Resolve one complete solution in context** (never three candidates): freeze the mode, visual style, and rendering IDs and read only those detail files; apply [`visual-styles/_index.md`](../../references/visual-styles/_index.md) §2's subject-derived shape-language check; write positive visual-style craft (shape character, composition, density, whitespace, typography, texture), never generic filler or avoidance lists. Resolve the beats, page count, roster with `Relationships` and `page_rhythm` ([`plan-core.md`](../../references/plan-core.md) §§3–4), reading mode, palette, typography, icons, image needs, and chart or table references.
5. **Resources**: confirm user-supplied images; list any image that would need generation, search, or treatment and use a native alternative when it is not supplied ([`image-base.md`](../../references/image-base.md)). Keep exact LaTeX and link targets in context.
6. Call `create_project`.

## 3. Direct SVG Authoring

Load the Executor bundle ([`executor-base.md`](../../references/executor-base.md)) in one batch before P01, plus [`svg-contract.md`](../../references/svg-contract.md) and §3 of [`rust-pptx-mapping.md`](../../references/rust-pptx-mapping.md). For a Layout or Kit with masters, also load [`executor-structured.md`](../../references/executor-structured.md) and [`pptx-structure-interface.md`](../../references/pptx-structure-interface.md). Load a chart or table catalog entry through [`executor-visualization.md`](../../references/executor-visualization.md).

`executor-base.md` binds Quick the same way as Default, except that lock re-reads are replaced by the context decisions above.

- **Canvas**: one viewBox for every page (`0 0 1280 720` by default).
- **Authoring stack**: apply the bundle across images, shapes, charts, tables, topology, formulas, and links. Image to PPTX follows its own reconstruction stack ([`image-to-pptx.md`](./image-to-pptx.md) §§4–7).
- **Cadence**: author in order and save each page with `upsert_slide`. On rosters of 7+ pages, `preview_slide` P01–P05 before P06, emit `gate-signal: method=<rule or none> | page-local=<count>`, fix method-level issues first, and fix page-local issues in one pass.

## 4. Export

1. **Charts** (conditional): run the Quick branch of [`verify-charts`](../stages/verify-charts.md).
2. **Final check** (mandatory): every page valid; `preview_slide` each page; apply the `[CARRIERS]` review in [`executor-base.md`](../../references/executor-base.md) §3; fix in one consolidated pass.
3. **Notes** (when enabled): follow [`executor-notes.md`](../../references/executor-notes.md) and store notes through `upsert_slide`.
4. **Export**: `export_pptx` (`native_charts: true` for native-ready charts). On failure, fix the owning page and export again.
5. **Revision**: edit the affected pages directly (renumber footers, TOC, and notes when pages move), re-run the final check, and export again.

Report the exported path, the resolved mode, style, and image sources, and any image role replaced by a native alternative.
