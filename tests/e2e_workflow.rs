use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use clap::Parser;
use http_body_util::BodyExt;
use quick_xml::Reader;
use quick_xml::events::Event;
use resvg::usvg::fontdb;
use rust_pptx::cli::{Cli, run as run_cli};
use rust_pptx::mcp::{
    AppState, RESOURCE_SVG_CONTRACT_URI, build_router, default_streamable_http_config,
};
use rust_pptx::store::Store;
use serde_json::{Value, json};
use tower::ServiceExt;
use zip::ZipArchive;

// 1x1 red PNG
const TINY_PNG_B64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";

fn unique_temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "rust-pptx-e2e-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("epoch")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

async fn post_mcp(app: &Router, body: Value) -> (StatusCode, Value) {
    let req = Request::builder()
        .method("POST")
        .uri("/mcp")
        .header(header::HOST, "127.0.0.1:3000")
        .header(header::ORIGIN, "http://127.0.0.1:3000")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, "application/json, text/event-stream")
        .body(Body::from(body.to_string()))
        .expect("build mcp request");

    let resp = app.clone().oneshot(req).await.expect("send mcp request");
    let status = resp.status();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("read body")
        .to_bytes();
    let parsed = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
    (status, parsed)
}

fn verify_pptx_archive(path: &PathBuf) -> ZipArchive<Cursor<Vec<u8>>> {
    let bytes = std::fs::read(path).expect("read generated pptx");
    assert!(bytes.starts_with(b"PK\x03\x04"), "must be a valid ZIP");

    let mut archive = ZipArchive::new(Cursor::new(bytes)).expect("open pptx zip");
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).expect("zip entry");
        let name = entry.name().expect("zip entry name").into_owned();
        if name.starts_with("ppt/media/") {
            continue;
        }
        let mut xml = String::new();
        entry
            .read_to_string(&mut xml)
            .unwrap_or_else(|e| panic!("failed reading {name}: {e}"));
        let mut reader = Reader::from_str(&xml);
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Eof) => break,
                Ok(_) => buf.clear(),
                Err(err) => panic!("malformed XML in {name}: {err}"),
            }
        }
    }
    archive
}

