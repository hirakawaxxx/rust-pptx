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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub project_dir: Option<String>,
    pub canvas_format: String,
    pub design_spec: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub canvas_format: String,
    pub project_dir: Option<String>,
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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slide {
    pub id: String,
    pub project_id: String,
    pub page_index: i64,
    pub title: Option<String>,
    pub page_rhythm: Option<PageRhythm>,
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
