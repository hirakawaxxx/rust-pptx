use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand};
use serde_json::json;

use crate::pptx::{
    RoundtripOptions, SlideInput, export_project_to_file_with_roundtrip, roundtrip_pptx_file,
    write_minimal_pptx_file, write_pptx_from_svgs_with_options,
};
use crate::store::Store;
use crate::svg::{RenderOptions, render_svg_to_png, validate_svg};

#[derive(Debug, Parser)]
#[command(
    name = "rust-pptx",
    version,
    about = "CLI and MCP server for SVG-to-PPTX"
)]
pub struct Cli {
    /// Override SQLite database path (default: ~/.rust-pptx/store.db)
    #[arg(long, env = "RUST_PPTX_DB", global = true)]
    pub db: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Start the local Streamable HTTP MCP server on 127.0.0.1
    Serve {
        /// Port to listen on
        #[arg(long, default_value_t = 3000)]
        port: u16,
    },
    /// Start the MCP server over stdio (auto-starts one background Web UI server unless --no-web)
    Stdio {
        /// Port for the shared background Web UI server
        #[arg(long, default_value_t = 3000)]
        port: u16,
        /// Do not auto-start the background Web UI server
        #[arg(long)]
        no_web: bool,
    },
    /// Stop the background Web UI / HTTP MCP server started via PID file
    Stop,
    /// Update rust-pptx from GitHub Releases (or from main via cargo with --from-source)
    Update {
        /// Build and install latest main directly via `cargo install --git`
        #[arg(long)]
        from_source: bool,
    },
    /// Build a PPTX file from local SVGs or a stored project
    Build {
        /// Output path for the generated PPTX file
        #[arg(short, long)]
        output: PathBuf,
        /// Input SVG files (when omitted along with --project, generates a single blank 16:9 slide)
        #[arg(short, long, conflicts_with = "project")]
        input: Vec<PathBuf>,
        /// Project ID stored in the SQLite database
        #[arg(long, conflicts_with = "input")]
        project: Option<String>,
        /// Replace `<g data-pptx-replace-with="chart">` markers with editable native PowerPoint charts
        #[arg(long)]
        native_charts: bool,
        /// Existing PPTX file to use as a roundtrip base (preserves masters, themes, and untouched slides)
        #[arg(long)]
        base: Option<PathBuf>,
        /// Replace 1-based page(s) in `--base` with SVG file(s), formatted as `<page>=<path.svg>`
        #[arg(long, requires = "base")]
        replace: Vec<String>,
    },
    /// Validate one or more SVG files against the ppt-master contract
    Check {
        /// SVG file paths to validate
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Print validation results as JSON
        #[arg(long)]
        json: bool,
    },
    /// Render an SVG file to PNG using resvg
    Preview {
        /// Input SVG file path
        #[arg(short, long)]
        input: PathBuf,
        /// Output PNG file path
        #[arg(short, long)]
        output: PathBuf,
        /// Scale factor (default: 1.0)
        #[arg(long, default_value_t = 1.0)]
        scale: f32,
    },
    /// Inspect stored projects, slides, and export history
    Project {
        #[command(subcommand)]
        action: ProjectAction,
    },
}

#[derive(Debug, Subcommand)]
pub enum ProjectAction {
    /// List stored projects
    List,
    /// Show slides and export history for a project
    Show {
        /// Project ID
        project_id: String,
    },
    /// Show revision history for a specific slide page
    History {
        /// Project ID
        project_id: String,
        /// 1-based page index
        page_index: i64,
    },
}

