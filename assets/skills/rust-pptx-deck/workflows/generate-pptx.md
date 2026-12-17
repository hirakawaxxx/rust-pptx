---
description: Default Generate PPTX route in rust-pptx, from source intake through planning, SVG authoring, quality gates, and native PPTX export.
---

# Generate PPTX Route (Default)

> Load only after [`routing.md`](./routing.md) selects Default Generate or its Default Beautify profile. An explicit quick request loads [`quick-generate.md`](./profiles/quick-generate.md) instead. Artifacts and tool steps translate through [`rust-pptx-mapping.md`](../references/rust-pptx-mapping.md).

**Pipeline**: `Sources → [Topic Research] → create_project → Stage-1 confirm → [Apply template] → Stage-2 confirm → Design Spec + Execution Lock → [Images] → Executor (upsert_slide / preview_slide) → Quality gates → export_pptx`

- Page SVG authoring stays with the current main agent ([`executor-base.md`](../references/executor-base.md) §3). Gate checklists are internal: report at most one compact status line on pass, or only the blocking items on failure.
- The slides stored with `upsert_slide` are the only visible slide source. `export_pptx` compiles them; nothing else feeds the deck.
- Cross-cutting authorities: [`failure-recovery.md`](./governance/failure-recovery.md) (stop and resume) and [`apply-template-workspace.md`](./stages/apply-template-workspace.md) (template use).

---

## Step 1: Source Content

🚧 **GATE**: the user supplied a topic or goal and any initial material.

| Input | Action |
|---|---|
| PDF, Office, PPTX, HTML, URL | Read the content the host lets you read (attached text, extracted text, or a summary the user gives). rust-pptx does not convert documents. |
| CSV / TSV / wide datasets | Read the relevant slices only |
| Markdown / chat text | Read directly |
| Topic only | Run [`topic-research`](stages/topic-research.md) first |

After reading every source, run `topic-research` **only** for factual gaps where the requested outcome would otherwise invent or omit externally verifiable claims. Closed corpora stay inside the supplied material.

## Step 2: Project

🚧 **GATE**: Step 1 complete.

Call `list_design_assets` to see registered Brands, Layouts, and Kits. Defer `create_project` until Stage 1 fixes the canvas and template mode (Step 4). Keep sources in the conversation; there is no import folder.

## Step 3: Template Candidates

Silent preparation, no question to the user. Candidates are registered design assets (`list_design_assets`) or an exact asset the user names. A raw PPTX the user calls a template is source material for Generate; to reuse its masters, register it with `import_pptx_kit` or route to Edit Native PPTX ([`routing.md`](./routing.md) §4).

## Step 4: Strategist Phase (mandatory)

🚧 **GATE**: Steps 1–3 complete.

**Hard rule — a template never rewrites the goal**: audience, intent, outcome, core message, delivery context, and afterlife come from the user request and the sources only.

Read the planning core in one batch: [`strategist.md`](../references/strategist.md), [`plan-core.md`](../references/plan-core.md), [`canvas-formats.md`](../references/canvas-formats.md).

⛔ **BLOCKING — two-stage confirmation** (unless the user explicitly delegates the decisions; only the user confirms, never fabricate a confirmation):

1. **Stage 1** — in the conversation, propose and confirm: language, the six communication-contract fields and `content_divergence` ([`plan-core.md`](../references/plan-core.md) §1), canvas, page-count range, and `free_design` vs `templates` with the selected assets. Wait for the answer. Stage 1 is intermediate: once answered, continue straight to Stage 2.
2. **Template use**: for `templates`, run [`apply-template-workspace.md`](./stages/apply-template-workspace.md) on every confirmed asset, then read [`strategist-template.md`](../references/strategist-template.md). For `free_design`, skip.
3. **Stage 2 capability batch** — read together before building three directions under [`strategist.md`](../references/strategist.md) §d: [`strategist-image.md`](../references/strategist-image.md), [`modes/_index.md`](../references/modes/_index.md), [`visual-styles/_index.md`](../references/visual-styles/_index.md), [`image-renderings/_index.md`](../references/image-renderings/_index.md), [`icons-and-images.md`](../references/icons-and-images.md), [`chart-vocabulary.md`](../templates/charts/chart-vocabulary.md), [`table-vocabulary.md`](../templates/tables/table-vocabulary.md), [`image-layout-patterns.md`](../references/image-layout-patterns.md), [`preset-shape-vocabulary.md`](../references/preset-shape-vocabulary.md), [`executor-structure.md`](../references/executor-structure.md). The last three are execution-awareness vocabularies only.
4. **Stage 2** — present the three directions and the production choices (reading mode, mode + visual style, exact page count, color, icons, typography, image sources, speaker notes, `refine_spec`) and wait for the user's choice.

