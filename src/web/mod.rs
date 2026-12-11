use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path as AxumPath, Query, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::mcp::AppState;
use crate::pptx::{export_project_to_bytes, export_project_to_file};
use crate::store::{
    ExportRecord, LayoutPageType, PageRhythm, Project, Slide, SlideRevision, UpsertSlideInput,
    extract_layout_slots,
};
use crate::svg::{ValidationError, render_svg_to_png_with_fontdb_and_base, validate_svg};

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
    #[serde(default)]
    pub page_rhythm: Option<PageRhythm>,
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
    pub warnings: Vec<ValidationError>,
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

#[derive(Debug, Deserialize)]
pub struct DesignAssetsQuery {
    pub kit_id: Option<String>,
    pub page_type: Option<LayoutPageType>,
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
        .route("/api/design-assets", get(list_design_assets_api))
        .route(
            "/api/design-assets/{kind}/{id}",
            get(get_design_asset_detail_api),
        )
        .layer(middleware::from_fn(guard_local_request))
        .with_state(state)
}

async fn guard_local_request(req: Request, next: Next) -> Response {
    if let Some(host_val) = req.headers().get(header::HOST) {
        let Ok(host) = host_val.to_str() else {
            return api_error(StatusCode::FORBIDDEN, "invalid Host header");
        };
        if !is_allowed_local_host(host) {
            return api_error(
                StatusCode::FORBIDDEN,
                format!("forbidden Host header: {host}"),
            );
        }
    }

    if let Some(origin_val) = req.headers().get(header::ORIGIN) {
        let Ok(origin) = origin_val.to_str() else {
            return api_error(StatusCode::FORBIDDEN, "invalid Origin header");
        };
        if !is_allowed_local_origin(origin) {
            return api_error(
                StatusCode::FORBIDDEN,
                format!("forbidden Origin header: {origin}"),
            );
        }
    }

    next.run(req).await
}

fn is_allowed_local_host(raw: &str) -> bool {
    let host = raw.trim().to_ascii_lowercase();
    let (hostname, port) = if let Some(rest) = host.strip_prefix("[::1]") {
        ("[::1]", rest.strip_prefix(':'))
    } else if let Some((h, p)) = host.rsplit_once(':') {
        (h, Some(p))
    } else {
        (host.as_str(), None)
    };

    let host_ok = matches!(hostname, "127.0.0.1" | "localhost" | "[::1]");
    let port_ok = port.is_none_or(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    host_ok && port_ok
}

fn is_allowed_local_origin(raw: &str) -> bool {
    let origin = raw.trim().to_ascii_lowercase();
    let Some(rest) = origin.strip_prefix("http://") else {
        return false;
    };
    !rest.contains('/') && is_allowed_local_host(rest)
}

fn api_error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "error": message.into() }))).into_response()
}

async fn serve_index() -> Html<&'static str> {
    Html(include_str!("../../web/index.html"))
}

async fn list_projects(State(state): State<Arc<AppState>>) -> Response {
    let result = tokio::task::spawn_blocking(move || {
        let store = state
            .store
            .lock()
            .map_err(|_| "database lock poisoned".to_string())?;
        store.list_project_summaries().map_err(|e| e.to_string())
    })
    .await;

    match result {
        Ok(Ok(items)) => Json(json!({ "projects": items })).into_response(),
        Ok(Err(msg)) => api_error(StatusCode::INTERNAL_SERVER_ERROR, msg),
        Err(err) => api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    }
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
        page_rhythm: payload.page_rhythm,
        layout_id: None,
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
        warnings: report.warnings,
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
    let scale = query.scale.unwrap_or(1.0);
    let rendered = tokio::task::spawn_blocking(move || {
        let (svg_content, project_dir) = {
            let store = state.store.lock().map_err(|_| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "database lock poisoned".to_string(),
                )
            })?;
            let svg = match store.get_slide(&project_id, page_index) {
                Ok(Some(item)) => item.revision.svg_content,
                Ok(None) => {
                    return Err((
                        StatusCode::NOT_FOUND,
                        format!("slide not found: project={project_id}, page={page_index}"),
                    ));
                }
                Err(err) => return Err((StatusCode::INTERNAL_SERVER_ERROR, err.to_string())),
            };
            let project_dir = store
                .get_project(&project_id)
                .ok()
                .flatten()
                .and_then(|p| p.project_dir);
            (svg, project_dir)
        };

        render_svg_to_png_with_fontdb_and_base(
            &svg_content,
            scale,
            Arc::clone(&state.fontdb),
            project_dir.as_deref().map(std::path::Path::new),
        )
        .map_err(|err| (StatusCode::BAD_REQUEST, format!("PNG render failed: {err}")))
    })
    .await;

    match rendered {
        Ok(Ok(png)) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            png.bytes,
        )
            .into_response(),
        Ok(Err((status, msg))) => api_error(status, msg),
        Err(err) => api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    }
}