pub async fn run(cli: Cli) -> Result<()> {
    let db_override = cli.db.as_deref();
    match cli.command {
        Command::Serve { port } => crate::mcp::serve_http(port, db_override).await,
        Command::Stdio { port, no_web } => {
            let web_port = (!no_web).then_some(port);
            crate::mcp::serve_stdio(db_override, web_port).await
        }
        Command::Stop => {
            if crate::mcp::stop_web_daemon(db_override)? {
                println!("Stopped background rust-pptx server");
            } else {
                println!("No running background rust-pptx server found");
            }
            Ok(())
        }
        Command::Update { from_source } => run_update(db_override, from_source),
        Command::Build {
            output,
            input,
            project,
            native_charts,
            base,
            replace,
        } => run_build(
            db_override,
            &output,
            &input,
            project.as_deref(),
            native_charts,
            base.as_deref(),
            &replace,
        ),
        Command::Check { files, json } => run_check(&files, json),
        Command::Preview {
            input,
            output,
            scale,
        } => run_preview(&input, &output, scale),
        Command::Project { action } => run_project(db_override, action),
    }
}

fn run_update(db_override: Option<&Path>, from_source: bool) -> Result<()> {
    const REPO_URL: &str = "https://github.com/hirakawaxxx/rust-pptx";

    if crate::mcp::stop_web_daemon(db_override)? {
        println!("Stopped background rust-pptx server before update");
    }

    if from_source {
        let status = std::process::Command::new("cargo")
            .args([
                "install",
                "--git",
                &format!("{REPO_URL}.git"),
                "--branch",
                "main",
                "--force",
            ])
            .status()
            .context("failed to run `cargo install`")?;
        if !status.success() {
            bail!("`cargo install` failed with status: {status}");
        }
        println!("Updated rust-pptx from main via cargo");
        return Ok(());
    }

    let (asset, bin_name) = current_release_asset()?;
    let download_url = format!("{REPO_URL}/releases/latest/download/{asset}");
    let tmp_dir = std::env::temp_dir().join(format!("rust-pptx-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir)?;
    let archive_path = tmp_dir.join(asset);

    // shortcut: shells out to OS-provided `curl` + `tar` to avoid adding HTTP/tar crates
    let dl = std::process::Command::new("curl")
        .args(["-fsSL", "-o"])
        .arg(&archive_path)
        .arg(&download_url)
        .status()
        .context("failed to invoke curl")?;
    if !dl.success() {
        let _ = std::fs::remove_dir_all(&tmp_dir);
        bail!(
            "failed to download {download_url} (no GitHub Release published yet? Try `rust-pptx update --from-source`)"
        );
    }

    let extract = std::process::Command::new("tar")
        .args(["-xf"])
        .arg(&archive_path)
        .arg("-C")
        .arg(&tmp_dir)
        .status()
        .context("failed to invoke tar")?;
    if !extract.success() {
        let _ = std::fs::remove_dir_all(&tmp_dir);
        bail!(
            "failed to extract release archive {}",
            archive_path.display()
        );
    }

    let extracted_bin = tmp_dir.join(bin_name);
    if !extracted_bin.exists() {
        let _ = std::fs::remove_dir_all(&tmp_dir);
        bail!("release archive did not contain {bin_name}");
    }

    let current_exe = std::env::current_exe().context("failed to locate current executable")?;
    let staged = current_exe.with_extension("new");
    std::fs::copy(&extracted_bin, &staged)?;
    #[cfg(windows)]
    {
        let backup = current_exe.with_extension("old");
        let _ = std::fs::remove_file(&backup);
        std::fs::rename(&current_exe, &backup)?;
    }
    std::fs::rename(&staged, &current_exe)?;
    let _ = std::fs::remove_dir_all(&tmp_dir);

    println!(
        "Updated {} from GitHub Releases ({asset})",
        current_exe.display()
    );
    Ok(())
}

fn current_release_asset() -> Result<(&'static str, &'static str)> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Ok(("rust-pptx-aarch64-apple-darwin.tar.gz", "rust-pptx")),
        ("macos", "x86_64") => Ok(("rust-pptx-x86_64-apple-darwin.tar.gz", "rust-pptx")),
        ("linux", "x86_64") => Ok(("rust-pptx-x86_64-unknown-linux-gnu.tar.gz", "rust-pptx")),
        ("windows", "x86_64") => Ok(("rust-pptx-x86_64-pc-windows-msvc.zip", "rust-pptx.exe")),
        (os, arch) => bail!(
            "no prebuilt release archive for {os}/{arch}; use `rust-pptx update --from-source`"
        ),
    }
}

