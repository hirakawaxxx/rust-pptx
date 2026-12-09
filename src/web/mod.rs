use std::path::Path;
use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path as AxumPath, Query, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::mcp::AppState;
use crate::pptx::{SlideInput, build_pptx_from_svgs, write_pptx_from_svgs};
use crate::store::{
    ExportRecord, Project, RecordExportInput, Slide, SlideRevision, UpsertSlideInput,
    ValidationStatus,
};
use crate::svg::{ValidationError, render_svg_to_png_with_fontdb, validate_svg};

#[derive(Debug, Serialize)]
pub struct ProjectListItem {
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

#[derive(Debug, Serialize)]
pub struct SlideDetail {
    pub slide: Slide,
    pub active_revision: SlideRevision,
    pub revisions: Vec<SlideRevision>,
}

#[derive(Debug, Serialize)]
pub struct ProjectDetailResponse {
    pub project: Project,
    pub slides: Vec<SlideDetail>,
    pub exports: Vec<ExportRecord>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertSlidePayload {
    pub title: Option<String>,
    pub svg_content: String,
    pub speaker_notes: Option<String>,
    pub change_summary: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UpsertSlideApiResponse {
    pub slide: Slide,
    pub revision: SlideRevision,
    pub valid: bool,
    pub errors: Vec<ValidationError>,
}

#[derive(Debug, Deserialize)]
pub struct RollbackPayload {
    pub revision_no: i64,
}

#[derive(Debug, Deserialize)]
pub struct PreviewQuery {
    pub scale: Option<f32>,
}

#[derive(Debug, Deserialize)]
pub struct ExportPathPayload {
    pub output_path: String,
}

/// Builds the local Web UI + REST API router sharing `AppState` with the MCP server.
pub fn web_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(serve_index))
        .route("/api/projects", get(list_projects))
        .route("/api/projects/{project_id}", get(get_project_detail))
        .route(
            "/api/projects/{project_id}/slides/{page_index}",
            post(upsert_slide),
        )
        .route(
            "/api/projects/{project_id}/slides/{page_index}/rollback",
            post(rollback_slide),
        )
        .route(
            "/api/projects/{project_id}/slides/{page_index}/preview.png",
            get(preview_slide_png),
        )
        .route(
            "/api/projects/{project_id}/export",
            post(export_pptx_to_path),
        )
        .route("/api/projects/{project_id}/export.pptx", get(download_pptx))
        .with_state(state)
}

fn api_error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": message.into() }))).into_response()
}

async fn serve_index() -> Html<&'static str> {
    Html(include_str!("../../web/index.html"))
}

async fn list_projects(State(state): State<Arc<AppState>>) -> Response {
    let Ok(store) = state.store.lock() else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "database lock poisoned");
    };

    let projects = match store.list_projects() {
        Ok(list) => list,
        Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    };

    let mut items = Vec::with_capacity(projects.len());
    for project in projects {
        let slides = match store.list_slides(&project.id) {
            Ok(s) => s,
            Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        };
        let exports = match store.list_exports(&project.id) {
            Ok(e) => e,
            Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        };
        let invalid_count = slides
            .iter()
            .filter(|s| s.revision.validation_status == ValidationStatus::Invalid)
            .count();
        let cover_svg = slides.first().map(|s| s.revision.svg_content.clone());

        items.push(ProjectListItem {
            id: project.id,
            name: project.name,
            canvas_format: project.canvas_format,
            project_dir: project.project_dir,
            updated_at: project.updated_at,
            slide_count: slides.len(),
            invalid_count,
            export_count: exports.len(),
            cover_svg,
        });
    }

    Json(json!({ "projects": items })).into_response()
}

async fn get_project_detail(
    State(state): State<Arc<AppState>>,
    AxumPath(project_id): AxumPath<String>,
) -> Response {
    let Ok(store) = state.store.lock() else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "database lock poisoned");
    };

    let project = match store.get_project(&project_id) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return api_error(
                StatusCode::NOT_FOUND,
                format!("project not found: {project_id}"),
            );
        }
        Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    };

    let active_slides = match store.list_slides(&project_id) {
        Ok(s) => s,
        Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    };
    let exports = match store.list_exports(&project_id) {
        Ok(e) => e,
        Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    };

    let mut slides = Vec::with_capacity(active_slides.len());
    for item in active_slides {
        let revisions = match store.list_slide_revisions(&item.slide.id) {
            Ok(revs) => revs,
            Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        };
        slides.push(SlideDetail {
            slide: item.slide,
            active_revision: item.revision,
            revisions,
        });
    }

    Json(ProjectDetailResponse {
        project,
        slides,
        exports,
    })
    .into_response()
}