#[tokio::test]
async fn mcp_to_pptx_and_cli_shared_db_e2e_workflow() {
    let work_dir = unique_temp_dir("workflow");
    let db_path = work_dir.join("store.db");
    let mcp_pptx_path = work_dir.join("mcp_output.pptx");
    let cli_pptx_path = work_dir.join("cli_output.pptx");

    // Start MCP router backed by a real WAL-mode SQLite file
    let store = Store::open(&db_path).expect("open file store");
    let state = Arc::new(AppState::new(store, Arc::new(fontdb::Database::new())));
    let app = build_router(state, default_streamable_http_config());

    // 1. Handshake + fetch prompts & SVG contract resource
    let (status, init) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "e2e-client", "version": "1.0.0" }
            }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "initialize: {init}");

    let (status, contract) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "resources/read",
            "params": { "uri": RESOURCE_SVG_CONTRACT_URI }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        contract["result"]["contents"][0]["text"]
            .as_str()
            .expect("contract text")
            .contains("1280 x 720")
    );

    // 2. Create project
    let (status, created) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "create_project",
                "arguments": {
                    "name": "Q4 Architecture Review",
                    "canvas_format": "16:9",
                    "design_spec": "# Design Spec\n- Theme: dark navy"
                }
            }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "create_project: {created}");
    let project_id = created["result"]["structuredContent"]["project_id"]
        .as_str()
        .expect("project_id")
        .to_string();

    // 3. Upsert slide 1 with an invalid SVG first (verify fail-closed validation)
    let (status, bad_upsert) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "upsert_slide",
                "arguments": {
                    "project_id": project_id,
                    "page_index": 1,
                    "title": "Cover",
                    "svg_content": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1280 720\"><script>alert(1)</script></svg>",
                    "change_summary": "initial broken draft"
                }
            }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "bad_upsert: {bad_upsert}");
    assert_eq!(bad_upsert["result"]["structuredContent"]["valid"], false);
    assert_eq!(
        bad_upsert["result"]["structuredContent"]["validation_status"],
        "invalid"
    );
    assert_eq!(bad_upsert["result"]["structuredContent"]["revision_no"], 1);

    // 4. Fix slide 1 (gradient + card + text + embedded image + speaker notes) -> revision 2
    let slide1_svg = format!(
        r##"
        <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
          <defs>
            <linearGradient id="hero" x1="0%" y1="0%" x2="100%" y2="100%">
              <stop offset="0%" stop-color="#0F172A"/>
              <stop offset="100%" stop-color="#1E3A8A"/>
            </linearGradient>
          </defs>
          <rect x="0" y="0" width="1280" height="720" fill="url(#hero)"/>
          <rect x="80" y="120" width="600" height="220" rx="16" fill="#1E293B" stroke="#38BDF8" stroke-width="2"/>
          <text x="110" y="200" font-size="36" font-weight="bold" fill="#FFFFFF">Q4 Architecture Review</text>
          <image x="900" y="140" width="220" height="220" href="data:image/png;base64,{TINY_PNG_B64}"/>
        </svg>
        "##
    );
    let (status, fixed_upsert) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "upsert_slide",
                "arguments": {
                    "project_id": project_id,
                    "page_index": 1,
                    "svg_content": slide1_svg,
                    "speaker_notes": "Opening remarks for Q4 review.",
                    "change_summary": "fixed disallowed script and added hero layout"
                }
            }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "fixed_upsert: {fixed_upsert}");
    assert_eq!(fixed_upsert["result"]["structuredContent"]["valid"], true);
    assert_eq!(
        fixed_upsert["result"]["structuredContent"]["revision_no"],
        2
    );

    // 5. Upsert slide 2 (path + ellipse + speaker notes)
    let slide2_svg = r##"
        <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
          <rect x="0" y="0" width="1280" height="720" fill="#FFFFFF"/>
          <ellipse cx="320" cy="360" rx="140" ry="90" fill="#22C55E"/>
          <path d="M 540 260 L 1060 260 C 1100 260, 1100 460, 1060 460 L 540 460 Z" fill="#F97316"/>
          <text x="640" y="640" font-size="24" text-anchor="middle" fill="#0F172A">Architecture Flow</text>
        </svg>
    "##;
    let (status, page2_upsert) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "upsert_slide",
                "arguments": {
                    "project_id": project_id,
                    "page_index": 2,
                    "title": "Flow",
                    "svg_content": slide2_svg,
                    "speaker_notes": "Explain the end-to-end architecture flow."
                }
            }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "page2_upsert: {page2_upsert}");
    assert_eq!(page2_upsert["result"]["structuredContent"]["valid"], true);

    // 6. Visual preview via resvg
    let (status, preview) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "preview_slide",
                "arguments": { "project_id": project_id, "page_index": 1, "scale": 0.25 }
            }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "preview: {preview}");
    let img_b64 = preview["result"]["content"]
        .as_array()
        .expect("content array")
        .iter()
        .find(|item| item["type"] == "image")
        .and_then(|item| item["data"].as_str())
        .expect("base64 png");
    let png_bytes = BASE64_STANDARD.decode(img_b64).expect("decode png");
    assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

    // 7. Inspect project_status resource
    let (status, status_res) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 8,
            "method": "resources/read",
            "params": { "uri": format!("rust-pptx://projects/{project_id}/status") }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let status_json: Value = serde_json::from_str(
        status_res["result"]["contents"][0]["text"]
            .as_str()
            .expect("status text"),
    )
    .expect("parse status json");
    assert_eq!(status_json["slides"].as_array().expect("slides").len(), 2);
    assert_eq!(status_json["slides"][0]["revision_no"], 2);
    assert_eq!(status_json["slides"][0]["validation_status"], "valid");

    // 8. Export PPTX via MCP tool and validate generated archive
    let (status, exported) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 9,
            "method": "tools/call",
            "params": {
                "name": "export_pptx",
                "arguments": {
                    "project_id": project_id,
                    "output_path": mcp_pptx_path.display().to_string()
                }
            }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "export_pptx: {exported}");
    assert_eq!(exported["result"]["structuredContent"]["slide_count"], 2);

    let mut archive = verify_pptx_archive(&mcp_pptx_path);
    assert!(archive.by_name("ppt/slides/slide1.xml").is_ok());
    assert!(archive.by_name("ppt/slides/slide2.xml").is_ok());
    assert!(archive.by_name("ppt/media/slide1_img1.png").is_ok());
    assert!(archive.by_name("ppt/notesSlides/notesSlide1.xml").is_ok());
    assert!(archive.by_name("ppt/notesSlides/notesSlide2.xml").is_ok());

    // 9. Verify CLI can concurrently read the same WAL SQLite DB and rebuild PPTX
    for args in [
        vec![
            "rust-pptx",
            "--db",
            db_path.to_str().unwrap(),
            "project",
            "show",
            &project_id,
        ],
        vec![
            "rust-pptx",
            "--db",
            db_path.to_str().unwrap(),
            "project",
            "history",
            &project_id,
            "1",
        ],
        vec![
            "rust-pptx",
            "--db",
            db_path.to_str().unwrap(),
            "build",
            "--project",
            &project_id,
            "--output",
            cli_pptx_path.to_str().unwrap(),
        ],
    ] {
        let cli = Cli::try_parse_from(args).expect("parse cli");
        run_cli(cli).await.expect("run cli against shared db");
    }

    let _ = verify_pptx_archive(&cli_pptx_path);

    // Verify both MCP and CLI exports were recorded in SQLite
    let verify_store = Store::open(&db_path).expect("reopen store");
    let exports = verify_store
        .list_exports(&project_id)
        .expect("list exports");
    assert_eq!(exports.len(), 2);

    let _ = std::fs::remove_dir_all(&work_dir);
}

