use std::str::FromStr;

use anyhow::{Result, bail};
use rmcp::schemars;
use serde::{Deserialize, Serialize};

/// Per-page text density level (1-5) that sets the page rhythm of a deck.
///
/// The level drives the Anti-Slop `text_wall` / `card_overload` thresholds, so a deck
/// can mix single-message pages with information-packed ones on purpose.
/// Serialized as the integer `1`..`5`. The legacy names `anchor`, `breathing` and
/// `dense` are still accepted on input (mapped to 1, 2 and 4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PageRhythm {
    /// 1: one message only (title, section divider, one line over a background image).
    Statement = 1,
    /// 2: one claim plus a few supporting lines (KPI hero, quote, agenda).
    Focus = 2,
    /// 3: a standard content page (claim + 3-5 points, one chart or diagram).
    #[default]
    Standard = 3,
    /// 4: an analytical page (comparison table, detailed chart with annotations, multi-column).
    Dense = 4,
    /// 5: no text limit (reference page, appendix, handout-style page).
    Free = 5,
}

/// Per-level Anti-Slop density limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DensityLimits {
    /// `text_wall` fires above this many CJK-equivalent chars (`None` = no limit).
    pub max_weighted_chars: Option<f64>,
    /// `rhythm_underfilled` fires below this many CJK-equivalent chars (`None` = no floor).
    pub min_weighted_chars: Option<f64>,
    /// `card_overload` fires at this many rounded cards (`None` = no limit).
    pub max_rounded_cards: Option<usize>,
    /// `card_overload` fires at this many same-size card rects (`None` = no limit).
    pub max_identical_cards: Option<usize>,
}

impl PageRhythm {
    pub const ALL: [Self; 5] = [
        Self::Statement,
        Self::Focus,
        Self::Standard,
        Self::Dense,
        Self::Free,
    ];

    pub fn level(self) -> u8 {
        self as u8
    }

    pub fn from_level(level: i64) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|r| i64::from(r.level()) == level)
    }

    /// Short English label (`statement`, `focus`, `standard`, `dense`, `free`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Statement => "statement",
            Self::Focus => "focus",
            Self::Standard => "standard",
            Self::Dense => "dense",
            Self::Free => "free",
        }
    }

    /// Anti-Slop limits for this level. Weighted chars count CJK as 1 and ASCII as 0.5.
    pub fn limits(self) -> DensityLimits {
        let (max_chars, min_chars, rounded, identical) = match self {
            Self::Statement => (Some(80.0), None, Some(2), Some(2)),
            Self::Focus => (Some(160.0), None, Some(3), Some(3)),
            Self::Standard => (Some(300.0), None, Some(4), Some(3)),
            Self::Dense => (Some(550.0), Some(200.0), Some(6), Some(5)),
            Self::Free => (None, Some(300.0), None, None),
        };
        DensityLimits {
            max_weighted_chars: max_chars,
            min_weighted_chars: min_chars,
            max_rounded_cards: rounded,
            max_identical_cards: identical,
        }
    }
}

impl std::fmt::Display for PageRhythm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.level())
    }
}

impl FromStr for PageRhythm {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        let s = s.trim();
        if let Ok(level) = s.parse::<i64>() {
            return Self::from_level(level)
                .ok_or_else(|| anyhow::anyhow!("page_rhythm must be 1-5, got {level}"));
        }
        match s.to_ascii_lowercase().as_str() {
            "statement" | "anchor" => Ok(Self::Statement),
            "focus" | "breathing" => Ok(Self::Focus),
            "standard" => Ok(Self::Standard),
            "dense" => Ok(Self::Dense),
            "free" => Ok(Self::Free),
            other => bail!("unknown page_rhythm: {other} (expected a level 1-5)"),
        }
    }
}

impl Serialize for PageRhythm {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_u8(self.level())
    }
}

impl<'de> Deserialize<'de> for PageRhythm {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Int(i64),
            Float(f64),
            Str(String),
        }
        let parsed = match Raw::deserialize(deserializer)? {
            Raw::Int(n) => PageRhythm::from_level(n)
                .ok_or_else(|| anyhow::anyhow!("page_rhythm must be 1-5, got {n}")),
            Raw::Float(f) if f.fract() == 0.0 => PageRhythm::from_level(f as i64)
                .ok_or_else(|| anyhow::anyhow!("page_rhythm must be 1-5, got {f}")),
            Raw::Float(f) => Err(anyhow::anyhow!(
                "page_rhythm must be an integer 1-5, got {f}"
            )),
            Raw::Str(s) => PageRhythm::from_str(&s),
        };
        parsed.map_err(serde::de::Error::custom)
    }
}

impl schemars::JsonSchema for PageRhythm {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "PageRhythm".into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "integer",
            "minimum": 1,
            "maximum": 5,
            "description": "Page text-density level: 1 = one message only (title, section divider, one line over an image; <=80 chars), 2 = one claim + a few lines (<=160), 3 = standard content page (<=300), 4 = analytical/dense page (<=550), 5 = no text limit (reference/appendix). Chars are CJK-equivalent (ASCII counts 0.5)."
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_rhythm_serializes_as_level_and_accepts_legacy_names() {
        assert_eq!(
            serde_json::to_value(PageRhythm::Dense).unwrap(),
            serde_json::json!(4)
        );
        for (raw, want) in [
            (serde_json::json!(1), PageRhythm::Statement),
            (serde_json::json!(5), PageRhythm::Free),
            (serde_json::json!("3"), PageRhythm::Standard),
            (serde_json::json!("anchor"), PageRhythm::Statement),
            (serde_json::json!("breathing"), PageRhythm::Focus),
            (serde_json::json!("dense"), PageRhythm::Dense),
        ] {
            assert_eq!(serde_json::from_value::<PageRhythm>(raw).unwrap(), want);
        }
        for bad in [
            serde_json::json!(0),
            serde_json::json!(6),
            serde_json::json!(2.5),
            serde_json::json!("loud"),
        ] {
            assert!(serde_json::from_value::<PageRhythm>(bad).is_err());
        }
    }

    #[test]
    fn page_rhythm_limits_grow_with_level() {
        let maxes: Vec<f64> = PageRhythm::ALL
            .iter()
            .map(|r| r.limits().max_weighted_chars.unwrap_or(f64::INFINITY))
            .collect();
        assert!(maxes.windows(2).all(|w| w[0] < w[1]), "{maxes:?}");
        assert_eq!(PageRhythm::default(), PageRhythm::Standard);
    }
}
