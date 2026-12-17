# Reading the Ported References in rust-pptx

Most files under `references/`, `workflows/`, and `templates/` come from the ppt-master skill (MIT, see `NOTICE.md`). They keep ppt-master's vocabulary so the knowledge stays intact. This page is the single translation layer: when a ported file names an artifact, a tool step, or an SVG feature, resolve it here.

## 1. Artifacts

| Ported text says | In rust-pptx |
|---|---|
| `<project_path>` / project init | `create_project` (returns `project_id`). There is no project folder to manage; slides live in the rust-pptx store and the Web UI. |
| `design_spec.md` (§I–§XI) | The `design_spec` text of `create_project`. Write the same sections in the same order. |
| `spec_lock.md` | A final `## Execution Lock` section inside the same `design_spec` text, written once after the spec is approved. Re-read it with `list_projects` / the project status resource before each batch of pages. |
| `svg_output/<NN>_*.svg` | `upsert_slide(project_id, page_index, svg_content, …)`, one call per page. |
| `notes/<NN>.md` / speaker-notes files | The `speaker_notes` argument of `upsert_slide`. |
| `page_rhythm` in the lock | The `page_rhythm` argument of `upsert_slide` (`anchor`, `dense`, `breathing`) plus the lock line. |
| `images/` (prepared images) | Images the user supplies: a `data:` URI or a file under the project's `project_dir`, referenced from `<image href>`. |
| `icons/` (synced icons) | The built-in icon set, referenced with `<use href="#icon-…"/>`; see `references/icons-and-images.md`. |
| `analysis/`, `.review/`, `result.json`, logs | Not kept as files. Keep the content in the conversation, in `design_spec`, or in `change_summary` on `upsert_slide`. |
| Confirm UI / confirmation page | Ask the user in the conversation. Every `⛔ BLOCKING` gate still means: stop and wait for the user's answer. |

## 2. Tool steps

Ported files describe some steps as "run the checker", "render", "finalize", or "export". Use these instead:

| Step in the ported text | rust-pptx |
|---|---|
| Project initialisation | `create_project` (`brand_id` optional) |
| Template and asset discovery | `list_design_assets`, `get_design_asset`; register new ones with `save_design_asset` or `import_pptx_kit` |
| SVG quality check / contract check | Automatic in `upsert_slide`: read `valid`, `validation_errors` (must be empty) and `validation_warnings` |
| Render a page to PNG for review | `preview_slide` |
| Finalize SVG, convert to PPTX, export | `export_pptx` (`native_charts: true` to emit native charts; `base_pptx_path` to append onto an existing deck) |
| Chart / table catalog lookup ("recall", "validate") | Read `templates/charts/chart-vocabulary.md` or `templates/tables/table-vocabulary.md` and open the matching SVG under `templates/charts/` or `templates/tables/` directly |
| Icon search and sync | Pick from the built-in set; no sync step |
| Preset-shape or Boolean-shape generator | Draw the geometry yourself as `<path>` / `<polygon>` (see §3) |
| Image generation, web image search, image treatment, image slicing, basemap generation | Not available inside rust-pptx. Use images the user provides; if an image is missing, plan a placeholder or a native-shape alternative and tell the user |
| Text measurement / position helpers | Estimate in the SVG; verify with `preview_slide` |
| Audio narration, video export, animations, transitions, sound cues | Not supported. Skip those stages and their fields |
| Roundtrip editing of an existing PPTX | `export_pptx` with `base_pptx_path` appends the project's pages after the existing slides and keeps masters, theme, and the original slides; in-place page replacement and object-level restore are not offered through MCP. See `references/pptx-roundtrip.md` |

When a ported file gives a shell command, treat it as a description of the step and use the row above.

## 3. SVG features: what rust-pptx converts today

The binding contract is `references/svg-contract.md`. `upsert_slide` rejects anything outside it. The ported references describe the full ppt-master grammar, which is wider. Work support for the rows marked *planned* is under way; until a row is done, use the fallback.

| ppt-master feature | rust-pptx today | Fallback until supported |
|---|---|---|
| `marker` line ends (arrowheads) | planned | Draw the arrowhead as a small `<polygon>` grouped with the line |
| `clipPath` image clipping (circle, rounded, custom shape, multi-window crops) | planned; rectangular crop works via `preserveAspectRatio="… slice"` | Use rectangular crops; frame with a shape outline instead of a mask |
| `filter` shadow and glow | planned | Omit, or suggest depth with a slightly offset darker shape |
| `pattern` fills (DrawingML preset patterns) | planned | Solid or low-opacity fills; hatch with thin `<line>` sets only when meaning needs it |
| `mask` | not supported | Use gradients with `stop-opacity` |
| Office preset shapes with adjust values (`data-pptx-*` preset contract) | planned; `rect`, rounded `rect`, `circle`, `ellipse` map to presets, everything else to custom geometry | Draw chevrons, arrows, arcs, callouts as `<path>`; the result is editable but has no adjust handles |
| Boolean shape operations | Draw the resulting outline as one `<path>` | — |
| Text: `letter-spacing`, `baseline-shift` super/sub, underline/strike, text outline, gradient or picture text fill, native bullets, `xml:space` | planned | Use separate `<tspan>` runs with smaller size and `dy` for super/sub; type bullets as characters |
| Focal radial gradient (`fx`/`fy`), `gradientTransform` | planned | Plain `linearGradient` / `radialGradient` |
| Native charts: 22 types | 4 types: `column`, `bar`, `line`, `pie` (`references/native-charts.md`) | Other chart types stay as SVG drawings |
| Native tables: merged cells, per-side borders, rich runs | planned; simple header + rows (`references/native-tables.md`) | Draw complex tables as SVG |
| Office Math formulas | planned | Write the formula as text, or as an image the user provides |
| Internal slide links (`#slide-N`) | planned; external `https://` links work | Write the target page as text |
| Animations, transitions, sound | out of scope | — |
| Structured Master/Layout packaging (`pptx_structure: structured`) | partial: `import_pptx_kit` and `base_pptx_path` keep masters and layouts | Use `flat` |

## 4. Precedence

1. `references/svg-contract.md` and the result of `upsert_slide` decide what is valid.
2. `SKILL.md` and the Japanese rust-pptx guides (`anti-slop`, `page-rhythm`, `native-charts`, `native-tables`, `icons-and-images`, `pptx-roundtrip`) decide rust-pptx specifics.
3. The ported references supply the craft: planning, composition, diagrams, typography, color, review. Where they conflict with 1 or 2, follow 1 or 2 and keep the intent.