async fn export_pptx_to_path(
    State(state): State<Arc<AppState>>,
    AxumPath(project_id): AxumPath<String>,
    Json(payload): Json<ExportPathPayload>,
) -> Response {
    let result = tokio::task::spawn_blocking(move || {
        let store = state.store.lock().map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "database lock poisoned".to_string(),
            )
        })?;
        export_project_to_file(&store, &project_id, &payload.output_path).map_err(|err| {
            (
                StatusCode::BAD_REQUEST,
                format!("PPTX export failed: {err}"),
            )
        })
    })
    .await;

    match result {
        Ok(Ok(record)) => Json(record).into_response(),
        Ok(Err((status, msg))) => api_error(status, msg),
        Err(err) => api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    }
}

async fn download_pptx(
    State(state): State<Arc<AppState>>,
    AxumPath(project_id): AxumPath<String>,
) -> Response {
    let filename = format!("{}.pptx", sanitize_filename(&project_id));
    let filename_for_task = filename.clone();
    let result = tokio::task::spawn_blocking(move || {
        let store = state.store.lock().map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "database lock poisoned".to_string(),
            )
        })?;
        export_project_to_bytes(&store, &project_id, "browser-download", &filename_for_task)
            .map(|(b, _)| b)
            .map_err(|err| {
                (
                    StatusCode::BAD_REQUEST,
                    format!("PPTX export failed: {err}"),
                )
            })
    })
    .await;

    let bytes = match result {
        Ok(Ok(b)) => b,
        Ok(Err((status, msg))) => return api_error(status, msg),
        Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    };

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

async fn list_design_assets_api(
    State(state): State<Arc<AppState>>,
    Query(query): Query<DesignAssetsQuery>,
) -> Response {
    let Ok(store) = state.store.lock() else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "database lock poisoned");
    };
    let kits = match store.list_kits() {
        Ok(v) => v,
        Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    };
    let brands = match store.list_brands(query.kit_id.as_deref()) {
        Ok(v) => v,
        Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    };
    let layouts = match store.list_layouts(query.kit_id.as_deref(), query.page_type) {
        Ok(v) => v,
        Err(err) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
    };
    Json(json!({
        "kits": kits,
        "brands": brands,
        "layouts": layouts,
    }))
    .into_response()
}

