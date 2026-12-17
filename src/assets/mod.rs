//! Embedded prompts and SVG contract documentation compiled directly into the binary.

pub mod design_kits;
pub mod icons;

use rmcp::schemars;
use serde::{Deserialize, Serialize};

/// Strategist role prompt for creating presentation design specifications (`design_spec`).
pub const STRATEGIST_PROMPT: &str = include_str!("../../assets/prompts/strategist.md");

/// Executor role prompt for generating `ppt-master` / `rust-pptx` compliant SVG slides.
pub const EXECUTOR_PROMPT: &str = include_str!("../../assets/prompts/executor.md");

/// MVP SVG contract specification shared as an MCP resource and CLI reference.
pub const SVG_CONTRACT: &str = include_str!("../../assets/docs/svg-contract.md");

/// Metadata and content for an embedded prompt asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PromptAsset {
    pub name: &'static str,
    pub description: &'static str,
    pub content: &'static str,
}

const PROMPTS: &[PromptAsset] = &[
    PromptAsset {
        name: "strategist",
        description: "Create a structured presentation design specification (design_spec) before generating slides.",
        content: STRATEGIST_PROMPT,
    },
    PromptAsset {
        name: "executor",
        description: "Generate ppt-master / rust-pptx contract-compliant SVG slides from a design_spec.",
        content: EXECUTOR_PROMPT,
    },
];

/// Lists all embedded prompts available for MCP Prompts and CLI helpers.
pub fn list_prompts() -> &'static [PromptAsset] {
    PROMPTS
}

/// Looks up an embedded prompt by name.
pub fn get_prompt(name: &str) -> Option<&'static PromptAsset> {
    PROMPTS.iter().find(|p| p.name == name)
}

/// Metadata and SVG content for a bundled slide layout template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TemplateAsset {
    pub name: &'static str,
    pub description: &'static str,
    pub content: &'static str,
}

const TEMPLATES: &[TemplateAsset] = &[
    TemplateAsset {
        name: "01_cover",
        description: "16:9 cover slide with title, subtitle, accent bar, and presenter footer.",
        content: include_str!("../../assets/templates/01_cover.svg"),
    },
    TemplateAsset {
        name: "02_section",
        description: "16:9 section divider slide with large chapter number and summary line.",
        content: include_str!("../../assets/templates/02_section.svg"),
    },
    TemplateAsset {
        name: "03_two_column",
        description: "16:9 two-column comparison slide with header and dual accent cards.",
        content: include_str!("../../assets/templates/03_two_column.svg"),
    },
    TemplateAsset {
        name: "04_summary",
        description: "16:9 summary / next-steps slide with three action cards.",
        content: include_str!("../../assets/templates/04_summary.svg"),
    },
];

/// Lists all bundled SVG slide templates.
pub fn list_templates() -> &'static [TemplateAsset] {
    TEMPLATES
}

/// Looks up a bundled SVG slide template by name (with or without `.svg` suffix).
pub fn get_template(name: &str) -> Option<&'static TemplateAsset> {
    let key = name.strip_suffix(".svg").unwrap_or(name);
    TEMPLATES.iter().find(|t| t.name == key)
}

/// SEP-2640 Skills over MCP metadata for the bundled `rust-pptx-deck` skill.
pub const DECK_SKILL_NAME: &str = "rust-pptx-deck";
pub const DECK_SKILL_DESCRIPTION: &str = "Create and refine natively editable 16:9 PowerPoint (.pptx) presentations via rust-pptx MCP tools using the ppt-master SVG-to-DrawingML workflow.";
pub const DECK_SKILL_URI: &str = "skill://rust-pptx-deck/SKILL.md";
pub const DECK_SKILL_MD: &str = include_str!("../../assets/skills/rust-pptx-deck/SKILL.md");

/// One file served under a `skill://` URI for SEP-2640 Skills over MCP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillFileAsset {
    pub uri: &'static str,
    pub mime_type: &'static str,
    pub content: &'static str,
}

