use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use axum::{Router, routing::get};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use resvg::usvg::fontdb;
use rmcp::{
    ErrorData as McpError, Json, RoleServer, ServerHandler,
    handler::server::wrapper::Parameters,
    model::{
        CallToolResult, ContentBlock, GetPromptRequestParams, GetPromptResponse, GetPromptResult,
        GetSkillRequestParams, GetSkillResult, Implementation, ListPromptsResult,
        ListResourceTemplatesResult, ListResourcesResult, ListSkillsResult, PaginatedRequestParams,
        Prompt, PromptMessage, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult,
        Resource, ResourceContents, ResourceTemplate, Role, ServerCapabilities, ServerConfig,
        Skill, SkillFrontmatter, SkillResource, SkillResources,
    },
    schemars,
    service::RequestContext,
    tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::net::TcpListener;

use crate::assets::{self, DeckGuideTopic};
use crate::pptx::import_kit::import_pptx_kit_from_path;
use crate::store::{
    Brand, BrandTokens, CreateProjectInput, ExportRecord, Kit, KitSourceKind, Layout,
    LayoutPageType, LayoutSlot, PageRhythm, Project, SaveBrandInput, SaveKitInput, SaveLayoutInput,
    Slide, SlideRevision, SlideWithRevision, Store, UpsertSlideInput, extract_layout_slots,
};
use crate::svg::{
    ValidationReport, load_system_fontdb, render_svg_to_png, validate_svg, validate_svg_with_rhythm,
};

const ALLOWED_LOCAL_ORIGINS: [&str; 2] = ["http://127.0.0.1:*", "http://localhost:*"];
pub const RESOURCE_SVG_CONTRACT_URI: &str = "rust-pptx://docs/svg-contract";
pub const RESOURCE_PROJECT_STATUS_TEMPLATE: &str = "rust-pptx://projects/{project_id}/status";
pub const RESOURCE_TEMPLATE_URI_TEMPLATE: &str = "rust-pptx://templates/{name}";

/// Shared application state held across concurrent MCP sessions.
pub struct AppState {
    pub store: Mutex<Store>,
    pub fontdb: Arc<fontdb::Database>,
}

impl AppState {
    pub fn new(store: Store, fontdb: Arc<fontdb::Database>) -> Self {
        Self {
            store: Mutex::new(store),
            fontdb,
        }
    }

    /// Opens the store at `db_path` (or the default path) with the system fonts loaded.
    pub fn open(db_path: Option<&Path>) -> Result<Self> {
        Ok(Self::new(
            Store::open_or_default(db_path)?,
            load_system_fontdb(),
        ))
    }

    pub fn in_memory_for_tests() -> Result<Self> {
        Ok(Self::new(
            Store::open_in_memory()?,
            Arc::new(fontdb::Database::new()),
        ))
    }
}

#[derive(Clone)]
pub struct RustPptxServer {
    state: Arc<AppState>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PingParams {
    /// Optional message to echo back.
    pub message: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema, PartialEq, Eq)]
pub struct PingResponse {
    pub status: String,
    pub reply: String,
    pub server: String,
    pub version: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CreateProjectParams {
    /// Project name or presentation title.
    pub name: String,
    /// Optional local working directory path.
    pub project_dir: Option<String>,
    /// Slide aspect ratio / canvas format (default: "16:9").
    pub canvas_format: Option<String>,
    /// Optional design specification markdown produced by Strategist.
    pub design_spec: Option<String>,
    /// Optional reusable Brand ID (e.g. `builtin:editorial-light` or a saved brand UUID).
    #[serde(default)]
    pub brand_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CreateProjectResponse {
    pub project_id: String,
    pub name: String,
    pub canvas_format: String,
    pub project_dir: Option<String>,
    pub brand_id: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub canvas_format: String,
    pub project_dir: Option<String>,
    pub brand_id: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListProjectsResponse {
    pub projects: Vec<ProjectSummary>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct UpsertSlideParams {
    /// Target project ID.
    pub project_id: String,
    /// 1-based page index.
    pub page_index: i64,
    /// Optional slide title.
    pub title: Option<String>,
    /// Optional text-density level 1-5 (1 = one message only, 5 = no text limit).
    /// Omitted: keeps the page's stored level, else the layout's recommended level, else 3.
    /// Scales the Anti-Slop text_wall / card_overload limits for this page.
    #[serde(default)]
    pub page_rhythm: Option<PageRhythm>,
    /// Optional wireframe Layout ID referenced for this slide (e.g. `builtin:content-kpi-hero`).
    #[serde(default)]
    pub layout_id: Option<String>,
    /// SVG XML content for the slide.
    pub svg_content: String,
    /// Optional speaker notes text.
    pub speaker_notes: Option<String>,
    /// Optional summary of changes for this revision.
    pub change_summary: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UpsertSlideResponse {
    pub slide_id: String,
    pub project_id: String,
    pub page_index: i64,
    pub title: Option<String>,
    pub page_rhythm: Option<PageRhythm>,
    pub layout_id: Option<String>,
    pub revision_id: String,
    pub revision_no: i64,
    pub valid: bool,
    pub validation_status: String,
    pub validation_errors: Vec<String>,
    pub validation_warnings: Vec<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetSlideParams {
    /// Target project ID.
    pub project_id: String,
    /// 1-based page index.
    pub page_index: i64,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GetSlideResponse {
    pub slide_id: String,
    pub project_id: String,
    pub page_index: i64,
    pub title: Option<String>,
    pub page_rhythm: Option<PageRhythm>,
    pub layout_id: Option<String>,
    pub revision_id: String,
    pub revision_no: i64,
    pub svg_content: String,
    pub speaker_notes: Option<String>,
    pub validation_status: String,
    pub validation_errors_json: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PreviewSlideParams {
    /// Target project ID.
    pub project_id: String,
    /// 1-based page index.
    pub page_index: i64,
    /// Optional scale factor (default: 0.5 for compact visual review).
    pub scale: Option<f32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ExportPptxParams {
    /// Target project ID.
    pub project_id: String,
    /// Destination file path for the generated `.pptx` file.
    pub output_path: String,
    /// When true, replaces `<g data-pptx-replace-with="chart">` markers with editable native PowerPoint charts.
    #[serde(default)]
    pub native_charts: bool,
    /// Optional existing `.pptx` template/deck path to append project slides onto (roundtrip mode).
    #[serde(default)]
    pub base_pptx_path: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ExportPptxResponse {
    pub export_id: String,
    pub project_id: String,
    pub output_path: String,
    pub slide_count: i64,
    pub exported_at: String,
}

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DesignAssetKind {
    #[default]
    Kit,
    Brand,
    Layout,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListDesignAssetsParams {
    /// Optional asset kind filter (`kit`, `brand`, or `layout`). Omit to list all kinds.
    #[serde(default)]
    pub kind: Option<DesignAssetKind>,
    /// Optional Kit ID to filter brands and layouts belonging to that kit.
    #[serde(default)]
    pub kit_id: Option<String>,
    /// Optional page type filter for layouts (`cover`, `toc`, `section`, `content`, `ending`).
    #[serde(default)]
    pub page_type: Option<LayoutPageType>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct KitSummaryItem {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub source_kind: KitSourceKind,
    pub source_ref: Option<String>,
    pub is_builtin: bool,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BrandSummaryItem {
    pub id: String,
    pub kit_id: Option<String>,
    pub name: String,
    pub primary_color: String,
    pub accent_color: String,
    pub bg_color: String,
    pub is_builtin: bool,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LayoutSummaryItem {
    pub id: String,
    pub kit_id: Option<String>,
    pub name: String,
    pub page_type: LayoutPageType,
    pub page_rhythm: Option<PageRhythm>,
    pub is_builtin: bool,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ListDesignAssetsResponse {
    pub kits: Vec<KitSummaryItem>,
    pub brands: Vec<BrandSummaryItem>,
    pub layouts: Vec<LayoutSummaryItem>,
}

impl From<Kit> for KitSummaryItem {
    fn from(k: Kit) -> Self {
        Self {
            id: k.id,
            name: k.name,
            description: k.description,
            source_kind: k.source_kind,
            source_ref: k.source_ref,
            is_builtin: k.is_builtin,
        }
    }
}

impl From<Brand> for BrandSummaryItem {
    fn from(b: Brand) -> Self {
        Self {
            id: b.id,
            kit_id: b.kit_id,
            name: b.name,
            primary_color: b.tokens.colors.primary,
            accent_color: b.tokens.colors.accent,
            bg_color: b.tokens.colors.bg,
            is_builtin: b.is_builtin,
        }
    }
}

impl From<Layout> for LayoutSummaryItem {
    fn from(l: Layout) -> Self {
        Self {
            id: l.id,
            kit_id: l.kit_id,
            name: l.name,
            page_type: l.page_type,
            page_rhythm: l.page_rhythm,
            is_builtin: l.is_builtin,
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetDesignAssetParams {
    /// Asset kind (`kit`, `brand`, or `layout`).
    pub kind: DesignAssetKind,
    /// Asset ID (e.g. `builtin:editorial-light`, `builtin:content-kpi-hero`, or UUID).
    pub id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetDeckGuideParams {
    /// Guide topic to fetch, e.g. `overview`, `anti-slop`, `native-charts`, `native-tables`.
    pub topic: DeckGuideTopic,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LayoutSlotDto {
    pub placeholder: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl From<LayoutSlot> for LayoutSlotDto {
    fn from(s: LayoutSlot) -> Self {
        Self {
            placeholder: s.placeholder,
            x: s.x,
            y: s.y,
            width: s.width,
            height: s.height,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GetDesignAssetResponse {
    pub kind: DesignAssetKind,
    pub id: String,
    pub name: String,
    pub is_builtin: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kit_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_kind: Option<KitSourceKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<BrandTokens>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guidelines: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_type: Option<LayoutPageType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_rhythm: Option<PageRhythm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub svg_content: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<LayoutSlotDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub brands: Vec<BrandSummaryItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layouts: Vec<LayoutSummaryItem>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SaveDesignAssetParams {
    /// Asset kind (`kit`, `brand`, or `layout`).
    pub kind: DesignAssetKind,
    /// Optional existing user asset ID to update (omit to create new; `builtin:*` IDs are rejected).
    #[serde(default)]
    pub id: Option<String>,
    /// Display name for the asset.
    pub name: String,
    /// Optional Kit ID to attach a brand or layout to.
    #[serde(default)]
    pub kit_id: Option<String>,
    /// Kit description (for `kind = "kit"`).
    #[serde(default)]
    pub description: Option<String>,
    /// Kit source kind (`pptx`, `images`, or `manual`; default `manual` for `kind = "kit"`).
    #[serde(default)]
    pub source_kind: Option<KitSourceKind>,
    /// Optional source file/folder reference (for `kind = "kit"`).
    #[serde(default)]
    pub source_ref: Option<String>,
    /// Structured Brand tokens (required when `kind = "brand"`).
    #[serde(default)]
    pub tokens: Option<BrandTokens>,
    /// Short aesthetic guidelines / anti-slop rules (for `kind = "brand"`).
    #[serde(default)]
    pub guidelines: Option<String>,
    /// Layout page type (`cover`, `toc`, `section`, `content`, `ending`; required when `kind = "layout"`).
    #[serde(default)]
    pub page_type: Option<LayoutPageType>,
    /// Optional recommended `page_rhythm` level 1-5 (for `kind = "layout"`).
    #[serde(default)]
    pub page_rhythm: Option<PageRhythm>,
    /// Colorless wireframe SVG with `data-pptx-bounds` slots (required when `kind = "layout"`).
    #[serde(default)]
    pub svg_content: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SaveDesignAssetResponse {
    pub kind: DesignAssetKind,
    pub id: String,
    pub name: String,
    pub kit_id: Option<String>,
    pub slot_count: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ImportPptxKitParams {
    /// Local path to an existing `.pptx` file to extract Brand + wireframe Layouts from.
    pub pptx_path: String,
    /// Display name for the created Design Kit.
    pub name: String,
    /// Maximum number of slide layouts to extract (default: 10, max: 30).
    #[serde(default)]
    pub max_layouts: Option<usize>,
}

#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ImportPptxKitResponse {
    pub kit_id: String,
    pub brand_id: String,
    pub layout_ids: Vec<String>,
    pub layout_count: usize,
}

fn lock_store(state: &AppState) -> Result<std::sync::MutexGuard<'_, Store>, McpError> {
    state
        .store
        .lock()
        .map_err(|_| McpError::internal_error("failed to acquire database lock", None))
}

fn internal(err: impl std::fmt::Display) -> McpError {
    McpError::internal_error(err.to_string(), None)
}

fn invalid(err: impl std::fmt::Display) -> McpError {
    McpError::invalid_params(err.to_string(), None)
}

fn tool_error(message: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message.into())])
}

#[tool_router]
impl RustPptxServer {
    pub fn new(state: Arc<AppState>) -> Self {
        Self { state }
    }

    #[tool(
        name = "ping",
        description = "Connectivity check tool that echoes an optional message."
    )]
    fn ping(&self, Parameters(params): Parameters<PingParams>) -> Json<PingResponse> {
        let reply = match params.message {
            Some(msg) if !msg.is_empty() => format!("pong: {msg}"),
            _ => "pong".to_string(),
        };

        Json(PingResponse {
            status: "ok".to_string(),
            reply,
            server: env!("CARGO_PKG_NAME").to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        })
    }

    #[tool(
        name = "get_deck_guide",
        description = "Return a section of the rust-pptx deck authoring guide as Markdown. Read `overview` before creating slides if the server instructions were not shown to you; read `anti-slop` when upsert_slide returns validation_warnings; read `native-charts`, `native-tables`, `icons-and-images`, `diagrams`, `page-rhythm`, or `pptx-roundtrip` before using that feature."
    )]
    fn get_deck_guide(
        &self,
        Parameters(params): Parameters<GetDeckGuideParams>,
    ) -> Result<CallToolResult, McpError> {
        let (uri, content) = assets::get_deck_guide(params.topic);
        Ok(CallToolResult::success(vec![ContentBlock::text(format!(
            "<!-- {uri} -->\n{content}"
        ))]))
    }

    #[tool(
        name = "create_project",
        description = "Create a new presentation project in the local SQLite store and return its project_id."
    )]
    fn create_project(
        &self,
        Parameters(params): Parameters<CreateProjectParams>,
    ) -> Result<Json<CreateProjectResponse>, McpError> {
        let store = lock_store(&self.state)?;
        if let Some(ref brand_id) = params.brand_id
            && store.get_brand(brand_id).map_err(internal)?.is_none()
        {
            return Err(McpError::invalid_params(
                format!("brand not found: {brand_id}"),
                None,
            ));
        }
        let project: Project = store
            .create_project(CreateProjectInput {
                name: params.name,
                project_dir: params.project_dir,
                canvas_format: params.canvas_format.unwrap_or_else(|| "16:9".to_string()),
                design_spec: params.design_spec,
                brand_id: params.brand_id,
            })
            .map_err(invalid)?;

        Ok(Json(CreateProjectResponse {
            project_id: project.id,
            name: project.name,
            canvas_format: project.canvas_format,
            project_dir: project.project_dir,
            brand_id: project.brand_id,
            created_at: project.created_at,
        }))
    }

    #[tool(
        name = "list_projects",
        description = "List presentation projects stored in the local SQLite database."
    )]
    fn list_projects(&self) -> Result<Json<ListProjectsResponse>, McpError> {
        let store = lock_store(&self.state)?;
        let projects = store.list_projects().map_err(internal)?;

        Ok(Json(ListProjectsResponse {
            projects: projects
                .into_iter()
                .map(|p| ProjectSummary {
                    id: p.id,
                    name: p.name,
                    canvas_format: p.canvas_format,
                    project_dir: p.project_dir,
                    brand_id: p.brand_id,
                    updated_at: p.updated_at,
                })
                .collect(),
        }))
    }

    #[tool(
        name = "upsert_slide",
        description = "Save or update a slide SVG and speaker notes for a project page, appending a new revision and returning SVG contract validation results."
    )]
    fn upsert_slide(
        &self,
        Parameters(params): Parameters<UpsertSlideParams>,
    ) -> Result<Json<UpsertSlideResponse>, McpError> {
        let mut store = lock_store(&self.state)?;
        let layout = match params.layout_id {
            Some(ref layout_id) => Some(
                store
                    .get_layout(layout_id)
                    .map_err(internal)?
                    .ok_or_else(|| {
                        McpError::invalid_params(format!("layout not found: {layout_id}"), None)
                    })?,
            ),
            None => None,
        };
        // Effective level: explicit > stored on this page > layout's recommendation > 3.
        let page_rhythm = match params.page_rhythm {
            Some(r) => Some(r),
            None => store
                .get_slide(&params.project_id, params.page_index)
                .map_err(internal)?
                .and_then(|s| s.slide.page_rhythm)
                .or_else(|| layout.as_ref().and_then(|l| l.page_rhythm)),
        };
        let report: ValidationReport = validate_svg_with_rhythm(&params.svg_content, page_rhythm);
        let validation_status = report.status();
        let validation_errors_json = report.errors_json().map_err(internal)?;

        let SlideWithRevision { slide, revision } = store
            .upsert_slide(UpsertSlideInput {
                project_id: params.project_id,
                page_index: params.page_index,
                title: params.title,
                page_rhythm,
                layout_id: params.layout_id,
                svg_content: params.svg_content,
                speaker_notes: params.speaker_notes,
                validation_status,
                validation_errors_json,
                change_summary: params.change_summary,
            })
            .map_err(invalid)?;

        let error_messages = report.errors.iter().map(ToString::to_string).collect();
        let mut warning_messages: Vec<String> =
            report.warnings.iter().map(ToString::to_string).collect();

        if let Ok(all_slides) = store.list_slides(&slide.project_id) {
            let is_dense = |s: &Slide| s.page_rhythm.is_some_and(|r| r >= PageRhythm::Dense);
            let is_light = |s: &Slide| s.page_rhythm.is_some_and(|r| r <= PageRhythm::Focus);
            if is_dense(&slide) && has_consecutive_run(&all_slides, slide.page_index, 3, is_dense) {
                warning_messages.push(
                    "[consecutive_dense_slides] 3 or more consecutive slides at page_rhythm 4-5; insert a level 1-2 page (one message) to let the audience breathe".to_string(),
                );
            }
            if is_light(&slide) && has_consecutive_run(&all_slides, slide.page_index, 4, is_light) {
                warning_messages.push(
                    "[consecutive_light_slides] 4 or more consecutive slides at page_rhythm 1-2; the deck may feel thin, so put the evidence on a level 3-4 page".to_string(),
                );
            }
            if let Some(ref lid) = slide.layout_id
                && has_consecutive_run(&all_slides, slide.page_index, 3, |s| {
                    s.layout_id.as_deref() == Some(lid.as_str())
                })
            {
                warning_messages.push(format!(
                    "[consecutive_same_layout] 3 or more consecutive slides reuse layout '{lid}'; vary page structure to avoid monotony"
                ));
            }
        }

        if let Ok(Some(project)) = store.get_project(&slide.project_id)
            && let Some(ref brand_id) = project.brand_id
            && let Ok(Some(brand)) = store.get_brand(brand_id)
        {
            let drift = count_off_palette_hex_colors(
                &revision.svg_content,
                &brand.tokens.colors.normalized_hex_palette(),
            );
            if drift >= 3 {
                warning_messages.push(format!(
                    "[brand_palette_drift] found {drift} hex colors outside brand '{}' palette; stick to brand tokens for visual cohesion",
                    brand.name
                ));
            }
        }

        Ok(Json(UpsertSlideResponse {
            slide_id: slide.id,
            project_id: slide.project_id,
            page_index: slide.page_index,
            title: slide.title,
            page_rhythm: slide.page_rhythm,
            layout_id: slide.layout_id,
            revision_id: revision.id,
            revision_no: revision.revision_no,
            valid: report.valid,
            validation_status: revision.validation_status.as_str().to_string(),
            validation_errors: error_messages,
            validation_warnings: warning_messages,
        }))
    }

    #[tool(
        name = "get_slide",
        description = "Fetch the current active SVG and metadata for a slide by project_id and page_index."
    )]
    fn get_slide(
        &self,
        Parameters(params): Parameters<GetSlideParams>,
    ) -> Result<Json<GetSlideResponse>, McpError> {
        let store = lock_store(&self.state)?;
        let Some(SlideWithRevision { slide, revision }) = store
            .get_slide(&params.project_id, params.page_index)
            .map_err(internal)?
        else {
            return Err(McpError::invalid_params(
                format!(
                    "slide not found: project_id={}, page_index={}",
                    params.project_id, params.page_index
                ),
                None,
            ));
        };

        Ok(Json(build_get_slide_response(slide, revision)))
    }

    #[tool(
        name = "preview_slide",
        description = "Render a stored slide SVG into a PNG image using resvg for visual inspection."
    )]
    async fn preview_slide(
        &self,
        Parameters(params): Parameters<PreviewSlideParams>,
    ) -> Result<CallToolResult, McpError> {
        let state = Arc::clone(&self.state);
        let project_id = params.project_id;
        let page_index = params.page_index;
        let scale = params.scale.unwrap_or(0.5);

        let rendered = tokio::task::spawn_blocking(move || {
            let found = lock_store(&state)?
                .slide_svg_and_project_dir(&project_id, page_index)
                .map_err(internal)?;
            let Some((svg_content, project_dir)) = found else {
                return Ok(Err(format!(
                    "slide not found: project_id={project_id}, page_index={page_index}"
                )));
            };

            Ok::<_, McpError>(
                render_svg_to_png(
                    &svg_content,
                    scale,
                    Arc::clone(&state.fontdb),
                    project_dir.as_deref().map(Path::new),
                )
                .map_err(|err| format!("failed to render PNG preview: {err}")),
            )
        })
        .await
        .map_err(|e| McpError::internal_error(format!("preview task failed: {e}"), None))??;

        let rendered = match rendered {
            Ok(png) => png,
            Err(msg) => return Ok(tool_error(msg)),
        };

        let b64 = BASE64_STANDARD.encode(&rendered.bytes);
        Ok(CallToolResult::success(vec![
            ContentBlock::text(format!(
                "Rendered slide {} ({}x{} px, {} bytes)",
                page_index,
                rendered.width,
                rendered.height,
                rendered.bytes.len()
            )),
            ContentBlock::image(b64, "image/png"),
        ]))
    }

    #[tool(
        name = "export_pptx",
        description = "Convert all stored slides of a project into a native DrawingML PPTX file and record export history."
    )]
    async fn export_pptx(
        &self,
        Parameters(params): Parameters<ExportPptxParams>,
    ) -> Result<Json<ExportPptxResponse>, McpError> {
        let state = Arc::clone(&self.state);
        let record: ExportRecord = tokio::task::spawn_blocking(move || {
            let store = lock_store(&state)?;
            crate::pptx::export_project_to_file(
                &store,
                &params.project_id,
                &params.output_path,
                params.native_charts,
                params.base_pptx_path.as_deref(),
            )
            .map_err(|e| McpError::invalid_params(format!("PPTX export failed: {e}"), None))
        })
        .await
        .map_err(|e| McpError::internal_error(format!("export task failed: {e}"), None))??;

        Ok(Json(ExportPptxResponse {
            export_id: record.id,
            project_id: record.project_id,
            output_path: record.output_path,
            slide_count: record.slide_count,
            exported_at: record.exported_at,
        }))
    }

    #[tool(
        name = "list_design_assets",
        description = "List built-in and saved Design Kits, Brands (color/typography tokens), and colorless wireframe Layouts."
    )]
    fn list_design_assets(
        &self,
        Parameters(params): Parameters<ListDesignAssetsParams>,
    ) -> Result<Json<ListDesignAssetsResponse>, McpError> {
        let store = lock_store(&self.state)?;
        let kits = if matches!(params.kind, None | Some(DesignAssetKind::Kit)) {
            store
                .list_kits()
                .map_err(internal)?
                .into_iter()
                .map(KitSummaryItem::from)
                .collect()
        } else {
            Vec::new()
        };

        let brands = if matches!(params.kind, None | Some(DesignAssetKind::Brand)) {
            store
                .list_brands(params.kit_id.as_deref())
                .map_err(internal)?
                .into_iter()
                .map(BrandSummaryItem::from)
                .collect()
        } else {
            Vec::new()
        };

        let layouts = if matches!(params.kind, None | Some(DesignAssetKind::Layout)) {
            store
                .list_layouts(params.kit_id.as_deref(), params.page_type)
                .map_err(internal)?
                .into_iter()
                .map(LayoutSummaryItem::from)
                .collect()
        } else {
            Vec::new()
        };

        Ok(Json(ListDesignAssetsResponse {
            kits,
            brands,
            layouts,
        }))
    }

    #[tool(
        name = "get_design_asset",
        description = "Fetch full details of a Kit (including child brands/layouts), Brand (tokens + guidelines), or Layout (wireframe SVG + data-pptx-bounds slots)."
    )]
    fn get_design_asset(
        &self,
        Parameters(params): Parameters<GetDesignAssetParams>,
    ) -> Result<Json<GetDesignAssetResponse>, McpError> {
        let store = lock_store(&self.state)?;
        match params.kind {
            DesignAssetKind::Kit => {
                let kit = store
                    .get_kit(&params.id)
                    .map_err(internal)?
                    .ok_or_else(|| {
                        McpError::invalid_params(format!("kit not found: {}", params.id), None)
                    })?;
                let brands = store
                    .list_brands(Some(&kit.id))
                    .map_err(internal)?
                    .into_iter()
                    .map(BrandSummaryItem::from)
                    .collect();
                let layouts = store
                    .list_layouts(Some(&kit.id), None)
                    .map_err(internal)?
                    .into_iter()
                    .map(LayoutSummaryItem::from)
                    .collect();
                Ok(Json(GetDesignAssetResponse {
                    kind: DesignAssetKind::Kit,
                    id: kit.id,
                    name: kit.name,
                    is_builtin: kit.is_builtin,
                    description: kit.description,
                    source_kind: Some(kit.source_kind),
                    source_ref: kit.source_ref,
                    brands,
                    layouts,
                    ..Default::default()
                }))
            }
            DesignAssetKind::Brand => {
                let brand = store
                    .get_brand(&params.id)
                    .map_err(internal)?
                    .ok_or_else(|| {
                        McpError::invalid_params(format!("brand not found: {}", params.id), None)
                    })?;
                Ok(Json(GetDesignAssetResponse {
                    kind: DesignAssetKind::Brand,
                    id: brand.id,
                    name: brand.name,
                    is_builtin: brand.is_builtin,
                    kit_id: brand.kit_id,
                    tokens: Some(brand.tokens),
                    guidelines: brand.guidelines,
                    ..Default::default()
                }))
            }
            DesignAssetKind::Layout => {
                let layout = store
                    .get_layout(&params.id)
                    .map_err(internal)?
                    .ok_or_else(|| {
                        McpError::invalid_params(format!("layout not found: {}", params.id), None)
                    })?;
                let slots = extract_layout_slots(&layout.svg_content)
                    .into_iter()
                    .map(LayoutSlotDto::from)
                    .collect();
                Ok(Json(GetDesignAssetResponse {
                    kind: DesignAssetKind::Layout,
                    id: layout.id,
                    name: layout.name,
                    is_builtin: layout.is_builtin,
                    kit_id: layout.kit_id,
                    page_type: Some(layout.page_type),
                    page_rhythm: layout.page_rhythm,
                    svg_content: Some(layout.svg_content),
                    slots,
                    ..Default::default()
                }))
            }
        }
    }

    #[tool(
        name = "save_design_asset",
        description = "Create or update a user-defined Design Kit, Brand, or wireframe Layout in local SQLite (built-in assets are read-only)."
    )]
    fn save_design_asset(
        &self,
        Parameters(params): Parameters<SaveDesignAssetParams>,
    ) -> Result<Json<SaveDesignAssetResponse>, McpError> {
        let store = lock_store(&self.state)?;
        match params.kind {
            DesignAssetKind::Kit => {
                let kit = store
                    .save_kit(SaveKitInput {
                        id: params.id,
                        name: params.name,
                        description: params.description,
                        source_kind: params.source_kind.unwrap_or(KitSourceKind::Manual),
                        source_ref: params.source_ref,
                    })
                    .map_err(invalid)?;
                Ok(Json(SaveDesignAssetResponse {
                    kind: DesignAssetKind::Kit,
                    id: kit.id,
                    name: kit.name,
                    kit_id: None,
                    slot_count: None,
                }))
            }
            DesignAssetKind::Brand => {
                let tokens = params.tokens.ok_or_else(|| {
                    McpError::invalid_params("tokens is required when kind=brand", None)
                })?;
                let brand = store
                    .save_brand(SaveBrandInput {
                        id: params.id,
                        kit_id: params.kit_id,
                        name: params.name,
                        tokens,
                        guidelines: params.guidelines,
                    })
                    .map_err(invalid)?;
                Ok(Json(SaveDesignAssetResponse {
                    kind: DesignAssetKind::Brand,
                    id: brand.id,
                    name: brand.name,
                    kit_id: brand.kit_id,
                    slot_count: None,
                }))
            }
            DesignAssetKind::Layout => {
                let page_type = params.page_type.ok_or_else(|| {
                    McpError::invalid_params("page_type is required when kind=layout", None)
                })?;
                let svg_content = params.svg_content.ok_or_else(|| {
                    McpError::invalid_params("svg_content is required when kind=layout", None)
                })?;
                let report = validate_svg(&svg_content);
                if !report.valid {
                    let msg = report
                        .errors
                        .into_iter()
                        .map(|e| e.to_string())
                        .collect::<Vec<_>>()
                        .join("; ");
                    return Err(McpError::invalid_params(
                        format!("layout svg_content failed validation: {msg}"),
                        None,
                    ));
                }
                let slot_count = extract_layout_slots(&svg_content).len();
                let layout = store
                    .save_layout(SaveLayoutInput {
                        id: params.id,
                        kit_id: params.kit_id,
                        name: params.name,
                        page_type,
                        page_rhythm: params.page_rhythm,
                        svg_content,
                    })
                    .map_err(invalid)?;
                Ok(Json(SaveDesignAssetResponse {
                    kind: DesignAssetKind::Layout,
                    id: layout.id,
                    name: layout.name,
                    kit_id: layout.kit_id,
                    slot_count: Some(slot_count),
                }))
            }
        }
    }

    #[tool(
        name = "import_pptx_kit",
        description = "Extract a reusable Design Kit (1 Brand from theme1.xml + N colorless wireframe Layouts from slide bounding boxes) from an existing local .pptx file."
    )]
    async fn import_pptx_kit(
        &self,
        Parameters(params): Parameters<ImportPptxKitParams>,
    ) -> Result<Json<ImportPptxKitResponse>, McpError> {
        let state = Arc::clone(&self.state);
        let imported = tokio::task::spawn_blocking(move || {
            let store = lock_store(&state)?;
            import_pptx_kit_from_path(
                &store,
                Path::new(&params.pptx_path),
                &params.name,
                params.max_layouts.unwrap_or(10),
            )
            .map_err(|e| McpError::invalid_params(format!("PPTX kit import failed: {e}"), None))
        })
        .await
        .map_err(|e| McpError::internal_error(format!("import task failed: {e}"), None))??;

        let layout_ids: Vec<String> = imported.layouts.into_iter().map(|l| l.id).collect();
        let layout_count = layout_ids.len();
        Ok(Json(ImportPptxKitResponse {
            kit_id: imported.kit.id,
            brand_id: imported.brand.id,
            layout_ids,
            layout_count,
        }))
    }
}

