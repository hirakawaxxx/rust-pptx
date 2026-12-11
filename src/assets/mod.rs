//! Embedded prompts and SVG contract documentation compiled directly into the binary.

pub mod design_kits;
pub mod icons;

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

/// MCP `instructions` text: the deck skill body, embedded so clients that cannot read
/// `skill://` resources (Skills over MCP is not widely implemented) still get the rules.
/// `SKILL.md` stays the single source of truth; the YAML frontmatter is stripped.
pub fn server_instructions() -> String {
    let body = DECK_SKILL_MD
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n").map(|(_, body)| body))
        .unwrap_or(DECK_SKILL_MD)
        .trim();
    format!(
        "rust-pptx local MCP server for ppt-master compatible SVG-to-PPTX workflows. \
         Follow the guide below before creating slides (also served at `{DECK_SKILL_URI}` for clients that support it).\n\n{body}"
    )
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