#[tokio::test]
async fn mcp_and_web_ui_rest_api_share_live_state() {
    let work_dir = unique_temp_dir("mcp-web-live");
    let db_path = work_dir.join("store.db");
    let store = Store::open(&db_path).expect("open store");
    let state = Arc::new(AppState::new(store, Arc::new(fontdb::Database::new())));
    let app = build_router(state, default_streamable_http_config());

    // 1. Verify GET / serves the embedded cyberpunk lab Web UI
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("get /");
    assert_eq!(resp.status(), StatusCode::OK);
    let html = String::from_utf8(
        resp.into_body()
            .collect()
            .await
            .expect("html")
            .to_bytes()
            .to_vec(),
    )
    .expect("utf-8");
    assert!(html.contains("RUST-PPTX // LAB-01"));

    // 2. Create project & slide via MCP (/mcp)
    let (status, created) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "create_project",
                "arguments": { "name": "Lab Shared Deck", "design_spec": "# Shared Spec" }
            }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let project_id = created["result"]["structuredContent"]["project_id"]
        .as_str()
        .expect("project_id")
        .to_string();

    let valid_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><rect width="1280" height="720" fill="#0B0A09"/><rect x="80" y="80" width="56" height="6" fill="#FF5E1A"/></svg>"##;
    let (status, _) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "upsert_slide",
                "arguments": {
                    "project_id": project_id,
                    "page_index": 1,
                    "title": "Lab Cover",
                    "svg_content": valid_svg,
                    "speaker_notes": "Created via MCP"
                }
            }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 3. Immediately visible in Web UI Home API (GET /api/projects)
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/projects")
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("get /api/projects");
    assert_eq!(resp.status(), StatusCode::OK);
    let list_json: Value =
        serde_json::from_slice(&resp.into_body().collect().await.expect("body").to_bytes())
            .expect("json");
    assert_eq!(list_json["projects"][0]["name"], "Lab Shared Deck");
    assert_eq!(list_json["projects"][0]["slide_count"], 1);
    assert_eq!(list_json["projects"][0]["invalid_count"], 0);

    // 4. Mutate via Web UI REST API (introduce invalid SVG -> rollback -> preview -> download PPTX)
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/projects/{project_id}/slides/1"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "svg_content": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1280 720\"><foreignObject/></svg>",
                        "change_summary": "web invalid edit"
                    })
                    .to_string(),
                ))
                .expect("req"),
        )
        .await
        .expect("post slide");
    assert_eq!(resp.status(), StatusCode::OK);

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
        .expect("preview png");
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(
        resp.into_body()
            .collect()
            .await
            .expect("png")
            .to_bytes()
            .starts_with(b"\x89PNG\r\n\x1a\n")
    );

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/projects/{project_id}/export.pptx"))
                .body(Body::empty())
                .expect("req"),
        )
        .await
        .expect("export pptx");
    assert_eq!(resp.status(), StatusCode::OK);
    let pptx_bytes = resp.into_body().collect().await.expect("pptx").to_bytes();
    assert!(pptx_bytes.starts_with(b"PK\x03\x04"));

    // 5. Confirm MCP resource reflects the rolled-back valid state
    let (status, mcp_status) = post_mcp(
        &app,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "resources/read",
            "params": { "uri": format!("rust-pptx://projects/{project_id}/status") }
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let status_json: Value = serde_json::from_str(
        mcp_status["result"]["contents"][0]["text"]
            .as_str()
            .expect("status text"),
    )
    .expect("json");
    assert_eq!(status_json["slides"][0]["revision_no"], 1);
    assert_eq!(status_json["slides"][0]["validation_status"], "valid");

    let _ = std::fs::remove_dir_all(&work_dir);
}