const DECK_SKILL_FILES: &[SkillFileAsset] = &[
    SkillFileAsset {
        uri: DECK_SKILL_URI,
        mime_type: "text/markdown",
        content: DECK_SKILL_MD,
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/references/svg-contract.md",
        mime_type: "text/markdown",
        content: SVG_CONTRACT,
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/references/strategist.md",
        mime_type: "text/markdown",
        content: STRATEGIST_PROMPT,
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/references/executor.md",
        mime_type: "text/markdown",
        content: EXECUTOR_PROMPT,
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/references/anti-slop.md",
        mime_type: "text/markdown",
        content: include_str!("../../assets/skills/rust-pptx-deck/references/anti-slop.md"),
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/references/native-charts.md",
        mime_type: "text/markdown",
        content: include_str!("../../assets/skills/rust-pptx-deck/references/native-charts.md"),
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/references/native-tables.md",
        mime_type: "text/markdown",
        content: include_str!("../../assets/skills/rust-pptx-deck/references/native-tables.md"),
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/references/icons-and-images.md",
        mime_type: "text/markdown",
        content: include_str!("../../assets/skills/rust-pptx-deck/references/icons-and-images.md"),
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/references/diagrams.md",
        mime_type: "text/markdown",
        content: include_str!("../../assets/skills/rust-pptx-deck/references/diagrams.md"),
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/references/page-rhythm.md",
        mime_type: "text/markdown",
        content: include_str!("../../assets/skills/rust-pptx-deck/references/page-rhythm.md"),
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/references/pptx-roundtrip.md",
        mime_type: "text/markdown",
        content: include_str!("../../assets/skills/rust-pptx-deck/references/pptx-roundtrip.md"),
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/templates/01_cover.svg",
        mime_type: "image/svg+xml",
        content: include_str!("../../assets/templates/01_cover.svg"),
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/templates/02_section.svg",
        mime_type: "image/svg+xml",
        content: include_str!("../../assets/templates/02_section.svg"),
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/templates/03_two_column.svg",
        mime_type: "image/svg+xml",
        content: include_str!("../../assets/templates/03_two_column.svg"),
    },
    SkillFileAsset {
        uri: "skill://rust-pptx-deck/templates/04_summary.svg",
        mime_type: "image/svg+xml",
        content: include_str!("../../assets/templates/04_summary.svg"),
    },
];

/// Lists all files belonging to the bundled `rust-pptx-deck` skill.
pub fn list_deck_skill_files() -> &'static [SkillFileAsset] {
    DECK_SKILL_FILES
}

/// Topic of the deck authoring guide returned by `get_deck_guide`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DeckGuideTopic {
    /// The full workflow (the `SKILL.md` body).
    Overview,
    /// How to fix each Anti-Slop validation warning, with examples.
    AntiSlop,
    /// PowerPoint-editable native charts.
    NativeCharts,
    /// PowerPoint-editable native tables.
    NativeTables,
    /// Built-in vector icons and image cropping.
    IconsAndImages,
    /// When and how to draw diagrams (flows, cycles, matrices, trees, Venn).
    Diagrams,
    /// Choosing `page_rhythm` for `upsert_slide`.
    PageRhythm,
    /// Adding slides to an existing PPTX via `base_pptx_path`.
    PptxRoundtrip,
    /// The SVG contract specification.
    SvgContract,
    /// Strategist role instructions (structure design).
    Strategist,
    /// Executor role instructions (slide SVG generation).
    Executor,
}

impl DeckGuideTopic {
    pub const ALL: [Self; 11] = [
        Self::Overview,
        Self::AntiSlop,
        Self::NativeCharts,
        Self::NativeTables,
        Self::IconsAndImages,
        Self::Diagrams,
        Self::PageRhythm,
        Self::PptxRoundtrip,
        Self::SvgContract,
        Self::Strategist,
        Self::Executor,
    ];

    /// The `skill://` file that serves this topic. `overview` is the skill body itself; the rest
    /// are the detail files that `SKILL.md` lists in its index.
    pub fn uri(self) -> &'static str {
        match self {
            Self::Overview => DECK_SKILL_URI,
            Self::AntiSlop => "skill://rust-pptx-deck/references/anti-slop.md",
            Self::NativeCharts => "skill://rust-pptx-deck/references/native-charts.md",
            Self::NativeTables => "skill://rust-pptx-deck/references/native-tables.md",
            Self::IconsAndImages => "skill://rust-pptx-deck/references/icons-and-images.md",
            Self::Diagrams => "skill://rust-pptx-deck/references/diagrams.md",
            Self::PageRhythm => "skill://rust-pptx-deck/references/page-rhythm.md",
            Self::PptxRoundtrip => "skill://rust-pptx-deck/references/pptx-roundtrip.md",
            Self::SvgContract => "skill://rust-pptx-deck/references/svg-contract.md",
            Self::Strategist => "skill://rust-pptx-deck/references/strategist.md",
            Self::Executor => "skill://rust-pptx-deck/references/executor.md",
        }
    }
}

/// Upper bound on `server_instructions()` length in characters. Claude Code cuts server
/// instructions at 4,096 characters; this leaves room for later edits to `SKILL.md`.
pub const SERVER_INSTRUCTIONS_MAX_CHARS: usize = 3_600;

/// Returns the `SKILL.md` body with its YAML frontmatter stripped.
pub fn deck_skill_body() -> &'static str {
    DECK_SKILL_MD
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n").map(|(_, body)| body))
        .unwrap_or(DECK_SKILL_MD)
        .trim()
}