**Production outcomes** — Speaker notes default to on. Animations, transitions, and narration are not supported in rust-pptx; if the user asks for them, say so once and continue without them.

⛔ **GATE — final confirmation → Design Spec → optional refine → lock**

1. Read [`design_spec_reference.md`](../templates/design_spec_reference.md) and write the Design Spec §§I–X once, at the confirmed depth, from the confirmation and the sources ([`strategist.md`](../references/strategist.md) §§1, 6.2).
2. Audit it field by field against the confirmation (**Gate 1**).
3. If `refine_spec: true`, run [`refine-spec`](stages/refine-spec.md) and wait for explicit approval before locking.
4. Read [`spec_lock_reference.md`](../templates/spec_lock_reference.md), write the Execution Lock once from the approved spec, and verify lock fidelity (**Gate 2**).
5. Call `create_project` with the confirmed canvas, `brand_id` when a Brand applies, and the Design Spec plus its `## Execution Lock` section as `design_spec`.

## Step 5: Images (conditional)

🚧 **GATE**: the project exists. **Trigger**: §VIII lists images.

rust-pptx cannot generate, search, slice, or treat images. Read [`image-base.md`](../references/image-base.md) for the planning rules, then:

- **User-provided images**: confirm each one is available as a `data:` URI or a file under the project's `project_dir`.
- **Images that would need generation, web search, or treatment**: list them for the user with the exact need (subject, crop, aspect, mood). Use what the user supplies. If nothing arrives, replace the role with a native-shape or text alternative and record the change; never ship a placeholder as final.
- When the host itself offers image generation or search, [`image-generator.md`](../references/image-generator.md) and [`image-searcher.md`](../references/image-searcher.md) hold the prompt and selection craft.

## Step 6: Executor Phase

🚧 **GATE**: Steps 4 and 5 complete.

Load the Executor bundle ([`executor-base.md`](../references/executor-base.md)) in one batch before P01, plus the locked mode and visual-style files, plus [`executor-structured.md`](../references/executor-structured.md) only when the lock says `pptx_structure.mode: structured`, plus any chart or table catalog entry through [`executor-visualization.md`](../references/executor-visualization.md). Also read [`svg-contract.md`](../references/svg-contract.md) and §3 of [`rust-pptx-mapping.md`](../references/rust-pptx-mapping.md) so every page stays inside what rust-pptx converts.

- **Context discipline**: reuse the spec and lock while context is intact; after a fresh or compacted context, re-read them once ([`failure-recovery.md`](./governance/failure-recovery.md)). Re-read the lock silently after P05, P10, P15, … when more pages follow. §IX is the exact ordered roster.
- **Design parameter confirmation** (before P01): post one compact line set — objective, canvas, body size, palette HEX, font plan.
- **Authoring cadence**: write pages in order and save each with `upsert_slide` (`page_index`, `title`, `page_rhythm` from the lock, `layout_id` when a Layout applies, `speaker_notes`). `validation_errors` must be empty before moving on. Read `validation_warnings` as signals and judge them against the page's intent ([`anti-slop.md`](../references/anti-slop.md), [`visual-review.md`](../references/visual-review.md) §2).
- **Early gate** (rosters of 7+ pages, after P05 and before P06): `preview_slide` P01–P05, then emit `gate-signal: method=<rule or none> | page-local=<count>`. Fix method-level problems (a repeated mistake in how pages are built) before P06; fix page-local problems in one consolidated pass.
- **Final quality gate** (all pages saved): `preview_slide` every page, check that every `Native-ready =yes` chart or table carries its marker and JSON, apply the `[CARRIERS]` review in [`executor-base.md`](../references/executor-base.md) §3, and fix everything in one consolidated pass.
- **Late stages before export**:
  - **Speaker notes**: if enabled, follow [`executor-notes.md`](../references/executor-notes.md) and save notes with each page's `upsert_slide`.
  - **Charts**: if data charts exist, run [`verify-charts`](stages/verify-charts.md).
  - **Visual review** (opt-in): run [`visual-review`](stages/visual-review.md) only on explicit request.

## Step 7: Export

🚧 **GATE**: every page valid; notes ready if enabled; conditional stages passed. If any required image is still missing, stop and list the exact files; never ship placeholders.

Call `export_pptx` with an output path ending in `.pptx` (no `..`). Add `native_charts: true` when the deck has native-ready charts. Add `base_pptx_path` only when appending onto an existing deck ([`pptx-roundtrip.md`](../references/pptx-roundtrip.md)). Report the path and any material warnings.

## Revision Round (delivered project)

Stay in this route and fix at the owning layer without restarting planning. Wording or content edits update the page (`upsert_slide`), its §IX block, its notes, and any repeated element on other pages. Adding, dropping, or moving slides renumbers `page_index`, footers, the TOC, §IX, and `page_rhythm`. Re-run the final quality gate for the affected pages, then `export_pptx`.
