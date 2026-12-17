> rust-pptx: read tool steps, artifacts, and not-yet-supported SVG features through [rust-pptx-mapping.md](rust-pptx-mapping.md).

# Shared Technical Standards

Compatibility router for the split SVG specifications. The always-on authoring contract is [`shared-standards-core.md`](./shared-standards-core.md); Default and Quick Generate load the full universal Executor bundle per [`executor-base.md`](./executor-base.md), and other SVG-authoring routes (Create Template, Edit Native PPTX) load deeper modules conditionally per the top of the core. This file is a pointer, not a combined runtime authority.
