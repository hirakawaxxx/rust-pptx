//! Embedded prompts and SVG contract documentation compiled directly into the binary.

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::validate_svg;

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