async fn upsert_slide(
    State(state): State<Arc<AppState>>,
    AxumPath((project_id, page_index)): AxumPath<(String, i64)>,
    Json(payload): Json<UpsertSlidePayload>,
) -> Response {
    let report = validate_svg(&payload.svg_content);
    let validation_status = report.status();
    let validation_errors_json = if report.errors.is_empty() {
        None
    } else {
        match serde_json::to_string(&report.errors) {
            Ok(s) => Some(s),
            Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        }
    };

    let Ok(mut store) = state.store.lock() else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "database lock poisoned");
    };

    let saved = match store.upsert_slide(UpsertSlideInput {
        project_id,
        page_index,
        title: payload.title,
        svg_content: payload.svg_content,
        speaker_notes: payload.speaker_notes,
        validation_status,
        validation_errors_json,
        change_summary: payload.change_summary,
    }) {
        Ok(item) => item,
        Err(err) => return api_error(StatusCode::BAD_REQUEST, err.to_string()),
    };

    Json(UpsertSlideApiResponse {
        slide: saved.slide,
        revision: saved.revision,
        valid: report.valid,
        errors: report.errors,
    })
    .into_response()
}

async fn rollback_slide(
    State(state): State<Arc<AppState>>,
    AxumPath((project_id, page_index)): AxumPath<(String, i64)>,
    Json(payload): Json<RollbackPayload>,
) -> Response {
    let Ok(mut store) = state.store.lock() else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "database lock poisoned");
    };

    match store.rollback_slide_revision(&project_id, page_index, payload.revision_no) {
        Ok(item) => Json(item).into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, err.to_string()),
    }
}

async fn preview_slide_png(
    State(state): State<Arc<AppState>>,
    AxumPath((project_id, page_index)): AxumPath<(String, i64)>,
    Query(query): Query<PreviewQuery>,
) -> Response {
    let svg_content = {
        let Ok(store) = state.store.lock() else {
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, "database lock poisoned");
        };
        match store.get_slide(&project_id, page_index) {
            Ok(Some(item)) => item.revision.svg_content,
            Ok(None) => {
                return api_error(
                    StatusCode::NOT_FOUND,
                    format!("slide not found: project={project_id}, page={page_index}"),
                );
            }
            Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        }
    };

    let scale = query.scale.unwrap_or(1.0);
    match render_svg_to_png_with_fontdb(&svg_content, scale, Arc::clone(&state.fontdb)) {
        Ok(rendered) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            rendered.bytes,
        )
            .into_response(),
        Err(err) => api_error(StatusCode::BAD_REQUEST, format!("PNG render failed: {err}")),
    }
}

async fn export_pptx_to_path(
    State(state): State<Arc<AppState>>,
    AxumPath(project_id): AxumPath<String>,
    Json(payload): Json<ExportPathPayload>,
) -> Response {
    let slides = {
        let Ok(store) = state.store.lock() else {
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, "database lock poisoned");
        };
        match store.list_slides(&project_id) {
            Ok(s) => s,
            Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        }
    };

    if slides.is_empty() {
        return api_error(
            StatusCode::BAD_REQUEST,
            format!("no slides found for project_id={project_id}"),
        );
    }

    let inputs: Vec<SlideInput> = slides
        .iter()
        .map(|s| SlideInput {
            svg: s.revision.svg_content.clone(),
            speaker_notes: s.revision.speaker_notes.clone(),
        })
        .collect();

    let out_path = Path::new(&payload.output_path);
    if let Err(err) = write_pptx_from_svgs(&inputs, out_path) {
        return api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("PPTX export failed: {err}"),
        );
    }

    let snapshot = build_revision_snapshot_json(&slides);
    let export_dir = out_path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    let Ok(store) = state.store.lock() else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "database lock poisoned");
    };
    match store.record_export(RecordExportInput {
        project_id,
        export_dir,
        output_path: payload.output_path,
        slide_count: slides.len() as i64,
        revision_snapshot_json: snapshot,
    }) {
        Ok(record) => Json(record).into_response(),
        Err(err) => api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    }
}

async fn download_pptx(
    State(state): State<Arc<AppState>>,
    AxumPath(project_id): AxumPath<String>,
) -> Response {
    let slides = {
        let Ok(store) = state.store.lock() else {
            return api_error(StatusCode::INTERNAL_SERVER_ERROR, "database lock poisoned");
        };
        match store.list_slides(&project_id) {
            Ok(s) => s,
            Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        }
    };

    if slides.is_empty() {
        return api_error(
            StatusCode::BAD_REQUEST,
            format!("no slides found for project_id={project_id}"),
        );
    }

    let inputs: Vec<SlideInput> = slides
        .iter()
        .map(|s| SlideInput {
            svg: s.revision.svg_content.clone(),
            speaker_notes: s.revision.speaker_notes.clone(),
        })
        .collect();

    let bytes = match build_pptx_from_svgs(&inputs) {
        Ok(b) => b,
        Err(err) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("PPTX export failed: {err}"),
            );
        }
    };

    let filename = format!("{}.pptx", sanitize_filename(&project_id));
    let snapshot = build_revision_snapshot_json(&slides);
    if let Ok(store) = state.store.lock() {
        let _ = store.record_export(RecordExportInput {
            project_id,
            export_dir: "browser-download".to_string(),
            output_path: filename.clone(),
            slide_count: slides.len() as i64,
            revision_snapshot_json: snapshot,
        });
    }

    let disposition = format!("attachment; filename=\"{filename}\"");
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.presentationml.presentation"
                    .to_string(),
            ),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        bytes,
    )
        .into_response()
}