/// True when `target_page` sits in a run of 3+ contiguous pages that all match `pred`.
/// True when `target_page` sits in a run of at least `min_run` contiguous pages matching `pred`.
fn has_consecutive_run(
    slides: &[SlideWithRevision],
    target_page: i64,
    min_run: usize,
    pred: impl Fn(&Slide) -> bool,
) -> bool {
    let mut run = 0usize;
    let mut prev_page: Option<i64> = None;
    let mut includes_target = false;
    for item in slides {
        let is_contiguous = prev_page.is_none_or(|p| item.slide.page_index == p + 1);
        if pred(&item.slide) {
            if !is_contiguous {
                run = 0;
                includes_target = false;
            }
            run += 1;
            if item.slide.page_index == target_page {
                includes_target = true;
            }
            if run >= min_run && includes_target {
                return true;
            }
        } else {
            run = 0;
            includes_target = false;
        }
        prev_page = Some(item.slide.page_index);
    }
    false
}

fn count_off_palette_hex_colors(svg: &str, palette: &[String]) -> usize {
    let Ok(doc) = roxmltree::Document::parse(svg) else {
        return 0;
    };
    let mut off_palette = std::collections::BTreeSet::new();
    for node in doc.descendants().filter(|n| n.is_element()) {
        for attr_name in ["fill", "stroke", "stop-color"] {
            let Some(val) = node.attribute(attr_name) else {
                continue;
            };
            let trimmed = val.trim();
            if trimmed.len() == 7
                && trimmed.starts_with('#')
                && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
            {
                let upper = trimmed.to_ascii_uppercase();
                if !palette.contains(&upper) {
                    off_palette.insert(upper);
                }
            }
        }
    }
    off_palette.len()
}