fn run_build(
    db_override: Option<&Path>,
    output: &Path,
    input: &[PathBuf],
    project_id: Option<&str>,
    native_charts: bool,
    base: Option<&Path>,
    replace: &[String],
) -> Result<()> {
    if let Some(project_id) = project_id {
        if !replace.is_empty() {
            bail!("--replace cannot be combined with --project");
        }
        let store = Store::open_or_default(db_override)?;
        let base_str = base.map(|p| p.display().to_string());
        let record = export_project_to_file_with_roundtrip(
            &store,
            project_id,
            &output.display().to_string(),
            native_charts,
            base_str.as_deref(),
        )?;
        println!(
            "Exported {} slide(s) from project {} to {}",
            record.slide_count, project_id, record.output_path
        );
        return Ok(());
    }

    if let Some(base_path) = base {
        let mut replacements = Vec::with_capacity(replace.len());
        for spec in replace {
            let (page_str, path_str) = spec.split_once('=').ok_or_else(|| {
                anyhow!("invalid --replace value {spec:?}; expected <page>=<svg>")
            })?;
            let page: usize = page_str
                .trim()
                .parse()
                .with_context(|| format!("invalid page index in --replace {spec:?}"))?;
            let svg = read_and_validate_svg(Path::new(path_str.trim()))?;
            replacements.push((
                page,
                SlideInput {
                    svg,
                    speaker_notes: None,
                },
            ));
        }
        let mut appends = Vec::with_capacity(input.len());
        for svg_path in input {
            let svg = read_and_validate_svg(svg_path)?;
            appends.push(SlideInput {
                svg,
                speaker_notes: None,
            });
        }
        roundtrip_pptx_file(
            base_path,
            output,
            &RoundtripOptions {
                replacements,
                appends,
                allowed_base_dir: None,
                native_charts,
            },
        )?;
        println!(
            "Roundtripped {} -> {} ({} replaced, {} appended)",
            base_path.display(),
            output.display(),
            replace.len(),
            input.len()
        );
        return Ok(());
    }

    if input.is_empty() {
        write_minimal_pptx_file(output)?;
        println!("Wrote minimal 16:9 PPTX to {}", output.display());
        return Ok(());
    }

    let mut slides = Vec::with_capacity(input.len());
    for svg_path in input {
        let svg = read_and_validate_svg(svg_path)?;
        slides.push(SlideInput {
            svg,
            speaker_notes: None,
        });
    }

    write_pptx_from_svgs_with_options(&slides, output, native_charts)?;
    println!(
        "Built PPTX with {} slide(s) at {}",
        slides.len(),
        output.display()
    );
    Ok(())
}

fn read_and_validate_svg(svg_path: &Path) -> Result<String> {
    let svg = std::fs::read_to_string(svg_path)
        .with_context(|| format!("failed to read SVG file: {}", svg_path.display()))?;
    let report = validate_svg(&svg);
    if !report.valid {
        bail!(
            "SVG validation failed for {}: {:?}",
            svg_path.display(),
            report.errors
        );
    }
    Ok(svg)
}

