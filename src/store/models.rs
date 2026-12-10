use std::str::FromStr;

use anyhow::{Result, bail};
use rmcp::schemars;
use serde::{Deserialize, Serialize};

/// Per-page pacing / information density cadence (`ppt-master` `page_rhythm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PageRhythm {
    /// Foundational page (cover, section divider, closing summary).
    Anchor,
    /// High-density analytical page (data tables, diagrams, multi-item breakdowns).
    Dense,
    /// High-whitespace breathing page (single focal point or key takeaway).
    Breathing,
}

impl PageRhythm {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Anchor => "anchor",
            Self::Dense => "dense",
            Self::Breathing => "breathing",
        }
    }
}

impl FromStr for PageRhythm {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "anchor" => Ok(Self::Anchor),
            "dense" => Ok(Self::Dense),
            "breathing" => Ok(Self::Breathing),
            other => bail!("unknown page_rhythm: {other} (expected anchor, dense, or breathing)"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationStatus {
    Unchecked,
    Valid,
    Invalid,
}

impl ValidationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unchecked => "unchecked",
            Self::Valid => "valid",
            Self::Invalid => "invalid",
        }
    }
}

impl FromStr for ValidationStatus {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "unchecked" => Ok(Self::Unchecked),
            "valid" => Ok(Self::Valid),
            "invalid" => Ok(Self::Invalid),
            other => bail!("unknown validation_status: {other}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KitSourceKind {
    Builtin,
    Pptx,
    Images,
    Manual,
}

impl KitSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::Pptx => "pptx",
            Self::Images => "images",
            Self::Manual => "manual",
        }
    }
}

impl FromStr for KitSourceKind {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "builtin" => Ok(Self::Builtin),
            "pptx" => Ok(Self::Pptx),
            "images" => Ok(Self::Images),
            "manual" => Ok(Self::Manual),
            other => bail!("unknown source_kind: {other} (expected pptx, images, or manual)"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayoutPageType {
    Cover,
    Toc,
    Section,
    Content,
    Ending,
}

impl LayoutPageType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Toc => "toc",
            Self::Section => "section",
            Self::Content => "content",
            Self::Ending => "ending",
        }
    }
}

impl FromStr for LayoutPageType {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "cover" => Ok(Self::Cover),
            "toc" => Ok(Self::Toc),
            "section" => Ok(Self::Section),
            "content" => Ok(Self::Content),
            "ending" => Ok(Self::Ending),
            other => {
                bail!("unknown page_type: {other} (expected cover, toc, section, content, ending)")
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BrandColors {
    pub bg: String,
    pub surface: String,
    pub primary: String,
    pub accent: String,
    pub text: String,
    pub muted: String,
    pub border: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark_bg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark_text: Option<String>,
}

impl BrandColors {
    /// Returns all normalized uppercase 6-digit hex palette colors (`#RRGGBB`).
    pub fn normalized_hex_palette(&self) -> Vec<String> {
        let mut out = Vec::new();
        for raw in [
            Some(self.bg.as_str()),
            Some(self.surface.as_str()),
            Some(self.primary.as_str()),
            Some(self.accent.as_str()),
            Some(self.text.as_str()),
            Some(self.muted.as_str()),
            Some(self.border.as_str()),
            self.dark_bg.as_deref(),
            self.dark_text.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            let trimmed = raw.trim();
            if trimmed.len() == 7 && trimmed.starts_with('#') {
                out.push(trimmed.to_ascii_uppercase());
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BrandTypography {
    pub heading_font: String,
    pub body_font: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mono_font: Option<String>,
    pub title_size: u32,
    pub heading_size: u32,
    pub body_size: u32,
    pub caption_size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BrandSpacing {
    pub margin_x: u32,
    pub margin_y: u32,
    pub gutter: u32,
    pub radius: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BrandTokens {
    pub colors: BrandColors,
    pub typography: BrandTypography,
    pub spacing: BrandSpacing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kit {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub source_kind: KitSourceKind,
    pub source_ref: Option<String>,
    pub is_builtin: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brand {
    pub id: String,
    pub kit_id: Option<String>,
    pub name: String,
    pub tokens: BrandTokens,
    pub guidelines: Option<String>,
    pub is_builtin: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutSlot {
    pub placeholder: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    pub id: String,
    pub kit_id: Option<String>,
    pub name: String,
    pub page_type: LayoutPageType,
    pub page_rhythm: Option<PageRhythm>,
    pub svg_content: String,
    pub is_builtin: bool,
    pub created_at: String,
}

#[derive(Debug, Clone)]
pub struct SaveKitInput {
    pub id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub source_kind: KitSourceKind,
    pub source_ref: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SaveBrandInput {
    pub id: Option<String>,
    pub kit_id: Option<String>,
    pub name: String,
    pub tokens: BrandTokens,
    pub guidelines: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SaveLayoutInput {
    pub id: Option<String>,
    pub kit_id: Option<String>,
    pub name: String,
    pub page_type: LayoutPageType,
    pub page_rhythm: Option<PageRhythm>,
    pub svg_content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub project_dir: Option<String>,
    pub canvas_format: String,
    pub design_spec: Option<String>,
    pub brand_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub canvas_format: String,
    pub project_dir: Option<String>,
    pub brand_id: Option<String>,
    pub updated_at: String,
    pub slide_count: usize,
    pub invalid_count: usize,
    pub export_count: usize,
    pub cover_svg: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CreateProjectInput {
    pub name: String,
    pub project_dir: Option<String>,
    pub canvas_format: String,
    pub design_spec: Option<String>,
    pub brand_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slide {
    pub id: String,
    pub project_id: String,
    pub page_index: i64,
    pub title: Option<String>,
    pub page_rhythm: Option<PageRhythm>,
    pub layout_id: Option<String>,
    pub current_revision_id: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlideRevision {
    pub id: String,
    pub slide_id: String,
    pub revision_no: i64,
    pub svg_content: String,
    pub speaker_notes: Option<String>,
    pub validation_status: ValidationStatus,
    pub validation_errors_json: Option<String>,
    pub change_summary: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlideWithRevision {
    pub slide: Slide,
    pub revision: SlideRevision,
}

#[derive(Debug, Clone)]
pub struct UpsertSlideInput {
    pub project_id: String,
    pub page_index: i64,
    pub title: Option<String>,
    pub page_rhythm: Option<PageRhythm>,
    pub layout_id: Option<String>,
    pub svg_content: String,
    pub speaker_notes: Option<String>,
    pub validation_status: ValidationStatus,
    pub validation_errors_json: Option<String>,
    pub change_summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportRecord {
    pub id: String,
    pub project_id: String,
    pub export_dir: String,
    pub output_path: String,
    pub slide_count: i64,
    pub revision_snapshot_json: String,
    pub exported_at: String,
}

#[derive(Debug, Clone)]
pub struct RecordExportInput {
    pub project_id: String,
    pub export_dir: String,
    pub output_path: String,
    pub slide_count: i64,
    pub revision_snapshot_json: String,
}