async fn get_design_asset_detail_api(
    State(state): State<Arc<AppState>>,
    AxumPath((kind, id)): AxumPath<(String, String)>,
) -> Response {
    let Ok(store) = state.store.lock() else {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, "database lock poisoned");
    };
    match kind.as_str() {
        "kit" => match store.get_kit(&id) {
            Ok(Some(kit)) => {
                let brands = store.list_brands(Some(&kit.id)).unwrap_or_default();
                let layouts = store.list_layouts(Some(&kit.id), None).unwrap_or_default();
                Json(json!({
                    "kind": "kit",
                    "kit": kit,
                    "brands": brands,
                    "layouts": layouts,
                }))
                .into_response()
            }
            Ok(None) => api_error(StatusCode::NOT_FOUND, format!("kit not found: {id}")),
            Err(err) => api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        },
        "brand" => match store.get_brand(&id) {
            Ok(Some(brand)) => {
                let kit = brand
                    .kit_id
                    .as_deref()
                    .and_then(|kid| store.get_kit(kid).ok().flatten());
                Json(json!({
                    "kind": "brand",
                    "brand": brand,
                    "kit": kit,
                }))
                .into_response()
            }
            Ok(None) => api_error(StatusCode::NOT_FOUND, format!("brand not found: {id}")),
            Err(err) => api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        },
        "layout" => match store.get_layout(&id) {
            Ok(Some(layout)) => {
                let kit = layout
                    .kit_id
                    .as_deref()
                    .and_then(|kid| store.get_kit(kid).ok().flatten());
                let slots = extract_layout_slots(&layout.svg_content);
                Json(json!({
                    "kind": "layout",
                    "layout": layout,
                    "kit": kit,
                    "slots": slots,
                }))
                .into_response()
            }
            Ok(None) => api_error(StatusCode::NOT_FOUND, format!("layout not found: {id}")),
            Err(err) => api_error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        },
        other => api_error(
            StatusCode::BAD_REQUEST,
            format!("invalid design asset kind: {other} (expected kit, brand, or layout)"),
        ),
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
    use crate::store::{CreateProjectInput, ValidationStatus};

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
                    brand_id: None,
                })
                .expect("create project");
            store
                .upsert_slide(UpsertSlideInput {
                    project_id: proj.id.clone(),
                    page_index: 1,
                    title: Some("Cover".to_string()),
                    page_rhythm: Some(PageRhythm::Anchor),
                    layout_id: None,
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

    #[tokio::test]
    async fn security_guards_block_bad_origin_host_invalid_export_and_path_traversal() {
        let (app, project_id) = seeded_app();

        // 1. Disallowed Origin -> 403
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/projects")
                    .header(header::ORIGIN, "https://evil.example")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("origin check");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 2. Disallowed Host -> 403
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/projects")
                    .header(header::HOST, "evil.example:3030")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("host check");
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);

        // 3. Local Origin + Host -> 200
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/projects")
                    .header(header::HOST, "127.0.0.1:3030")
                    .header(header::ORIGIN, "http://127.0.0.1:3030")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("local check");
        assert_eq!(resp.status(), StatusCode::OK);

        // 4. Non-.pptx or path traversal in export output_path -> 400
        for bad_path in ["/tmp/evil.sh", "../escape.pptx"] {
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri(format!("/api/projects/{project_id}/export"))
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(json!({ "output_path": bad_path }).to_string()))
                        .expect("req"),
                )
                .await
                .expect("bad path");
            assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "path: {bad_path}");
        }

        // 5. Invalid slide blocks export (fail-closed)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/projects/{project_id}/slides/1"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({
                            "svg_content": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1280 720\"><script>alert(1)</script></svg>"
                        })
                        .to_string(),
                    ))
                    .expect("req"),
            )
            .await
            .expect("upsert invalid");
        assert_eq!(resp.status(), StatusCode::OK);

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/projects/{project_id}/export.pptx"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("download blocked");
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

        // 6. External local file <image href="/etc/hosts"> without project_dir blocks export
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/projects/{project_id}/slides/1"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({
                            "svg_content": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1280 720\"><image x=\"0\" y=\"0\" width=\"100\" height=\"100\" href=\"/etc/hosts\"/></svg>"
                        })
                        .to_string(),
                    ))
                    .expect("req"),
            )
            .await
            .expect("upsert image");
        assert_eq!(resp.status(), StatusCode::OK);

        let resp = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/projects/{project_id}/export.pptx"))
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("download image blocked");
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn rest_api_serves_design_assets_list_and_detail() {
        let (app, _) = seeded_app();

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/design-assets")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("list assets");
        assert_eq!(resp.status(), StatusCode::OK);
        let body = resp.into_body().collect().await.expect("body").to_bytes();
        let listed: serde_json::Value = serde_json::from_slice(&body).expect("json");
        assert!(!listed["kits"].as_array().unwrap().is_empty());
        assert_eq!(listed["brands"].as_array().unwrap().len(), 3);
        assert_eq!(listed["layouts"].as_array().unwrap().len(), 11);

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/design-assets/layout/builtin:cover-editorial")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("get layout detail");
        assert_eq!(resp.status(), StatusCode::OK);
        let body = resp.into_body().collect().await.expect("body").to_bytes();
        let detail: serde_json::Value = serde_json::from_slice(&body).expect("json");
        assert_eq!(detail["kind"], "layout");
        assert!(!detail["slots"].as_array().unwrap().is_empty());

        let resp = app
            .oneshot(
                Request::builder()
                    .uri("/api/design-assets/brand/builtin:editorial-light")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("get brand detail");
        assert_eq!(resp.status(), StatusCode::OK);
    }
}