fn run_check(files: &[PathBuf], as_json: bool) -> Result<()> {
    let mut results = Vec::with_capacity(files.len());
    let mut failed = 0usize;

    for path in files {
        let svg = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read SVG file: {}", path.display()))?;
        let report = validate_svg(&svg);
        if !report.valid {
            failed += 1;
        }
        results.push((path, report));
    }

    if as_json {
        let payload: Vec<serde_json::Value> = results
            .iter()
            .map(|(path, report)| {
                json!({
                    "file": path.display().to_string(),
                    "valid": report.valid,
                    "view_box": report.view_box,
                    "errors": report.errors,
                    "warnings": report.warnings,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&payload)?);
    } else {
        for (path, report) in &results {
            if report.valid {
                println!("OK    {}", path.display());
            } else {
                println!("FAIL  {}", path.display());
                for err in &report.errors {
                    println!("  - [{}] {}", err.code, err.message);
                }
            }
            for warn in &report.warnings {
                println!("  ! [{}] {}", warn.code, warn.message);
            }
        }
    }

    if failed > 0 {
        bail!("{failed} of {} SVG file(s) failed validation", files.len());
    }
    Ok(())
}

fn run_preview(input: &Path, output: &Path, scale: f32) -> Result<()> {
    let svg = std::fs::read_to_string(input)
        .with_context(|| format!("failed to read SVG file: {}", input.display()))?;
    let rendered = render_svg_to_png(
        &svg,
        &RenderOptions {
            scale,
            load_system_fonts: true,
        },
    )?;

    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create output directory: {}", parent.display()))?;
    }
    std::fs::write(output, &rendered.bytes)
        .with_context(|| format!("failed to write PNG file: {}", output.display()))?;

    println!(
        "Rendered {} -> {} ({}x{} px, {} bytes)",
        input.display(),
        output.display(),
        rendered.width,
        rendered.height,
        rendered.bytes.len()
    );
    Ok(())
}

fn run_project(db_override: Option<&Path>, action: ProjectAction) -> Result<()> {
    let store = Store::open_or_default(db_override)?;

    match action {
        ProjectAction::List => {
            let projects = store.list_projects()?;
            if projects.is_empty() {
                println!("No projects found.");
                return Ok(());
            }
            for p in projects {
                println!(
                    "{}  {}  [{}]  updated={}",
                    p.id, p.name, p.canvas_format, p.updated_at
                );
            }
        }
        ProjectAction::Show { project_id } => {
            let project = store
                .get_project(&project_id)?
                .ok_or_else(|| anyhow!("project not found: {project_id}"))?;
            let slides = store.list_slides(&project_id)?;
            let exports = store.list_exports(&project_id)?;

            println!("Project: {} ({})", project.name, project.id);
            println!("Canvas:  {}", project.canvas_format);
            if let Some(dir) = &project.project_dir {
                println!("Dir:     {dir}");
            }
            println!("Slides ({}):", slides.len());
            for item in slides {
                println!(
                    "  - Page {} | rev {} | {} | {}",
                    item.slide.page_index,
                    item.revision.revision_no,
                    item.revision.validation_status.as_str(),
                    item.slide.title.as_deref().unwrap_or("(untitled)")
                );
            }
            println!("Exports ({}):", exports.len());
            for ex in exports {
                println!(
                    "  - {} | {} slide(s) | {}",
                    ex.exported_at, ex.slide_count, ex.output_path
                );
            }
        }
        ProjectAction::History {
            project_id,
            page_index,
        } => {
            let current = store.get_slide(&project_id, page_index)?.ok_or_else(|| {
                anyhow!("slide not found: project={project_id}, page={page_index}")
            })?;
            let revisions = store.list_slide_revisions(&current.slide.id)?;
            println!(
                "History for project={} page={} (active rev {}):",
                project_id, page_index, current.revision.revision_no
            );
            for rev in revisions {
                let active_marker = if rev.id == current.revision.id {
                    "*"
                } else {
                    " "
                };
                println!(
                    " {active_marker} rev {:>2} | {:<9} | {} | {}",
                    rev.revision_no,
                    rev.validation_status.as_str(),
                    rev.created_at,
                    rev.change_summary.as_deref().unwrap_or("-")
                );
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{CreateProjectInput, UpsertSlideInput, ValidationStatus};

    fn unique_temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rust-pptx-cli-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("epoch")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn parses_serve_default_port() {
        let cli = Cli::try_parse_from(["rust-pptx", "serve"]).expect("parse serve");
        match cli.command {
            Command::Serve { port } => assert_eq!(port, 3000),
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[tokio::test]
    async fn runs_check_preview_build_and_project_subcommands() {
        let dir = unique_temp_dir("subcommands");
        let valid_svg_path = dir.join("slide1.svg");
        let invalid_svg_path = dir.join("bad.svg");
        let png_path = dir.join("slide1.png");
        let pptx_from_svg = dir.join("from_svg.pptx");
        let pptx_from_db = dir.join("from_db.pptx");
        let db_path = dir.join("store.db");

        let valid_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><rect x="0" y="0" width="1280" height="720" fill="#0F172A"/><circle cx="640" cy="360" r="80" fill="#38BDF8"/></svg>"##;
        let invalid_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><script>alert(1)</script></svg>"#;
        std::fs::write(&valid_svg_path, valid_svg).expect("write valid svg");
        std::fs::write(&invalid_svg_path, invalid_svg).expect("write invalid svg");

        // check valid -> Ok
        let cli = Cli::try_parse_from(["rust-pptx", "check", valid_svg_path.to_str().unwrap()])
            .expect("parse check");
        run(cli).await.expect("check valid svg");

        // check invalid -> Err
        let cli = Cli::try_parse_from(["rust-pptx", "check", invalid_svg_path.to_str().unwrap()])
            .expect("parse bad check");
        assert!(run(cli).await.is_err());

        // preview -> generates PNG
        let cli = Cli::try_parse_from([
            "rust-pptx",
            "preview",
            "--input",
            valid_svg_path.to_str().unwrap(),
            "--output",
            png_path.to_str().unwrap(),
            "--scale",
            "0.25",
        ])
        .expect("parse preview");
        run(cli).await.expect("run preview");
        let png_bytes = std::fs::read(&png_path).expect("read png");
        assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        // build from local SVG -> generates PPTX
        let cli = Cli::try_parse_from([
            "rust-pptx",
            "build",
            "--input",
            valid_svg_path.to_str().unwrap(),
            "--output",
            pptx_from_svg.to_str().unwrap(),
        ])
        .expect("parse build from svg");
        run(cli).await.expect("run build from svg");
        assert!(
            std::fs::read(&pptx_from_svg)
                .expect("read pptx")
                .starts_with(b"PK\x03\x04")
        );

        // Seed DB project & slide, then test `build --project` and `project list/show/history`
        let project_id = {
            let mut store = Store::open(&db_path).expect("open db");
            let proj = store
                .create_project(CreateProjectInput {
                    name: "CLI Deck".to_string(),
                    project_dir: None,
                    canvas_format: "16:9".to_string(),
                    design_spec: None,
                    brand_id: None,
                })
                .expect("create project");
            store
                .upsert_slide(UpsertSlideInput {
                    project_id: proj.id.clone(),
                    page_index: 1,
                    title: Some("Slide 1".to_string()),
                    page_rhythm: None,
                    layout_id: None,
                    svg_content: valid_svg.to_string(),
                    speaker_notes: Some("CLI note".to_string()),
                    validation_status: ValidationStatus::Valid,
                    validation_errors_json: None,
                    change_summary: Some("seed".to_string()),
                })
                .expect("upsert slide");
            proj.id
        };

        let cli = Cli::try_parse_from([
            "rust-pptx",
            "--db",
            db_path.to_str().unwrap(),
            "build",
            "--project",
            &project_id,
            "--output",
            pptx_from_db.to_str().unwrap(),
        ])
        .expect("parse build from project");
        run(cli).await.expect("run build from project");
        assert!(
            std::fs::read(&pptx_from_db)
                .expect("read db pptx")
                .starts_with(b"PK\x03\x04")
        );

        for args in [
            vec![
                "rust-pptx",
                "--db",
                db_path.to_str().unwrap(),
                "project",
                "list",
            ],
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
        ] {
            let cli = Cli::try_parse_from(args).expect("parse project subcommand");
            run(cli).await.expect("run project subcommand");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