fn build_revision_snapshot_json(slides: &[crate::store::SlideWithRevision]) -> String {
    let snapshot: Vec<serde_json::Value> = slides
        .iter()
        .map(|item| {
            json!({
                "page_index": item.slide.page_index,
                "slide_id": item.slide.id,
                "revision_id": item.revision.id,
                "revision_no": item.revision.revision_no,
            })
        })
        .collect();
    serde_json::to_string(&snapshot).unwrap_or_else(|_| "[]".to_string())
}

fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "presentation".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;
    use crate::store::CreateProjectInput;

    fn seeded_app() -> (Router, String) {
        let state = Arc::new(AppState::in_memory_for_tests().expect("state"));
        let project_id = {
            let mut store = state.store.lock().expect("lock");
            let proj = store
                .create_project(CreateProjectInput {
                    name: "Web API Deck".to_string(),
                    project_dir: None,
                    canvas_format: "16:9".to_string(),
                    design_spec: Some("# Spec".to_string()),
                })
                .expect("create project");
            store
                .upsert_slide(UpsertSlideInput {
                    project_id: proj.id.clone(),
                    page_index: 1,
                    title: Some("Cover".to_string()),
                    svg_content: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><rect width="1280" height="720" fill="#0B0A09"/></svg>"##.to_string(),
                    speaker_notes: Some("Initial notes".to_string()),
                    validation_status: ValidationStatus::Valid,
                    validation_errors_json: None,
                    change_summary: Some("v1".to_string()),
                })
                .expect("seed slide");
            proj.id
        };
        (web_router(state), project_id)
    }

    #[tokio::test]
    async fn rest_api_supports_projects_upsert_rollback_preview_and_download() {
        let (app, project_id) = seeded_app();

        // 0. GET / -> serves embedded cyberpunk lab Web UI HTML
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("index");
        assert_eq!(resp.status(), StatusCode::OK);
        let html = String::from_utf8(
            resp.into_body()
                .collect()
                .await
                .expect("html body")
                .to_bytes()
                .to_vec(),
        )
        .expect("utf-8 html");
        assert!(html.contains("RUST-PPTX // LAB-01"));
        assert!(html.contains("/api/projects"));

        // 1. GET /api/projects
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/projects")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("list projects");
        assert_eq!(resp.status(), StatusCode::OK);
        let list_json: Value =
            serde_json::from_slice(&resp.into_body().collect().await.expect("body").to_bytes())
                .expect("json");
        assert_eq!(list_json["projects"].as_array().expect("arr").len(), 1);
        assert_eq!(list_json["projects"][0]["name"], "Web API Deck");

        // 2. POST invalid SVG -> creates rev 2 with valid=false
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/projects/{project_id}/slides/1"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({
                            "svg_content": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1280 720\"><script>x</script></svg>",
                            "change_summary": "broken edit"
                        })
                        .to_string(),
                    ))
                    .expect("req"),
            )
            .await
            .expect("upsert");
        assert_eq!(resp.status(), StatusCode::OK);
        let upsert_json: Value =
            serde_json::from_slice(&resp.into_body().collect().await.expect("body").to_bytes())
                .expect("json");
        assert_eq!(upsert_json["valid"], false);
        assert_eq!(upsert_json["revision"]["revision_no"], 2);

        // 3. POST rollback -> restores rev 1
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/projects/{project_id}/slides/1/rollback"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(json!({ "revision_no": 1 }).to_string()))
                    .expect("req"),
            )
            .await
            .expect("rollback");
        assert_eq!(resp.status(), StatusCode::OK);
        let rb_json: Value =
            serde_json::from_slice(&resp.into_body().collect().await.expect("body").to_bytes())
                .expect("json");
        assert_eq!(rb_json["revision"]["revision_no"], 1);

        // 4. GET preview.png -> valid PNG
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/api/projects/{project_id}/slides/1/preview.png?scale=0.25"
                    ))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("preview");
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.headers()[header::CONTENT_TYPE], "image/png");
        let png = resp.into_body().collect().await.expect("body").to_bytes();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

        // 5. GET export.pptx -> valid ZIP/PPTX and records export history
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/projects/{project_id}/export.pptx"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("download pptx");
        assert_eq!(resp.status(), StatusCode::OK);
        let pptx = resp.into_body().collect().await.expect("body").to_bytes();
        assert!(pptx.starts_with(b"PK\x03\x04"));

        // 6. GET /api/projects/{id} -> includes 2 revisions and 1 export record
        let resp = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/projects/{project_id}"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("detail");
        assert_eq!(resp.status(), StatusCode::OK);
        let detail: Value =
            serde_json::from_slice(&resp.into_body().collect().await.expect("body").to_bytes())
                .expect("json");
        assert_eq!(
            detail["slides"][0]["revisions"].as_array().unwrap().len(),
            2
        );
        assert_eq!(detail["exports"].as_array().unwrap().len(), 1);
    }
}