/// MCP `instructions` text: the deck skill body (essentials plus an index of detail topics),
/// embedded so clients that cannot read `skill://` resources still get the rules.
/// Details live in `references/` and are fetched with the `get_deck_guide` tool.
pub fn server_instructions() -> String {
    let body = deck_skill_body();
    format!(
        "rust-pptx local MCP server for ppt-master compatible SVG-to-PPTX workflows. \
         Follow the guide below before creating slides; fetch details with the `get_deck_guide` tool \
         (also served at `{DECK_SKILL_URI}` for clients that support it).\n\n{body}"
    )
}

/// Returns `(uri, markdown)` for a `get_deck_guide` topic.
pub fn get_deck_guide(topic: DeckGuideTopic) -> (&'static str, &'static str) {
    let uri = topic.uri();
    let content = if uri == DECK_SKILL_URI {
        deck_skill_body()
    } else {
        // Tests guarantee every topic maps to a bundled file.
        get_skill_file(uri).map_or("", |f| f.content)
    };
    (uri, content)
}

/// Looks up a bundled `skill://` file by URI.
pub fn get_skill_file(uri: &str) -> Option<&'static SkillFileAsset> {
    DECK_SKILL_FILES.iter().find(|f| f.uri == uri)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::validate_svg;

    #[test]
    fn server_instructions_embed_skill_body_without_frontmatter() {
        let text = server_instructions();
        assert!(!text.contains("name: rust-pptx-deck"), "frontmatter leaked");
        assert!(text.contains("# rust-pptx Deck Authoring Skill"));
        assert!(text.contains("flat_hierarchy"));
        assert!(text.contains("create_project"));
        assert!(text.contains(DECK_SKILL_URI));
        for required in [
            "upsert_slide",
            "preview_slide",
            "export_pptx",
            "get_deck_guide",
            "card_overload",
            "generic_font_only",
        ] {
            assert!(text.contains(required), "instructions missing `{required}`");
        }
    }

    #[test]
    fn server_instructions_fit_client_truncation_limit() {
        let chars = server_instructions().chars().count();
        assert!(
            chars <= SERVER_INSTRUCTIONS_MAX_CHARS,
            "server instructions are {chars} chars; keep them within {SERVER_INSTRUCTIONS_MAX_CHARS} \
             (Claude Code truncates at 4,096) by moving details into references/"
        );
    }

    #[test]
    fn every_guide_topic_resolves_and_is_indexed_in_skill_md() {
        let body = deck_skill_body();
        for topic in DeckGuideTopic::ALL {
            let (uri, content) = get_deck_guide(topic);
            let name = serde_json::to_value(topic).expect("serialize topic");
            let name = name.as_str().expect("topic name");
            assert!(!content.trim().is_empty(), "empty guide for {name}");
            if topic != DeckGuideTopic::Overview {
                assert!(
                    body.contains(&format!("`{name}`")),
                    "SKILL.md index does not mention `{name}`"
                );
                let rel = uri
                    .strip_prefix("skill://rust-pptx-deck/")
                    .expect("skill uri");
                assert_eq!(rel, format!("references/{name}.md"));
                assert!(body.contains(rel), "SKILL.md index does not mention {rel}");
                assert_eq!(get_skill_file(uri).expect("skill file").content, content);
            }
        }
    }

    #[test]
    fn every_reference_file_is_a_guide_topic() {
        for file in list_deck_skill_files() {
            if file.uri.contains("/references/") {
                assert!(
                    DeckGuideTopic::ALL.iter().any(|t| t.uri() == file.uri),
                    "{} has no get_deck_guide topic",
                    file.uri
                );
            }
        }
    }

    #[test]
    fn embedded_assets_are_non_empty_and_discoverable() {
        assert!(STRATEGIST_PROMPT.contains("Strategist"));
        assert!(EXECUTOR_PROMPT.contains("Executor"));
        assert!(SVG_CONTRACT.contains("viewBox"));

        let prompts = list_prompts();
        assert_eq!(prompts.len(), 2);
        assert_eq!(
            get_prompt("strategist").expect("strategist prompt").content,
            STRATEGIST_PROMPT
        );
        assert_eq!(
            get_prompt("executor").expect("executor prompt").content,
            EXECUTOR_PROMPT
        );
        assert!(get_prompt("unknown").is_none());

        let templates = list_templates();
        assert_eq!(templates.len(), 4);
        for tpl in templates {
            assert_eq!(
                get_template(tpl.name).expect("template by name").content,
                tpl.content
            );
            let report = validate_svg(tpl.content);
            assert!(
                report.valid,
                "template {} failed validation: {:?}",
                tpl.name, report.errors
            );
            assert!(
                report.warnings.is_empty(),
                "template {} emitted lint warnings: {:?}",
                tpl.name,
                report.warnings
            );
        }
    }
}
