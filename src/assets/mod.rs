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

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