fn build_get_slide_response(slide: Slide, revision: SlideRevision) -> GetSlideResponse {
    GetSlideResponse {
        slide_id: slide.id,
        project_id: slide.project_id,
        page_index: slide.page_index,
        title: slide.title,
        page_rhythm: slide.page_rhythm,
        layout_id: slide.layout_id,
        revision_id: revision.id,
        revision_no: revision.revision_no,
        svg_content: revision.svg_content,
        speaker_notes: revision.speaker_notes,
        validation_status: revision.validation_status.as_str().to_string(),
        validation_errors_json: revision.validation_errors_json,
        updated_at: slide.updated_at,
    }
}

#[tool_handler]
impl ServerHandler for RustPptxServer {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_prompts()
            .enable_resources()
            .enable_skills()
            .build();
        let mut info = ServerConfig::new(capabilities);
        info.server_info = Implementation::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
        info.instructions = Some(assets::server_instructions());
        info
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, McpError> {
        let prompts = assets::list_prompts()
            .iter()
            .map(|p| Prompt::new(p.name, Some(p.description), None))
            .collect();
        Ok(ListPromptsResult::with_all_items(prompts))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, McpError> {
        let Some(asset) = assets::get_prompt(&request.name) else {
            return Err(McpError::invalid_params(
                format!("unknown prompt: {}", request.name),
                None,
            ));
        };

        let result = GetPromptResult::new(vec![PromptMessage::new_text(Role::User, asset.content)])
            .with_description(asset.description);
        Ok(result.into())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, McpError> {
        let mut items = Vec::with_capacity(2 + assets::list_templates().len());

        let mut skill_res = Resource::new(assets::DECK_SKILL_URI, assets::DECK_SKILL_NAME);
        skill_res.description = Some(format!("Start here: {}", assets::DECK_SKILL_DESCRIPTION));
        skill_res.mime_type = Some("text/markdown".to_string());
        items.push(skill_res);

        let mut resource = Resource::new(RESOURCE_SVG_CONTRACT_URI, "svg_contract");
        resource.description =
            Some("MVP ppt-master / rust-pptx SVG contract specification".to_string());
        resource.mime_type = Some("text/markdown".to_string());
        items.push(resource);

        for tpl in assets::list_templates() {
            let mut r = Resource::new(format!("rust-pptx://templates/{}", tpl.name), tpl.name);
            r.description = Some(tpl.description.to_string());
            r.mime_type = Some("image/svg+xml".to_string());
            items.push(r);
        }

        Ok(ListResourcesResult::with_all_items(items))
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, McpError> {
        let mut status_tpl =
            ResourceTemplate::new(RESOURCE_PROJECT_STATUS_TEMPLATE, "project_status");
        status_tpl.description =
            Some("Current slides and validation statuses for a stored project".to_string());
        status_tpl.mime_type = Some("application/json".to_string());

        let mut svg_tpl = ResourceTemplate::new(RESOURCE_TEMPLATE_URI_TEMPLATE, "slide_template");
        svg_tpl.description = Some("Bundled MVP-compliant 16:9 SVG slide template".to_string());
        svg_tpl.mime_type = Some("image/svg+xml".to_string());

        Ok(ListResourceTemplatesResult::with_all_items(vec![
            status_tpl, svg_tpl,
        ]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, McpError> {
        let uri = request.uri.as_str();

        if uri == RESOURCE_SVG_CONTRACT_URI {
            return Ok(text_resource(
                request.uri,
                "text/markdown",
                assets::SVG_CONTRACT,
            ));
        }

        if let Some(name) = uri.strip_prefix("rust-pptx://templates/")
            && let Some(tpl) = assets::get_template(name)
        {
            return Ok(text_resource(request.uri, "image/svg+xml", tpl.content));
        }

        if let Some(skill_file) = assets::get_skill_file(uri) {
            return Ok(text_resource(
                request.uri,
                skill_file.mime_type,
                skill_file.content,
            ));
        }

        if let Some(rest) = uri.strip_prefix("rust-pptx://projects/")
            && let Some(project_id) = rest.strip_suffix("/status")
            && !project_id.is_empty()
        {
            let store = lock_store(&self.state)?;
            let Some(project) = store.get_project(project_id).map_err(internal)? else {
                return Err(McpError::resource_not_found(
                    format!("project not found: {project_id}"),
                    None,
                ));
            };
            let slides = store.list_slides(project_id).map_err(internal)?;

            let payload = json!({
                "project": project,
                "slides": slides.iter().map(|s| json!({
                    "slide_id": s.slide.id,
                    "page_index": s.slide.page_index,
                    "title": s.slide.title,
                    "revision_no": s.revision.revision_no,
                    "validation_status": s.revision.validation_status.as_str(),
                    "updated_at": s.slide.updated_at,
                })).collect::<Vec<_>>(),
            });

            return Ok(text_resource(
                request.uri,
                "application/json",
                serde_json::to_string_pretty(&payload).map_err(internal)?,
            ));
        }

        Err(McpError::resource_not_found(
            format!("unknown resource URI: {uri}"),
            None,
        ))
    }

    async fn list_skills(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListSkillsResult, McpError> {
        Ok(ListSkillsResult::with_all_items(vec![build_deck_skill()]))
    }

    async fn get_skill(
        &self,
        request: GetSkillRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetSkillResult, McpError> {
        if request.uri == assets::DECK_SKILL_URI {
            Ok(GetSkillResult::new(build_deck_skill()))
        } else {
            Err(McpError::invalid_params(
                format!("unknown skill URI: {}", request.uri),
                None,
            ))
        }
    }
}

fn text_resource(uri: String, mime_type: &str, text: impl Into<String>) -> ReadResourceResponse {
    let contents = ResourceContents::TextResourceContents {
        uri,
        mime_type: Some(mime_type.to_string()),
        text: text.into(),
        meta: None,
    };
    ReadResourceResult::new(vec![contents]).into()
}

fn build_deck_skill() -> Skill {
    let files = assets::list_deck_skill_files()
        .iter()
        .map(|f| SkillResource::from_bytes(f.uri, f.content.as_bytes()))
        .collect();
    Skill::new(
        assets::DECK_SKILL_URI,
        SkillFrontmatter::new(assets::DECK_SKILL_NAME, assets::DECK_SKILL_DESCRIPTION),
        SkillResources::Files(files),
    )
}

/// Returns the default Streamable HTTP configuration bound to loopback origins.
pub fn default_streamable_http_config() -> StreamableHttpServerConfig {
    StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_allowed_origins(ALLOWED_LOCAL_ORIGINS)
}

/// Builds the Axum router with `/health`, `/mcp` (Streamable HTTP), and the local Web UI / REST API.
pub fn build_router(state: Arc<AppState>, config: StreamableHttpServerConfig) -> Router {
    let web = crate::web::web_router(Arc::clone(&state));
    let mcp_service = StreamableHttpService::new(
        move || Ok(RustPptxServer::new(Arc::clone(&state))),
        LocalSessionManager::default().into(),
        config,
    );

    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route_service("/mcp", mcp_service)
        .merge(web)
}

/// Starts the Streamable HTTP MCP server bound strictly to `127.0.0.1:<port>`.
pub async fn serve_http(port: u16, db_path: Option<&Path>) -> Result<()> {
    let state = Arc::new(AppState::open(db_path)?);

    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let listener = TcpListener::bind(addr).await?;
    let local_addr = listener.local_addr()?;

    let pid_path = pid_file_path(db_path);
    if let Some(ref p) = pid_path {
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(p, format!("{}\n", std::process::id()));
    }

    let config = default_streamable_http_config();
    let cancellation_token = config.cancellation_token.clone();
    let app = build_router(state, config);

    tracing::info!(
        mcp = %format!("http://{local_addr}/mcp"),
        ui = %format!("http://{local_addr}/"),
        "starting rust-pptx Streamable HTTP MCP server and local Web UI"
    );

    let result = axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            cancellation_token.cancel();
        })
        .await;

    if let Some(p) = pid_path {
        let _ = std::fs::remove_file(p);
    }

    result?;
    Ok(())
}

/// Starts the MCP server over stdio, optionally auto-spawning a single background
/// `serve` process for the local Web UI if nothing is listening on `127.0.0.1:<web_port>`.
pub async fn serve_stdio(db_path: Option<&Path>, web_port: Option<u16>) -> Result<()> {
    if let Some(port) = web_port {
        ensure_web_daemon_running(port, db_path).await;
    }

    let state = Arc::new(AppState::open(db_path)?);

    let running = rmcp::serve_server(RustPptxServer::new(state), rmcp::transport::io::stdio())
        .await
        .map_err(|err| anyhow::anyhow!("failed to start stdio MCP server: {err}"))?;
    let _ = running.waiting().await;
    Ok(())
}

/// Stops a previously started background `serve` daemon using its PID file.
pub fn stop_web_daemon(db_path: Option<&Path>) -> Result<bool> {
    let Some(pid_path) = pid_file_path(db_path) else {
        return Ok(false);
    };
    let Ok(raw) = std::fs::read_to_string(&pid_path) else {
        return Ok(false);
    };
    let pid = raw.trim();
    if pid.is_empty() || !pid.chars().all(|c| c.is_ascii_digit()) {
        let _ = std::fs::remove_file(&pid_path);
        return Ok(false);
    }

    #[cfg(windows)]
    let status = ProcessCommand::new("taskkill")
        .args(["/PID", pid, "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    #[cfg(not(windows))]
    let status = ProcessCommand::new("kill")
        .args(["-TERM", pid])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = std::fs::remove_file(&pid_path);
    Ok(status.is_ok_and(|s| s.success()))
}

async fn ensure_web_daemon_running(port: u16, db_path: Option<&Path>) {
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    if tokio::time::timeout(
        Duration::from_millis(150),
        tokio::net::TcpStream::connect(addr),
    )
    .await
    .is_ok_and(|r| r.is_ok())
    {
        return;
    }

    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut cmd = ProcessCommand::new(exe);
    if let Some(db) = db_path {
        cmd.arg("--db").arg(db);
    }
    cmd.arg("serve")
        .arg("--port")
        .arg(port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    if let Err(err) = cmd.spawn() {
        tracing::warn!(%err, port, "failed to auto-start background Web UI server");
    } else {
        tracing::info!(
            ui = %format!("http://127.0.0.1:{port}/"),
            "auto-started single background Web UI server"
        );
    }
}

/// `serve.pid` next to the database file.
fn pid_file_path(db_path: Option<&Path>) -> Option<PathBuf> {
    let db = match db_path {
        Some(db) => db.to_path_buf(),
        None => crate::store::default_db_path().ok()?,
    };
    Some(db.with_file_name("serve.pid"))
}

async fn shutdown_signal() {
    if let Err(err) = tokio::signal::ctrl_c().await {
        tracing::error!(%err, "failed to install Ctrl+C handler");
    }
    tracing::info!("shutdown signal received");
}

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        http::{Request, StatusCode, header},
    };
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;

    fn test_app() -> Router {
        let state = Arc::new(AppState::in_memory_for_tests().expect("in-memory app state"));
        build_router(state, default_streamable_http_config())
    }

    async fn post_mcp(app: &Router, body: Value, origin: Option<&str>) -> (StatusCode, Value) {
        let mut req_builder = Request::builder()
            .method("POST")
            .uri("/mcp")
            .header(header::HOST, "127.0.0.1:3000")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream");

        if let Some(origin) = origin {
            req_builder = req_builder.header(header::ORIGIN, origin);
        }

        let req = req_builder
            .body(Body::from(body.to_string()))
            .expect("build request");

        let resp = app.clone().oneshot(req).await.expect("send request");
        let status = resp.status();
        let bytes = resp
            .into_body()
            .collect()
            .await
            .expect("collect body")
            .to_bytes();

        let parsed = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));

        (status, parsed)
    }

    #[tokio::test]
    async fn health_endpoint_returns_ok() {
        let app = test_app();
        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .expect("build health request"),
            )
            .await
            .expect("call health");

        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = resp
            .into_body()
            .collect()
            .await
            .expect("read body")
            .to_bytes();
        assert_eq!(&bytes[..], b"ok");
    }

    #[tokio::test]
    async fn mcp_initialize_list_and_call_ping_tool() {
        let app = test_app();

        let (status, init_resp) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": { "name": "test-client", "version": "0.1.0" }
                }
            }),
            Some("http://localhost:5173"),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "init response: {init_resp}");
        assert_eq!(init_resp["result"]["serverInfo"]["name"], "rust-pptx");
        assert!(init_resp["result"]["capabilities"]["tools"].is_object());
        assert!(init_resp["result"]["capabilities"]["prompts"].is_object());
        assert!(init_resp["result"]["capabilities"]["resources"].is_object());

        let (status, list_resp) = post_mcp(
            &app,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "list response: {list_resp}");
        let tools = list_resp["result"]["tools"]
            .as_array()
            .expect("tools array");
        for expected in [
            "ping",
            "create_project",
            "list_projects",
            "upsert_slide",
            "get_slide",
            "preview_slide",
            "export_pptx",
            "get_deck_guide",
        ] {
            assert!(
                tools.iter().any(|tool| tool["name"] == expected),
                "missing tool {expected}"
            );
        }

        let (status, call_resp) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "ping", "arguments": { "message": "hello" } }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "call response: {call_resp}");
        assert_eq!(
            call_resp["result"]["structuredContent"]["reply"],
            "pong: hello"
        );
    }

    #[tokio::test]
    async fn upsert_slide_scales_density_checks_by_page_rhythm() {
        let app = test_app();
        let mut next_id = 100;
        let mut call = |name: &str, arguments: Value| {
            next_id += 1;
            json!({
                "jsonrpc": "2.0",
                "id": next_id,
                "method": "tools/call",
                "params": { "name": name, "arguments": arguments }
            })
        };
        let warnings = |resp: &Value| -> Vec<String> {
            resp["result"]["structuredContent"]["validation_warnings"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|w| w.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        };
        let has =
            |ws: &[String], code: &str| ws.iter().any(|w| w.starts_with(&format!("[{code}]")));

        let (_, created) = post_mcp(
            &app,
            call("create_project", json!({ "name": "Rhythm Deck" })),
            None,
        )
        .await;
        let project_id = created["result"]["structuredContent"]["project_id"]
            .as_str()
            .expect("project_id")
            .to_string();
        // 120 CJK chars: fine for level 3, too much for level 1, too little for level 4.
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><text x="80" y="300" font-size="20" font-family="Noto Sans JP">{}</text></svg>"#,
            "あ".repeat(120)
        );

        let (_, p1) = post_mcp(
            &app,
            call(
                "upsert_slide",
                json!({ "project_id": project_id, "page_index": 1, "page_rhythm": 1, "svg_content": svg }),
            ),
            None,
        )
        .await;
        assert_eq!(p1["result"]["structuredContent"]["page_rhythm"], 1, "{p1}");
        assert!(has(&warnings(&p1), "text_wall"), "{p1}");

        // Omitting page_rhythm keeps the stored level 1.
        let (_, p1b) = post_mcp(
            &app,
            call(
                "upsert_slide",
                json!({ "project_id": project_id, "page_index": 1, "svg_content": svg }),
            ),
            None,
        )
        .await;
        assert_eq!(
            p1b["result"]["structuredContent"]["page_rhythm"], 1,
            "{p1b}"
        );
        assert!(has(&warnings(&p1b), "text_wall"), "{p1b}");

        // A layout's recommended level applies when none is given.
        let (_, p2) = post_mcp(
            &app,
            call(
                "upsert_slide",
                json!({ "project_id": project_id, "page_index": 2, "layout_id": "builtin:content-comparison-table", "svg_content": svg }),
            ),
            None,
        )
        .await;
        assert_eq!(p2["result"]["structuredContent"]["page_rhythm"], 4, "{p2}");
        let w2 = warnings(&p2);
        assert!(
            has(&w2, "rhythm_underfilled") && !has(&w2, "text_wall"),
            "{p2}"
        );

        // Legacy names are still accepted; out-of-range levels are rejected.
        let (_, p3) = post_mcp(
            &app,
            call(
                "upsert_slide",
                json!({ "project_id": project_id, "page_index": 3, "page_rhythm": "breathing", "svg_content": svg }),
            ),
            None,
        )
        .await;
        assert_eq!(p3["result"]["structuredContent"]["page_rhythm"], 2, "{p3}");
        let (_, bad) = post_mcp(
            &app,
            call(
                "upsert_slide",
                json!({ "project_id": project_id, "page_index": 9, "page_rhythm": 7, "svg_content": svg }),
            ),
            None,
        )
        .await;
        assert!(
            bad.get("error").is_some() || bad["result"]["isError"] == true,
            "level 7 must be rejected: {bad}"
        );

        // Four light pages in a row (levels 1, 2, 2, 1 at pages 3-6 with page 2 dense in between).
        for page in [4, 5] {
            let (_, resp) = post_mcp(
                &app,
                call(
                    "upsert_slide",
                    json!({ "project_id": project_id, "page_index": page, "page_rhythm": 2, "svg_content": svg }),
                ),
                None,
            )
            .await;
            assert!(!has(&warnings(&resp), "consecutive_light_slides"), "{resp}");
        }
        let (_, p6) = post_mcp(
            &app,
            call(
                "upsert_slide",
                json!({ "project_id": project_id, "page_index": 6, "page_rhythm": 1, "svg_content": svg }),
            ),
            None,
        )
        .await;
        assert!(has(&warnings(&p6), "consecutive_light_slides"), "{p6}");
    }

    #[tokio::test]
    async fn mcp_prompts_and_resources_and_full_slide_workflow() {
        let app = test_app();

        // 1. Prompts: list & get
        let (status, prompts_list) = post_mcp(
            &app,
            json!({ "jsonrpc": "2.0", "id": 10, "method": "prompts/list", "params": {} }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let prompts = prompts_list["result"]["prompts"]
            .as_array()
            .expect("prompts array");
        assert!(prompts.iter().any(|p| p["name"] == "strategist"));
        assert!(prompts.iter().any(|p| p["name"] == "executor"));

        let (status, strategist) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 11,
                "method": "prompts/get",
                "params": { "name": "strategist" }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            strategist["result"]["messages"][0]["content"]["text"]
                .as_str()
                .expect("prompt text")
                .contains("Strategist")
        );

        // 2. Resources: list, templates, read svg_contract
        let (status, res_list) = post_mcp(
            &app,
            json!({ "jsonrpc": "2.0", "id": 12, "method": "resources/list", "params": {} }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let resources = res_list["result"]["resources"]
            .as_array()
            .expect("resources array");
        assert_eq!(resources[0]["uri"], assets::DECK_SKILL_URI);
        assert!(
            resources
                .iter()
                .any(|r| r["uri"] == RESOURCE_SVG_CONTRACT_URI)
        );

        let (status, contract_read) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 13,
                "method": "resources/read",
                "params": { "uri": RESOURCE_SVG_CONTRACT_URI }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            contract_read["result"]["contents"][0]["text"]
                .as_str()
                .expect("contract text")
                .contains("Fail-Closed")
        );

        // 3. Create project -> upsert slide -> get slide -> preview slide -> read project_status -> export_pptx
        let (status, created) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 20,
                "method": "tools/call",
                "params": {
                    "name": "create_project",
                    "arguments": { "name": "MCP E2E Deck" }
                }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "create_project: {created}");
        let project_id = created["result"]["structuredContent"]["project_id"]
            .as_str()
            .expect("project_id")
            .to_string();

        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <rect x="0" y="0" width="1280" height="720" fill="#0F172A"/>
            <circle cx="640" cy="360" r="100" fill="#38BDF8"/>
            <text x="80" y="88" font-size="32" fill="#FFFFFF">速い。軽い。安い。</text>
        </svg>"##;
        let (status, upserted) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 21,
                "method": "tools/call",
                "params": {
                    "name": "upsert_slide",
                    "arguments": {
                        "project_id": project_id,
                        "page_index": 1,
                        "title": "Cover",
                        "svg_content": svg,
                        "speaker_notes": "Welcome note"
                    }
                }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "upsert_slide: {upserted}");
        assert_eq!(upserted["result"]["structuredContent"]["valid"], true);
        assert_eq!(upserted["result"]["structuredContent"]["revision_no"], 1);
        assert!(
            upserted["result"]["structuredContent"]["validation_warnings"]
                .as_array()
                .expect("validation_warnings")
                .iter()
                .any(|warning| warning
                    .as_str()
                    .is_some_and(|s| s.starts_with("[ai_copy_fragment]")))
        );

        let (status, fetched) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 22,
                "method": "tools/call",
                "params": {
                    "name": "get_slide",
                    "arguments": { "project_id": project_id, "page_index": 1 }
                }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "get_slide: {fetched}");
        assert_eq!(fetched["result"]["structuredContent"]["title"], "Cover");

        let (status, preview) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 23,
                "method": "tools/call",
                "params": {
                    "name": "preview_slide",
                    "arguments": { "project_id": project_id, "page_index": 1, "scale": 0.25 }
                }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "preview_slide: {preview}");
        let content = preview["result"]["content"]
            .as_array()
            .expect("preview content array");
        assert!(
            content
                .iter()
                .any(|c| c["type"] == "image" && c["mimeType"] == "image/png")
        );

        let status_uri = format!("rust-pptx://projects/{project_id}/status");
        let (status, proj_status) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 24,
                "method": "resources/read",
                "params": { "uri": status_uri }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "project_status: {proj_status}");
        assert!(
            proj_status["result"]["contents"][0]["text"]
                .as_str()
                .expect("status json")
                .contains("MCP E2E Deck")
        );

        let out_path =
            std::env::temp_dir().join(format!("rust-pptx-mcp-export-{}.pptx", std::process::id()));
        let (status, exported) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 25,
                "method": "tools/call",
                "params": {
                    "name": "export_pptx",
                    "arguments": {
                        "project_id": project_id,
                        "output_path": out_path.display().to_string()
                    }
                }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "export_pptx: {exported}");
        assert_eq!(exported["result"]["structuredContent"]["slide_count"], 1);
        assert!(out_path.exists());
        let _ = std::fs::remove_file(&out_path);
    }

    #[tokio::test]
    async fn rejects_disallowed_origin_header() {
        let app = test_app();
        let (status, _resp) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/list",
                "params": {}
            }),
            Some("https://evil.example"),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn skills_over_mcp_serves_validated_manifest_and_files() {
        let app = test_app();

        // 1. initialize declares io.modelcontextprotocol/skills extension
        let (status, init) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-03-26",
                    "capabilities": {},
                    "clientInfo": { "name": "skills-test", "version": "0.1.0" }
                }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "init: {init}");
        assert!(
            init["result"]["capabilities"]["extensions"]["io.modelcontextprotocol/skills"]
                .is_object(),
            "missing skills extension capability: {init}"
        );

        // 2. skills/list returns valid SEP-2640 manifest
        let (status, list) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "skills/list",
                "params": {}
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "skills/list: {list}");
        let skills: Vec<Skill> =
            serde_json::from_value(list["result"]["skills"].clone()).expect("parse skills");
        assert_eq!(skills.len(), 1);
        skills[0].validate().expect("SEP-2640 skill validation");
        assert_eq!(skills[0].uri, assets::DECK_SKILL_URI);

        // 3. skills/get returns matching entry and SHA-256 digests match resources/read bytes
        let (status, got) = post_mcp(
            &app,
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "skills/get",
                "params": { "uri": assets::DECK_SKILL_URI }
            }),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "skills/get: {got}");
        let skill: Skill =
            serde_json::from_value(got["result"]["skill"].clone()).expect("parse skill");
        let SkillResources::Files(entries) = skill.resources else {
            panic!("expected static file manifest");
        };
        assert_eq!(entries.len(), assets::list_deck_skill_files().len());

        for entry in entries {
            let (status, read) = post_mcp(
                &app,
                json!({
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "resources/read",
                    "params": { "uri": entry.uri }
                }),
                None,
            )
            .await;
            assert_eq!(status, StatusCode::OK, "read {}: {read}", entry.uri);
            let text = read["result"]["contents"][0]["text"]
                .as_str()
                .expect("resource text");
            entry
                .verify(text.as_bytes())
                .expect("SHA-256 digest and byte size must match manifest");
        }
    }

    #[tokio::test]
    async fn stdio_transport_handles_initialize_and_skills_list() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let state = Arc::new(AppState::in_memory_for_tests().expect("in-memory state"));
        let (client_io, server_io) = tokio::io::duplex(64 * 1024);

        let server_task = tokio::spawn(async move {
            let running = rmcp::serve_server(RustPptxServer::new(state), server_io)
                .await
                .expect("serve stdio");
            let _ = running.waiting().await;
        });

        let (reader, mut writer) = tokio::io::split(client_io);
        let mut lines = BufReader::new(reader).lines();

        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "stdio-test", "version": "0.1.0" }
            }
        });
        writer
            .write_all(format!("{init_req}\n").as_bytes())
            .await
            .expect("write init");
        writer.flush().await.expect("flush init");

        let init_line = tokio::time::timeout(Duration::from_secs(5), lines.next_line())
            .await
            .expect("init timeout")
            .expect("read init")
            .expect("line");
        let init_json: serde_json::Value = serde_json::from_str(&init_line).expect("parse init");
        assert!(
            init_json["result"]["capabilities"]["extensions"]["io.modelcontextprotocol/skills"]
                .is_object(),
            "stdio initialize must advertise skills extension: {init_json}"
        );

        let notif = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        writer
            .write_all(format!("{notif}\n").as_bytes())
            .await
            .expect("write notif");

        let skills_req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "skills/list",
            "params": {}
        });
        writer
            .write_all(format!("{skills_req}\n").as_bytes())
            .await
            .expect("write skills/list");
        writer.flush().await.expect("flush skills/list");

        let skills_line = tokio::time::timeout(Duration::from_secs(5), lines.next_line())
            .await
            .expect("skills timeout")
            .expect("read skills")
            .expect("line");
        let skills_json: serde_json::Value =
            serde_json::from_str(&skills_line).expect("parse skills");
        assert_eq!(
            skills_json["result"]["skills"][0]["uri"],
            assets::DECK_SKILL_URI
        );

        drop(writer);
        drop(lines);
        server_task.abort();
    }

    /// Claude Code probes with `server/discover` (protocol 2026-07-28) and reads `instructions`
    /// from it. This checks that path end to end, plus `get_deck_guide` on the same revision.
    #[tokio::test]
    async fn stdio_server_discover_2026_07_28_and_get_deck_guide() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let state = Arc::new(AppState::in_memory_for_tests().expect("in-memory state"));
        let (client_io, server_io) = tokio::io::duplex(256 * 1024);

        let server_task = tokio::spawn(async move {
            let running = rmcp::serve_server(RustPptxServer::new(state), server_io)
                .await
                .expect("serve stdio");
            let _ = running.waiting().await;
        });

        let (reader, mut writer) = tokio::io::split(client_io);
        let mut lines = BufReader::new(reader).lines();
        let meta = json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": {
                "extensions": { "io.modelcontextprotocol/skills": {} }
            },
            "io.modelcontextprotocol/clientInfo": { "name": "discover-test", "version": "0.1.0" }
        });

        let requests = [
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "server/discover",
                "params": { "_meta": meta.clone() }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "_meta": meta.clone(),
                    "name": "get_deck_guide",
                    "arguments": { "topic": "native-tables" }
                }
            }),
        ];

        let mut responses = Vec::new();
        for req in requests {
            writer
                .write_all(format!("{req}\n").as_bytes())
                .await
                .expect("write request");
            writer.flush().await.expect("flush request");
            let line = tokio::time::timeout(Duration::from_secs(5), lines.next_line())
                .await
                .expect("response timeout")
                .expect("read response")
                .expect("line");
            responses.push(serde_json::from_str::<Value>(&line).expect("parse response"));
        }

        let discover = &responses[0]["result"];
        assert!(
            discover["supportedVersions"]
                .as_array()
                .expect("supportedVersions")
                .iter()
                .any(|v| v == "2026-07-28"),
            "server/discover must offer 2026-07-28: {discover}"
        );
        assert!(
            discover["capabilities"]["extensions"]["io.modelcontextprotocol/skills"].is_object(),
            "server/discover must advertise skills extension: {discover}"
        );
        let instructions = discover["instructions"].as_str().expect("instructions");
        assert!(instructions.chars().count() <= assets::SERVER_INSTRUCTIONS_MAX_CHARS);
        assert!(instructions.contains("get_deck_guide"));

        let guide = &responses[1]["result"];
        assert_ne!(guide["isError"], true, "get_deck_guide failed: {guide}");
        let text = guide["content"][0]["text"].as_str().expect("guide text");
        assert!(text.contains("skill://rust-pptx-deck/references/native-tables.md"));
        assert!(text.contains("data-pptx-replace-with=\"table\""));

        drop(writer);
        drop(lines);
        server_task.abort();
    }
}
