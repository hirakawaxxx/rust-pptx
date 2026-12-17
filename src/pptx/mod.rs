pub mod chart;
pub mod drawingml;
pub mod import_kit;
pub mod roundtrip;
pub mod table;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use serde_json::json;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::store::{ExportRecord, RecordExportInput, SlideWithRevision, Store, ValidationStatus};
use chart::EmbeddedChart;

pub use drawingml::{ConvertedSlide, EmbeddedImage, ExternalHyperlink, svg_to_slide};
pub use roundtrip::{RoundtripOptions, roundtrip_pptx_bytes, roundtrip_pptx_file};

/// Standard 16:9 slide width in EMU (1280px * 9525 EMU/px).
pub const SLIDE_WIDTH_16_9_EMU: u64 = 12_192_000;
/// Standard 16:9 slide height in EMU (720px * 9525 EMU/px).
pub const SLIDE_HEIGHT_16_9_EMU: u64 = 6_858_000;
/// Standard notes slide width in EMU (7.5 in).
pub const NOTES_WIDTH_EMU: u64 = 6_858_000;
/// Standard notes slide height in EMU (10 in).
pub const NOTES_HEIGHT_EMU: u64 = 9_144_000;

pub(crate) const NS_CONTENT_TYPES: &str =
    "http://schemas.openxmlformats.org/package/2006/content-types";
pub(crate) const NS_PACKAGE_RELS: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships";
pub(crate) const NS_DRAWINGML: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
pub(crate) const NS_DOC_RELS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(crate) const NS_PRESENTATIONML: &str =
    "http://schemas.openxmlformats.org/presentationml/2006/main";

pub(crate) const CT_SLIDE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
pub(crate) const CT_XLSX: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

const REL_OFFICE_DOCUMENT: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
const REL_CORE_PROPERTIES: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const REL_EXTENDED_PROPERTIES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";
const REL_SLIDE_MASTER: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster";
const REL_SLIDE_LAYOUT: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
const REL_SLIDE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
const REL_NOTES_SLIDE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide";
const REL_NOTES_MASTER: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const REL_HYPERLINK: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const REL_THEME: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
const REL_PRES_PROPS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps";
const REL_VIEW_PROPS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps";
const REL_TABLE_STYLES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles";

/// Slide payload used to build a multi-slide PPTX deck.
#[derive(Debug, Clone)]
pub struct SlideInput {
    pub svg: String,
    pub speaker_notes: Option<String>,
}

struct PreparedSlide {
    converted: ConvertedSlide,
    notes: Option<String>,
}

/// Builds a minimal valid 16:9 PPTX archive containing a single blank slide.
pub fn build_minimal_pptx_bytes() -> Result<Vec<u8>> {
    let mut cursor = Cursor::new(Vec::new());
    let blank = svg_to_slide(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"/>"#,
        1,
        None,
        false,
        &mut 1,
    )?;
    let slides = vec![PreparedSlide {
        converted: blank,
        notes: None,
    }];
    write_pptx_with_prepared_slides(&mut cursor, slides)?;
    Ok(cursor.into_inner())
}

/// Writes a minimal valid 16:9 PPTX archive containing a single blank slide to `output_path`.
pub fn write_minimal_pptx_file(output_path: &Path) -> Result<()> {
    let bytes = build_minimal_pptx_bytes()?;
    write_bytes_to_file(output_path, &bytes)
}

/// Converts SVG slides into a 16:9 PPTX archive with native DrawingML shapes, embedded images,
/// gradients, and speaker notes. Local `<image>` files are embedded only when strictly inside
/// `allowed_base_dir`; `native_charts` turns chart marker groups into native PowerPoint charts.
pub fn build_pptx_from_svgs(
    slides: &[SlideInput],
    allowed_base_dir: Option<&Path>,
    native_charts: bool,
) -> Result<Vec<u8>> {
    if slides.is_empty() {
        bail!("at least one slide is required to build a PPTX");
    }

    let mut prepared = Vec::with_capacity(slides.len());
    let mut next_chart_index = 1usize;
    for (idx, slide) in slides.iter().enumerate() {
        let converted = svg_to_slide(
            &slide.svg,
            idx + 1,
            allowed_base_dir,
            native_charts,
            &mut next_chart_index,
        )
        .with_context(|| format!("failed to convert slide {} SVG to DrawingML", idx + 1))?;
        let notes = slide
            .speaker_notes
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        prepared.push(PreparedSlide { converted, notes });
    }

    let mut cursor = Cursor::new(Vec::new());
    write_pptx_with_prepared_slides(&mut cursor, prepared)?;
    Ok(cursor.into_inner())
}

/// Converts SVG slides to a 16:9 PPTX file with optional native charts and writes it to `output_path`.
pub fn write_pptx_from_svgs(
    slides: &[SlideInput],
    output_path: &Path,
    native_charts: bool,
) -> Result<()> {
    let bytes = build_pptx_from_svgs(slides, None, native_charts)?;
    write_bytes_to_file(output_path, &bytes)
}

/// Validates that an export destination path is a `.pptx` file without parent traversal (`..`)
/// and stays within allowed directory boundaries when `project_dir` is configured.
pub fn validate_export_output_path(raw: &str, project_dir: Option<&str>) -> Result<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("output_path must not be empty");
    }

    let path = PathBuf::from(trimmed);
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        bail!("output_path must not contain parent directory traversal ('..'): {trimmed}");
    }

    let is_pptx = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pptx"));
    if !is_pptx {
        bail!("output_path must have a .pptx extension: {trimmed}");
    }

    if let Some(base_str) = project_dir.filter(|s| !s.trim().is_empty()) {
        let base_path = Path::new(base_str);
        let temp_dir = std::env::temp_dir();
        let allowed_roots: Vec<PathBuf> = [base_path.to_path_buf(), temp_dir]
            .into_iter()
            .map(|p| p.canonicalize().unwrap_or(p))
            .collect();

        let candidate = if path.is_absolute() {
            path.clone()
        } else {
            base_path.join(&path)
        };
        let normalized_parent = candidate
            .parent()
            .map(|p| p.canonicalize().unwrap_or_else(|_| p.to_path_buf()))
            .unwrap_or_else(|| candidate.clone());

        if !allowed_roots
            .iter()
            .any(|root| normalized_parent.starts_with(root))
        {
            bail!(
                "output_path must be inside project_dir ({base_str}) or temp directory: {trimmed}"
            );
        }
        return Ok(candidate);
    }

    Ok(path)
}

/// Enforces the fail-closed policy: refuses export if any slide is invalid.
pub fn ensure_slides_valid(slides: &[SlideWithRevision]) -> Result<()> {
    if slides.is_empty() {
        bail!("no slides found for project");
    }
    let invalid_pages: Vec<String> = slides
        .iter()
        .filter(|s| s.revision.validation_status == ValidationStatus::Invalid)
        .map(|s| s.slide.page_index.to_string())
        .collect();
    if !invalid_pages.is_empty() {
        bail!(
            "cannot export PPTX: invalid SVG on page(s): {}",
            invalid_pages.join(", ")
        );
    }
    Ok(())
}

fn project_dir_for_export(store: &Store, project_id: &str) -> Result<Option<String>> {
    let project = store
        .get_project(project_id)?
        .ok_or_else(|| anyhow!("project not found: {project_id}"))?;
    Ok(project.project_dir)
}

/// Loads a project's slides for export, refusing if any slide is invalid (fail-closed).
fn exportable_slides(
    store: &Store,
    project_id: &str,
) -> Result<(Vec<SlideWithRevision>, Vec<SlideInput>)> {
    let slides = store.list_slides(project_id)?;
    ensure_slides_valid(&slides)?;
    let inputs = slides
        .iter()
        .map(|item| SlideInput {
            svg: item.revision.svg_content.clone(),
            speaker_notes: item.revision.speaker_notes.clone(),
        })
        .collect();
    Ok((slides, inputs))
}

fn record_export(
    store: &Store,
    project_id: &str,
    export_dir: String,
    output_path: String,
    slides: &[SlideWithRevision],
) -> Result<ExportRecord> {
    store.record_export(RecordExportInput {
        project_id: project_id.to_string(),
        export_dir,
        output_path,
        slide_count: slides.len() as i64,
        revision_snapshot_json: build_revision_snapshot_json(slides),
    })
}

/// Shared export helper: validates all slides (fail-closed), builds PPTX bytes, and records history.
pub fn export_project_to_bytes(
    store: &Store,
    project_id: &str,
    export_dir_label: &str,
    output_path_label: &str,
) -> Result<(Vec<u8>, ExportRecord)> {
    let project_dir = project_dir_for_export(store, project_id)?;
    let (slides, inputs) = exportable_slides(store, project_id)?;
    let bytes = build_pptx_from_svgs(&inputs, project_dir.as_deref().map(Path::new), false)?;
    let record = record_export(
        store,
        project_id,
        export_dir_label.to_string(),
        output_path_label.to_string(),
        &slides,
    )?;
    Ok((bytes, record))
}

/// Shared export helper: validates output path & slides, writes PPTX to disk (optionally with
/// native charts, or appended to a base PPTX), and records history.
pub fn export_project_to_file(
    store: &Store,
    project_id: &str,
    raw_output_path: &str,
    native_charts: bool,
    raw_base_pptx: Option<&str>,
) -> Result<ExportRecord> {
    let project_dir = project_dir_for_export(store, project_id)?;
    let safe_path = validate_export_output_path(raw_output_path, project_dir.as_deref())?;
    let (slides, inputs) = exportable_slides(store, project_id)?;
    let base_dir = project_dir.as_deref().map(Path::new);

    if let Some(raw_base) = raw_base_pptx.filter(|s| !s.trim().is_empty()) {
        let safe_base = validate_export_output_path(raw_base, project_dir.as_deref())?;
        roundtrip_pptx_file(
            &safe_base,
            &safe_path,
            &RoundtripOptions {
                replacements: Vec::new(),
                appends: inputs,
                allowed_base_dir: base_dir.map(Path::to_path_buf),
                native_charts,
            },
        )?;
    } else {
        let bytes = build_pptx_from_svgs(&inputs, base_dir, native_charts)?;
        write_bytes_to_file(&safe_path, &bytes)?;
    }

    let export_dir = safe_path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    record_export(
        store,
        project_id,
        export_dir,
        safe_path.display().to_string(),
        &slides,
    )
}

fn build_revision_snapshot_json(slides: &[SlideWithRevision]) -> String {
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

fn write_bytes_to_file(output_path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create output directory: {}", parent.display()))?;
    }

    let mut file = File::create(output_path)
        .with_context(|| format!("failed to create PPTX file: {}", output_path.display()))?;
    file.write_all(bytes)?;
    file.flush()?;
    Ok(())
}

fn write_pptx_with_prepared_slides<W: Write + std::io::Seek>(
    writer: W,
    slides: Vec<PreparedSlide>,
) -> Result<()> {
    let slide_count = slides.len();
    let notes_indices: Vec<usize> = slides
        .iter()
        .enumerate()
        .filter_map(|(idx, s)| s.notes.as_ref().map(|_| idx + 1))
        .collect();
    let has_notes = !notes_indices.is_empty();

    let mut media_types: BTreeMap<&'static str, &'static str> = BTreeMap::new();
    let mut chart_overrides: Vec<(String, &'static str)> = Vec::new();
    for slide in &slides {
        for img in &slide.converted.images {
            media_types.insert(img.extension, img.content_type);
        }
        for chart in &slide.converted.charts {
            chart_overrides.extend(chart.overrides());
        }
    }
    if !chart_overrides.is_empty() {
        media_types.insert("xlsx", CT_XLSX);
    }

    let mut entries: Vec<(String, Vec<u8>)> = vec![
        (
            "[Content_Types].xml".to_string(),
            content_types_xml(slide_count, &notes_indices, &chart_overrides, &media_types)?,
        ),
        ("_rels/.rels".to_string(), root_rels_xml()?),
        (
            "docProps/core.xml".to_string(),
            core_props_xml().into_bytes(),
        ),
        (
            "docProps/app.xml".to_string(),
            app_props_xml(slide_count, notes_indices.len()).into_bytes(),
        ),
        (
            "ppt/presentation.xml".to_string(),
            presentation_xml(slide_count, has_notes)?,
        ),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            presentation_rels_xml(slide_count, has_notes)?,
        ),
        (
            "ppt/presProps.xml".to_string(),
            pres_props_xml().into_bytes(),
        ),
        (
            "ppt/viewProps.xml".to_string(),
            view_props_xml().into_bytes(),
        ),
        (
            "ppt/tableStyles.xml".to_string(),
            table_styles_xml().into_bytes(),
        ),
        ("ppt/theme/theme1.xml".to_string(), theme_xml().into_bytes()),
        (
            "ppt/slideMasters/slideMaster1.xml".to_string(),
            slide_master_xml().into_bytes(),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_string(),
            slide_master_rels_xml()?,
        ),
        (
            "ppt/slideLayouts/slideLayout1.xml".to_string(),
            slide_layout_xml().into_bytes(),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels".to_string(),
            slide_layout_rels_xml()?,
        ),
    ];

    if has_notes {
        entries.push(("ppt/theme/theme2.xml".to_string(), theme_xml().into_bytes()));
        entries.push((
            "ppt/notesMasters/notesMaster1.xml".to_string(),
            notes_master_xml().into_bytes(),
        ));
        entries.push((
            "ppt/notesMasters/_rels/notesMaster1.xml.rels".to_string(),
            notes_master_rels_xml()?,
        ));
    }

    let roster: Vec<String> = (1..=slides.len())
        .map(|n| format!("slide{n}.xml"))
        .collect();
    for (idx, PreparedSlide { converted, notes }) in slides.into_iter().enumerate() {
        let num = idx + 1;
        let notes_target = notes
            .as_ref()
            .map(|_| format!("../notesSlides/notesSlide{num}.xml"));
        let rels = slide_rels_xml(
            "../slideLayouts/slideLayout1.xml",
            notes_target.as_deref(),
            &converted.images,
            &converted.hyperlinks,
            &converted.charts,
            &roster,
        )?;
        entries.push((format!("ppt/slides/slide{num}.xml"), converted.xml));
        entries.push((format!("ppt/slides/_rels/slide{num}.xml.rels"), rels));

        for img in converted.images {
            entries.push((format!("ppt/media/{}", img.media_name), img.bytes));
        }

        for chart in converted.charts {
            entries.extend(chart.into_parts()?);
        }

        if let Some(notes_text) = &notes {
            entries.push((
                format!("ppt/notesSlides/notesSlide{num}.xml"),
                notes_slide_xml(notes_text)?,
            ));
            entries.push((
                format!("ppt/notesSlides/_rels/notesSlide{num}.xml.rels"),
                notes_slide_rels_xml(num)?,
            ));
        }
    }

    verify_pptx_package(&entries).context("OOXML postflight verification failed")?;
    write_zip_entries(writer, &entries, "failed to finalize PPTX zip archive")
}

/// Writes `entries` as a Deflate-compressed zip; `finish_context` labels a finalize failure.
pub(crate) fn write_zip_entries<W: Write + std::io::Seek>(
    writer: W,
    entries: &[(String, Vec<u8>)],
    finish_context: &'static str,
) -> Result<()> {
    let mut zip = ZipWriter::new(writer);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (path, content) in entries {
        zip.start_file(path, options)
            .with_context(|| format!("failed to start zip entry {path}"))?;
        zip.write_all(content)
            .with_context(|| format!("failed to write zip entry {path}"))?;
    }
    zip.finish().context(finish_context)?;
    Ok(())
}

/// Validates generated OOXML entries before writing the zip archive:
/// XML well-formedness, `.rels` target existence, bidirectional `[Content_Types].xml`
/// coverage, notes master/slide domain integrity (including dedicated notesMaster theme),
/// per-part `cNvPr` ID uniqueness/positivity, `a:ext` non-negativity, slide `p:sp`/`p:txBody`,
/// `presentation.xml` `defaultTextStyle`/`sldId`, and 6-digit hex `srgbClr` values.
fn verify_pptx_package(entries: &[(String, Vec<u8>)]) -> Result<()> {
    let paths: HashSet<&str> = entries.iter().map(|(p, _)| p.as_str()).collect();
    let mut rels_targets: HashMap<&str, Vec<String>> = HashMap::new();
    let mut has_notes_master_id_lst = false;

    for (path, bytes) in entries {
        if !(path.ends_with(".xml") || path.ends_with(".rels")) {
            continue;
        }
        let xml = std::str::from_utf8(bytes)
            .with_context(|| format!("{path}: entry is not valid UTF-8"))?;
        let doc =
            roxmltree::Document::parse(xml).with_context(|| format!("{path}: invalid XML"))?;

        if path.ends_with(".rels") {
            rels_targets.insert(path.as_str(), verify_rels(path, &doc, &paths)?);
            continue;
        }

        if path == "[Content_Types].xml" {
            let mut defaults: HashSet<String> = HashSet::new();
            let mut overrides: HashSet<String> = HashSet::new();
            for node in doc.descendants().filter(|n| n.is_element()) {
                match node.tag_name().name() {
                    "Default" => {
                        if let Some(ext) = node.attribute("Extension") {
                            defaults.insert(ext.to_ascii_lowercase());
                        }
                    }
                    "Override" => {
                        if let Some(part) = node.attribute("PartName") {
                            let key = part.trim_start_matches('/');
                            if !paths.contains(key) {
                                anyhow::bail!(
                                    "[Content_Types].xml: Override PartName {part:?} missing from package"
                                );
                            }
                            overrides.insert(key.to_string());
                        }
                    }
                    _ => {}
                }
            }
            for &entry_path in &paths {
                if entry_path == "[Content_Types].xml" || entry_path.ends_with(".rels") {
                    continue;
                }
                if entry_path.ends_with(".xml") {
                    if !overrides.contains(entry_path) {
                        anyhow::bail!(
                            "[Content_Types].xml: XML part {entry_path:?} missing Override entry"
                        );
                    }
                } else if let Some(ext) = Path::new(entry_path).extension().and_then(|e| e.to_str())
                    && !defaults.contains(&ext.to_ascii_lowercase())
                {
                    anyhow::bail!(
                        "[Content_Types].xml: media extension {ext:?} for {entry_path:?} missing Default entry"
                    );
                }
            }
            continue;
        }

        if path == "ppt/presentation.xml" {
            let mut has_default_text_style = false;
            let mut seen_sld_ids = HashSet::new();
            for node in doc.descendants().filter(|n| n.is_element()) {
                match node.tag_name().name() {
                    "defaultTextStyle" => has_default_text_style = true,
                    "notesMasterIdLst" => has_notes_master_id_lst = true,
                    "sldId" => {
                        let raw = node
                            .attribute("id")
                            .ok_or_else(|| anyhow::anyhow!("{path}: sldId missing id"))?;
                        let id: u32 = raw
                            .parse()
                            .with_context(|| format!("{path}: invalid sldId {raw:?}"))?;
                        if id < 256 || !seen_sld_ids.insert(id) {
                            anyhow::bail!("{path}: invalid or duplicate sldId {id}");
                        }
                    }
                    _ => {}
                }
            }
            if !has_default_text_style {
                anyhow::bail!("{path}: missing required <p:defaultTextStyle>");
            }
        }

        let is_slide = path.starts_with("ppt/slides/slide") && path.ends_with(".xml");
        let mut seen_shape_ids = HashSet::new();
        for node in doc.descendants().filter(|n| n.is_element()) {
            match node.tag_name().name() {
                "cNvPr" => {
                    if let Some(raw) = node.attribute("id") {
                        let id: u32 = raw
                            .parse()
                            .with_context(|| format!("{path}: non-numeric cNvPr id {raw:?}"))?;
                        if id == 0 {
                            anyhow::bail!("{path}: cNvPr id must be >= 1");
                        }
                        if !seen_shape_ids.insert(id) {
                            anyhow::bail!("{path}: duplicate cNvPr id {id}");
                        }
                    }
                }
                "srgbClr" => {
                    if let Some(val) = node.attribute("val")
                        && (val.len() != 6 || !val.chars().all(|c| c.is_ascii_hexdigit()))
                    {
                        anyhow::bail!("{path}: invalid srgbClr val {val:?}");
                    }
                }
                "ext" => {
                    for attr in ["cx", "cy"] {
                        if let Some(raw) = node.attribute(attr) {
                            let val: i64 = raw
                                .parse()
                                .with_context(|| format!("{path}: invalid a:ext {attr}={raw:?}"))?;
                            if val < 0 {
                                anyhow::bail!("{path}: negative a:ext {attr}={val}");
                            }
                        }
                    }
                }
                "sp" if is_slide => {
                    let tx_body = node
                        .children()
                        .find(|c| c.is_element() && c.tag_name().name() == "txBody")
                        .ok_or_else(|| anyhow::anyhow!("{path}: <p:sp> missing <p:txBody>"))?;
                    let has_body_pr = tx_body
                        .children()
                        .any(|c| c.is_element() && c.tag_name().name() == "bodyPr");
                    let has_lst_style = tx_body
                        .children()
                        .any(|c| c.is_element() && c.tag_name().name() == "lstStyle");
                    let has_p = tx_body
                        .children()
                        .any(|c| c.is_element() && c.tag_name().name() == "p");
                    if !(has_body_pr && has_lst_style && has_p) {
                        anyhow::bail!(
                            "{path}: <p:txBody> must contain <a:bodyPr>, <a:lstStyle>, and <a:p>"
                        );
                    }
                }
                _ => {}
            }
        }
    }

    // Notes domain integrity check
    let mut notes_slides: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|p| p.starts_with("ppt/notesSlides/notesSlide") && p.ends_with(".xml"))
        .collect();
    notes_slides.sort_unstable();

    if !notes_slides.is_empty() {
        if !paths.contains("ppt/notesMasters/notesMaster1.xml") {
            anyhow::bail!("notesSlides present but ppt/notesMasters/notesMaster1.xml is missing");
        }
        if !has_notes_master_id_lst {
            anyhow::bail!("notesSlides present but ppt/presentation.xml missing notesMasterIdLst");
        }
        let slide_master_theme = rels_targets
            .get("ppt/slideMasters/_rels/slideMaster1.xml.rels")
            .and_then(|list| list.iter().find(|t| t.starts_with("ppt/theme/")));
        let notes_master_theme = rels_targets
            .get("ppt/notesMasters/_rels/notesMaster1.xml.rels")
            .and_then(|list| list.iter().find(|t| t.starts_with("ppt/theme/")));
        if notes_master_theme.is_none() {
            anyhow::bail!("notesMaster1.xml.rels missing theme relationship");
        }
        if slide_master_theme.is_some() && slide_master_theme == notes_master_theme {
            anyhow::bail!(
                "notesMaster1 must reference its own theme part instead of sharing {:?}",
                notes_master_theme
            );
        }
        for notes_path in notes_slides {
            let num = notes_path
                .trim_start_matches("ppt/notesSlides/notesSlide")
                .trim_end_matches(".xml");
            let notes_rels_path = format!("ppt/notesSlides/_rels/notesSlide{num}.xml.rels");
            let slide_path = format!("ppt/slides/slide{num}.xml");
            let slide_rels_path = format!("ppt/slides/_rels/slide{num}.xml.rels");
            let notes_targets = rels_targets
                .get(notes_rels_path.as_str())
                .ok_or_else(|| anyhow::anyhow!("missing {notes_rels_path}"))?;
            if !notes_targets
                .iter()
                .any(|t| t == "ppt/notesMasters/notesMaster1.xml")
            {
                anyhow::bail!("{notes_rels_path}: missing notesMaster1 relationship");
            }
            if !notes_targets.iter().any(|t| t == &slide_path) {
                anyhow::bail!("{notes_rels_path}: missing back-link to {slide_path}");
            }
            let slide_targets = rels_targets
                .get(slide_rels_path.as_str())
                .ok_or_else(|| anyhow::anyhow!("missing {slide_rels_path}"))?;
            if !slide_targets.iter().any(|t| t == notes_path) {
                anyhow::bail!("{slide_rels_path}: missing forward link to {notes_path}");
            }
        }
    } else if paths.contains("ppt/notesMasters/notesMaster1.xml") || has_notes_master_id_lst {
        anyhow::bail!("orphan notesMaster present without any notesSlides");
    }

    // Chart + embedded xlsx integrity check
    let entries_map: HashMap<&str, &[u8]> = entries
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect();
    for &path in &paths {
        if path.starts_with("ppt/charts/chart") && path.ends_with(".xml") {
            let num = path
                .trim_start_matches("ppt/charts/chart")
                .trim_end_matches(".xml");
            let chart_rels = format!("ppt/charts/_rels/chart{num}.xml.rels");
            let xlsx_path = format!("ppt/embeddings/Microsoft_Excel_Worksheet{num}.xlsx");
            let targets = rels_targets
                .get(chart_rels.as_str())
                .ok_or_else(|| anyhow::anyhow!("missing {chart_rels}"))?;
            if !targets.iter().any(|t| t == &xlsx_path) {
                anyhow::bail!("{chart_rels}: missing relationship to {xlsx_path}");
            }
            let xlsx_bytes = entries_map
                .get(xlsx_path.as_str())
                .ok_or_else(|| anyhow::anyhow!("missing embedded workbook {xlsx_path}"))?;
            verify_embedded_xlsx(&xlsx_path, xlsx_bytes)?;
        }
    }

    Ok(())
}

/// Checks a `.rels` part for duplicate Ids and dangling internal targets, returning the
/// resolved package paths of its internal targets.
fn verify_rels(
    path: &str,
    doc: &roxmltree::Document<'_>,
    paths: &HashSet<&str>,
) -> Result<Vec<String>> {
    let mut seen_ids = HashSet::new();
    let mut resolved_list = Vec::new();
    for node in doc
        .descendants()
        .filter(|n| n.tag_name().name() == "Relationship")
    {
        if let Some(id) = node.attribute("Id")
            && !seen_ids.insert(id)
        {
            bail!("{path}: duplicate Relationship Id {id:?}");
        }
        if node.attribute("TargetMode") == Some("External") {
            continue;
        }
        let target = node
            .attribute("Target")
            .ok_or_else(|| anyhow!("{path}: Relationship missing Target"))?;
        let resolved = resolve_ooxml_rel_target(path, target);
        if !paths.contains(resolved.as_str()) {
            bail!("{path}: dangling relationship target {target:?} -> {resolved:?}");
        }
        resolved_list.push(resolved);
    }
    Ok(resolved_list)
}

fn verify_embedded_xlsx(path: &str, bytes: &[u8]) -> Result<()> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .with_context(|| format!("{path}: invalid embedded xlsx zip"))?;
    let mut seen_sheet = false;
    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .with_context(|| format!("{path}: failed to read entry {i}"))?;
        let name = file
            .name()
            .with_context(|| format!("{path}: invalid entry {i} name"))?
            .into_owned();
        if name == "xl/worksheets/sheet1.xml" {
            seen_sheet = true;
        }
        if name.ends_with(".xml") || name.ends_with(".rels") {
            let mut xml = String::new();
            file.read_to_string(&mut xml)
                .with_context(|| format!("{path}!{name}: invalid UTF-8"))?;
            roxmltree::Document::parse(&xml)
                .with_context(|| format!("{path}!{name}: invalid XML"))?;
        }
    }
    if !seen_sheet {
        anyhow::bail!("{path}: missing xl/worksheets/sheet1.xml");
    }
    Ok(())
}

fn resolve_ooxml_rel_target(rels_path: &str, target: &str) -> String {
    if let Some(stripped) = target.strip_prefix('/') {
        return stripped.to_string();
    }
    let source_part = if rels_path == "_rels/.rels" {
        ""
    } else if let Some(prefix) = rels_path.strip_suffix(".rels") {
        prefix
            .rsplit_once("/_rels/")
            .map(|(dir, _)| dir)
            .unwrap_or("")
    } else {
        ""
    };
    let mut parts: Vec<&str> = if source_part.is_empty() {
        Vec::new()
    } else {
        source_part.split('/').filter(|s| !s.is_empty()).collect()
    };
    for comp in Path::new(target).components() {
        match comp {
            Component::ParentDir => {
                parts.pop();
            }
            Component::Normal(seg) => {
                if let Some(s) = seg.to_str() {
                    parts.push(s);
                }
            }
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    parts.join("/")
}

pub(crate) fn new_xml_writer() -> Result<Writer<Cursor<Vec<u8>>>> {
    let mut writer = Writer::new(Cursor::new(Vec::new()));
    writer.write_event(Event::Decl(BytesDecl::new(
        "1.0",
        Some("UTF-8"),
        Some("yes"),
    )))?;
    Ok(writer)
}

pub(crate) fn write_relationships(rels: &[(&str, &str, &str)]) -> Result<Vec<u8>> {
    let ext: Vec<(&str, &str, &str, Option<&str>)> = rels
        .iter()
        .map(|&(id, rel_type, target)| (id, rel_type, target, None))
        .collect();
    write_relationships_ext(&ext)
}

fn write_relationships_ext(rels: &[(&str, &str, &str, Option<&str>)]) -> Result<Vec<u8>> {
    let mut writer = new_xml_writer()?;

    let mut root = BytesStart::new("Relationships");
    root.push_attribute(("xmlns", NS_PACKAGE_RELS));
    writer.write_event(Event::Start(root))?;

    for &(id, rel_type, target, target_mode) in rels {
        let mut rel = BytesStart::new("Relationship");
        rel.push_attribute(("Id", id));
        rel.push_attribute(("Type", rel_type));
        rel.push_attribute(("Target", target));
        if let Some(mode) = target_mode {
            rel.push_attribute(("TargetMode", mode));
        }
        writer.write_event(Event::Empty(rel))?;
    }

    writer.write_event(Event::End(BytesEnd::new("Relationships")))?;
    Ok(writer.into_inner().into_inner())
}

fn content_types_xml(
    slide_count: usize,
    notes_indices: &[usize],
    chart_overrides: &[(String, &'static str)],
    media_types: &BTreeMap<&'static str, &'static str>,
) -> Result<Vec<u8>> {
    let mut writer = new_xml_writer()?;

    let mut types = BytesStart::new("Types");
    types.push_attribute(("xmlns", NS_CONTENT_TYPES));
    writer.write_event(Event::Start(types))?;

    for (ext, content_type) in [
        (
            "rels",
            "application/vnd.openxmlformats-package.relationships+xml",
        ),
        ("xml", "application/xml"),
    ] {
        let mut el = BytesStart::new("Default");
        el.push_attribute(("Extension", ext));
        el.push_attribute(("ContentType", content_type));
        writer.write_event(Event::Empty(el))?;
    }

    for (&ext, &content_type) in media_types {
        let mut el = BytesStart::new("Default");
        el.push_attribute(("Extension", ext));
        el.push_attribute(("ContentType", content_type));
        writer.write_event(Event::Empty(el))?;
    }

    let mut overrides: Vec<(String, &'static str)> = vec![
        (
            "/ppt/presentation.xml".to_string(),
            "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml",
        ),
        (
            "/ppt/slideMasters/slideMaster1.xml".to_string(),
            "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml",
        ),
        (
            "/ppt/slideLayouts/slideLayout1.xml".to_string(),
            "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml",
        ),
        (
            "/ppt/theme/theme1.xml".to_string(),
            "application/vnd.openxmlformats-officedocument.theme+xml",
        ),
        (
            "/ppt/presProps.xml".to_string(),
            "application/vnd.openxmlformats-officedocument.presentationml.presProps+xml",
        ),
        (
            "/ppt/viewProps.xml".to_string(),
            "application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml",
        ),
        (
            "/ppt/tableStyles.xml".to_string(),
            "application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml",
        ),
        (
            "/docProps/core.xml".to_string(),
            "application/vnd.openxmlformats-package.core-properties+xml",
        ),
        (
            "/docProps/app.xml".to_string(),
            "application/vnd.openxmlformats-officedocument.extended-properties+xml",
        ),
    ];

    for i in 1..=slide_count {
        overrides.push((format!("/ppt/slides/slide{i}.xml"), CT_SLIDE));
    }

    if !notes_indices.is_empty() {
        overrides.push((
            "/ppt/theme/theme2.xml".to_string(),
            "application/vnd.openxmlformats-officedocument.theme+xml",
        ));
        overrides.push((
            "/ppt/notesMasters/notesMaster1.xml".to_string(),
            "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml",
        ));
        for &i in notes_indices {
            overrides.push((
                format!("/ppt/notesSlides/notesSlide{i}.xml"),
                "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml",
            ));
        }
    }

    overrides.extend(chart_overrides.iter().cloned());

    for (part_name, content_type) in overrides {
        let mut el = BytesStart::new("Override");
        el.push_attribute(("PartName", part_name.as_str()));
        el.push_attribute(("ContentType", content_type));
        writer.write_event(Event::Empty(el))?;
    }

    writer.write_event(Event::End(BytesEnd::new("Types")))?;
    Ok(writer.into_inner().into_inner())
}

fn root_rels_xml() -> Result<Vec<u8>> {
    write_relationships(&[
        ("rId1", REL_OFFICE_DOCUMENT, "ppt/presentation.xml"),
        ("rId2", REL_CORE_PROPERTIES, "docProps/core.xml"),
        ("rId3", REL_EXTENDED_PROPERTIES, "docProps/app.xml"),
    ])
}

fn presentation_rels_xml(slide_count: usize, has_notes: bool) -> Result<Vec<u8>> {
    let mut owned_rels: Vec<(String, &'static str, String)> = vec![
        (
            "rId1".to_string(),
            REL_SLIDE_MASTER,
            "slideMasters/slideMaster1.xml".to_string(),
        ),
        (
            "rId2".to_string(),
            REL_THEME,
            "theme/theme1.xml".to_string(),
        ),
        (
            "rId3".to_string(),
            REL_PRES_PROPS,
            "presProps.xml".to_string(),
        ),
        (
            "rId4".to_string(),
            REL_VIEW_PROPS,
            "viewProps.xml".to_string(),
        ),
        (
            "rId5".to_string(),
            REL_TABLE_STYLES,
            "tableStyles.xml".to_string(),
        ),
    ];

    let mut next_rid = 6;
    if has_notes {
        owned_rels.push((
            format!("rId{next_rid}"),
            REL_NOTES_MASTER,
            "notesMasters/notesMaster1.xml".to_string(),
        ));
        next_rid += 1;
    }

    for i in 1..=slide_count {
        owned_rels.push((
            format!("rId{}", next_rid + i - 1),
            REL_SLIDE,
            format!("slides/slide{i}.xml"),
        ));
    }

    let borrowed: Vec<(&str, &str, &str)> = owned_rels
        .iter()
        .map(|(id, rel_type, target)| (id.as_str(), *rel_type, target.as_str()))
        .collect();
    write_relationships(&borrowed)
}

fn slide_master_rels_xml() -> Result<Vec<u8>> {
    write_relationships(&[
        ("rId1", REL_SLIDE_LAYOUT, "../slideLayouts/slideLayout1.xml"),
        ("rId2", REL_THEME, "../theme/theme1.xml"),
    ])
}

fn slide_layout_rels_xml() -> Result<Vec<u8>> {
    write_relationships(&[("rId1", REL_SLIDE_MASTER, "../slideMasters/slideMaster1.xml")])
}

fn notes_master_rels_xml() -> Result<Vec<u8>> {
    write_relationships(&[("rId1", REL_THEME, "../theme/theme2.xml")])
}

/// Relationships of one slide: layout (`rId1`), optional notes (`rId2`), then images,
/// external hyperlinks and charts with their own rel IDs.
/// `slides` is the final deck order of slide part names (`slide3.xml`), for `#slide-N` jumps.
pub(crate) fn slide_rels_xml(
    layout_target: &str,
    notes_target: Option<&str>,
    images: &[EmbeddedImage],
    hyperlinks: &[ExternalHyperlink],
    charts: &[EmbeddedChart],
    slides: &[String],
) -> Result<Vec<u8>> {
    let mut owned: Vec<(&str, &'static str, String, Option<&'static str>)> =
        vec![("rId1", REL_SLIDE_LAYOUT, layout_target.to_string(), None)];
    if let Some(notes) = notes_target {
        owned.push(("rId2", REL_NOTES_SLIDE, notes.to_string(), None));
    }
    for img in images {
        owned.push((
            &img.rel_id,
            REL_IMAGE,
            format!("../media/{}", img.media_name),
            None,
        ));
    }
    for link in hyperlinks {
        if let Some(n) = link
            .target_url
            .strip_prefix('#')
            .and_then(crate::svg::validator::slide_jump)
        {
            let target = slides.get(n - 1).with_context(|| {
                format!("link #slide-{n} is past the last slide ({})", slides.len())
            })?;
            owned.push((&link.rel_id, REL_SLIDE, target.clone(), None));
            continue;
        }
        owned.push((
            &link.rel_id,
            REL_HYPERLINK,
            link.target_url.clone(),
            Some("External"),
        ));
    }
    for chart in charts {
        owned.push((
            &chart.rel_id,
            chart.rel_type(),
            format!("../charts/chart{}.xml", chart.chart_index),
            None,
        ));
    }
    let borrowed: Vec<(&str, &str, &str, Option<&str>)> = owned
        .iter()
        .map(|(id, rel_type, target, mode)| (*id, *rel_type, target.as_str(), *mode))
        .collect();
    write_relationships_ext(&borrowed)
}

fn notes_slide_rels_xml(slide_num: usize) -> Result<Vec<u8>> {
    let slide_target = format!("../slides/slide{slide_num}.xml");
    write_relationships(&[
        ("rId1", REL_NOTES_MASTER, "../notesMasters/notesMaster1.xml"),
        ("rId2", REL_SLIDE, slide_target.as_str()),
    ])
}

fn presentation_xml(slide_count: usize, has_notes: bool) -> Result<Vec<u8>> {
    let mut writer = new_xml_writer()?;

    let mut pres = BytesStart::new("p:presentation");
    pres.push_attribute(("xmlns:a", NS_DRAWINGML));
    pres.push_attribute(("xmlns:r", NS_DOC_RELS));
    pres.push_attribute(("xmlns:p", NS_PRESENTATIONML));
    pres.push_attribute(("saveSubsetFonts", "1"));
    writer.write_event(Event::Start(pres))?;

    writer.write_event(Event::Start(BytesStart::new("p:sldMasterIdLst")))?;
    let mut master_id = BytesStart::new("p:sldMasterId");
    master_id.push_attribute(("id", "2147483648"));
    master_id.push_attribute(("r:id", "rId1"));
    writer.write_event(Event::Empty(master_id))?;
    writer.write_event(Event::End(BytesEnd::new("p:sldMasterIdLst")))?;

    let slide_rid_start = if has_notes {
        writer.write_event(Event::Start(BytesStart::new("p:notesMasterIdLst")))?;
        let mut nm_id = BytesStart::new("p:notesMasterId");
        nm_id.push_attribute(("r:id", "rId6"));
        writer.write_event(Event::Empty(nm_id))?;
        writer.write_event(Event::End(BytesEnd::new("p:notesMasterIdLst")))?;
        7
    } else {
        6
    };

    writer.write_event(Event::Start(BytesStart::new("p:sldIdLst")))?;
    for i in 1..=slide_count {
        let id_str = (255 + i).to_string();
        let rid_str = format!("rId{}", slide_rid_start + i - 1);
        let mut slide_id = BytesStart::new("p:sldId");
        slide_id.push_attribute(("id", id_str.as_str()));
        slide_id.push_attribute(("r:id", rid_str.as_str()));
        writer.write_event(Event::Empty(slide_id))?;
    }
    writer.write_event(Event::End(BytesEnd::new("p:sldIdLst")))?;

    let cx = SLIDE_WIDTH_16_9_EMU.to_string();
    let cy = SLIDE_HEIGHT_16_9_EMU.to_string();
    let mut sld_sz = BytesStart::new("p:sldSz");
    sld_sz.push_attribute(("cx", cx.as_str()));
    sld_sz.push_attribute(("cy", cy.as_str()));
    writer.write_event(Event::Empty(sld_sz))?;

    let notes_cx = NOTES_WIDTH_EMU.to_string();
    let notes_cy = NOTES_HEIGHT_EMU.to_string();
    let mut notes_sz = BytesStart::new("p:notesSz");
    notes_sz.push_attribute(("cx", notes_cx.as_str()));
    notes_sz.push_attribute(("cy", notes_cy.as_str()));
    writer.write_event(Event::Empty(notes_sz))?;

    std::io::Write::write_all(
        writer.get_mut(),
        b"<p:defaultTextStyle><a:defPPr><a:defRPr lang=\"ja-JP\"/></a:defPPr>",
    )?;
    for lvl in 1..=9usize {
        let mar_l = (lvl - 1) * 457_200;
        let level_xml = format!(
            r#"<a:lvl{lvl}pPr marL="{mar_l}" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr kumimoji="1" sz="1800" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl{lvl}pPr>"#
        );
        std::io::Write::write_all(writer.get_mut(), level_xml.as_bytes())?;
    }
    std::io::Write::write_all(writer.get_mut(), b"</p:defaultTextStyle>")?;

    writer.write_event(Event::End(BytesEnd::new("p:presentation")))?;
    Ok(writer.into_inner().into_inner())
}

fn notes_slide_xml(notes_text: &str) -> Result<Vec<u8>> {
    let mut writer = new_xml_writer()?;

    let mut notes = BytesStart::new("p:notes");
    notes.push_attribute(("xmlns:a", NS_DRAWINGML));
    notes.push_attribute(("xmlns:r", NS_DOC_RELS));
    notes.push_attribute(("xmlns:p", NS_PRESENTATIONML));
    writer.write_event(Event::Start(notes))?;

    writer.write_event(Event::Start(BytesStart::new("p:cSld")))?;
    writer.write_event(Event::Start(BytesStart::new("p:spTree")))?;

    // Mandatory group shape properties
    writer.write_event(Event::Start(BytesStart::new("p:nvGrpSpPr")))?;
    let mut c_nv_pr = BytesStart::new("p:cNvPr");
    c_nv_pr.push_attribute(("id", "1"));
    c_nv_pr.push_attribute(("name", ""));
    writer.write_event(Event::Empty(c_nv_pr))?;
    writer.write_event(Event::Empty(BytesStart::new("p:cNvGrpSpPr")))?;
    writer.write_event(Event::Empty(BytesStart::new("p:nvPr")))?;
    writer.write_event(Event::End(BytesEnd::new("p:nvGrpSpPr")))?;

    writer.write_event(Event::Start(BytesStart::new("p:grpSpPr")))?;
    writer.write_event(Event::Start(BytesStart::new("a:xfrm")))?;
    for (tag, k1, k2) in [
        ("a:off", "x", "y"),
        ("a:ext", "cx", "cy"),
        ("a:chOff", "x", "y"),
        ("a:chExt", "cx", "cy"),
    ] {
        let mut el = BytesStart::new(tag);
        el.push_attribute((k1, "0"));
        el.push_attribute((k2, "0"));
        writer.write_event(Event::Empty(el))?;
    }
    writer.write_event(Event::End(BytesEnd::new("a:xfrm")))?;
    writer.write_event(Event::End(BytesEnd::new("p:grpSpPr")))?;

    // Slide image placeholder
    writer.write_event(Event::Start(BytesStart::new("p:sp")))?;
    writer.write_event(Event::Start(BytesStart::new("p:nvSpPr")))?;
    let mut sld_img_pr = BytesStart::new("p:cNvPr");
    sld_img_pr.push_attribute(("id", "2"));
    sld_img_pr.push_attribute(("name", "Slide Image Placeholder 1"));
    writer.write_event(Event::Empty(sld_img_pr))?;
    writer.write_event(Event::Start(BytesStart::new("p:cNvSpPr")))?;
    let mut locks = BytesStart::new("a:spLocks");
    locks.push_attribute(("noGrp", "1"));
    locks.push_attribute(("noRot", "1"));
    locks.push_attribute(("noChangeAspect", "1"));
    writer.write_event(Event::Empty(locks))?;
    writer.write_event(Event::End(BytesEnd::new("p:cNvSpPr")))?;
    writer.write_event(Event::Start(BytesStart::new("p:nvPr")))?;
    let mut ph_img = BytesStart::new("p:ph");
    ph_img.push_attribute(("type", "sldImg"));
    writer.write_event(Event::Empty(ph_img))?;
    writer.write_event(Event::End(BytesEnd::new("p:nvPr")))?;
    writer.write_event(Event::End(BytesEnd::new("p:nvSpPr")))?;
    writer.write_event(Event::Empty(BytesStart::new("p:spPr")))?;
    writer.write_event(Event::End(BytesEnd::new("p:sp")))?;

    // Notes body placeholder
    writer.write_event(Event::Start(BytesStart::new("p:sp")))?;
    writer.write_event(Event::Start(BytesStart::new("p:nvSpPr")))?;
    let mut body_pr = BytesStart::new("p:cNvPr");
    body_pr.push_attribute(("id", "3"));
    body_pr.push_attribute(("name", "Notes Placeholder 2"));
    writer.write_event(Event::Empty(body_pr))?;
    writer.write_event(Event::Start(BytesStart::new("p:cNvSpPr")))?;
    let mut body_locks = BytesStart::new("a:spLocks");
    body_locks.push_attribute(("noGrp", "1"));
    writer.write_event(Event::Empty(body_locks))?;
    writer.write_event(Event::End(BytesEnd::new("p:cNvSpPr")))?;
    writer.write_event(Event::Start(BytesStart::new("p:nvPr")))?;
    let mut ph_body = BytesStart::new("p:ph");
    ph_body.push_attribute(("type", "body"));
    ph_body.push_attribute(("idx", "1"));
    writer.write_event(Event::Empty(ph_body))?;
    writer.write_event(Event::End(BytesEnd::new("p:nvPr")))?;
    writer.write_event(Event::End(BytesEnd::new("p:nvSpPr")))?;
    writer.write_event(Event::Empty(BytesStart::new("p:spPr")))?;

    writer.write_event(Event::Start(BytesStart::new("p:txBody")))?;
    writer.write_event(Event::Empty(BytesStart::new("a:bodyPr")))?;
    writer.write_event(Event::Empty(BytesStart::new("a:lstStyle")))?;

    for line in notes_text.lines() {
        writer.write_event(Event::Start(BytesStart::new("a:p")))?;
        if !line.is_empty() {
            writer.write_event(Event::Start(BytesStart::new("a:r")))?;
            let mut r_pr = BytesStart::new("a:rPr");
            r_pr.push_attribute(("lang", "ja-JP"));
            writer.write_event(Event::Empty(r_pr))?;
            writer.write_event(Event::Start(BytesStart::new("a:t")))?;
            writer.write_event(Event::Text(BytesText::new(line)))?;
            writer.write_event(Event::End(BytesEnd::new("a:t")))?;
            writer.write_event(Event::End(BytesEnd::new("a:r")))?;
        }
        writer.write_event(Event::End(BytesEnd::new("a:p")))?;
    }

    writer.write_event(Event::End(BytesEnd::new("p:txBody")))?;
    writer.write_event(Event::End(BytesEnd::new("p:sp")))?;

    writer.write_event(Event::End(BytesEnd::new("p:spTree")))?;
    writer.write_event(Event::End(BytesEnd::new("p:cSld")))?;

    writer.write_event(Event::Start(BytesStart::new("p:clrMapOvr")))?;
    writer.write_event(Event::Empty(BytesStart::new("a:masterClrMapping")))?;
    writer.write_event(Event::End(BytesEnd::new("p:clrMapOvr")))?;

    writer.write_event(Event::End(BytesEnd::new("p:notes")))?;
    Ok(writer.into_inner().into_inner())
}

fn notes_master_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:notesMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr><p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="1143000"/><a:ext cx="5486400" cy="3086100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln w="12700"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:ln></p:spPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes Placeholder 2"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="4572000"/><a:ext cx="5486400" cy="3886200"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr vert="horz" lIns="91440" tIns="45720" rIns="91440" bIns="45720" rtlCol="0"/><a:lstStyle/><a:p><a:endParaRPr lang="ja-JP"/></a:p></p:txBody></p:sp></p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:notesStyle/></p:notesMaster>"#.to_string()
}

fn core_props_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>rust-pptx Presentation</dc:title><dc:creator>rust-pptx</dc:creator><cp:revision>1</cp:revision></cp:coreProperties>"#.to_string()
}

fn app_props_xml(slide_count: usize, notes_count: usize) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"><Application>rust-pptx</Application><PresentationFormat>On-screen Show (16:9)</PresentationFormat><Slides>{slide_count}</Slides><Notes>{notes_count}</Notes><HiddenSlides>0</HiddenSlides><MMClips>0</MMClips><ScaleCrop>false</ScaleCrop><LinksUpToDate>false</LinksUpToDate><SharedDoc>false</SharedDoc><HyperlinksChanged>false</HyperlinksChanged><AppVersion>16.0000</AppVersion></Properties>"#
    )
}

fn pres_props_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentationPr xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:extLst><p:ext uri="{E76CE94A-603C-4142-B9EB-6D1370010A27}"><p14:discardImageEditData xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" val="0"/></p:ext><p:ext uri="{D31A062A-798A-4329-ABDD-BBA856620510}"><p14:defaultImageDpi xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" val="220"/></p:ext><p:ext uri="{FD5EFAAD-0ECE-453E-9831-46B23BE46B34}"><p15:chartTrackingRefBased xmlns:p15="http://schemas.microsoft.com/office/powerpoint/2012/main" val="0"/></p:ext></p:extLst></p:presentationPr>"#.to_string()
}

fn view_props_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:viewPr xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:normalViewPr><p:restoredLeft sz="15620"/><p:restoredTop sz="94660"/></p:normalViewPr><p:slideViewPr><p:cSldViewPr><p:cViewPr varScale="1"><p:scale><a:sx n="100" d="100"/><a:sy n="100" d="100"/></p:scale><p:origin x="0" y="0"/></p:cViewPr><p:guideLst/></p:cSldViewPr></p:slideViewPr><p:notesTextViewPr><p:cViewPr><p:scale><a:sx n="1" d="1"/><a:sy n="1" d="1"/></p:scale><p:origin x="0" y="0"/></p:cViewPr></p:notesTextViewPr><p:gridSpacing cx="72008" cy="72008"/></p:viewPr>"#.to_string()
}

fn table_styles_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}"/>"#.to_string()
}

fn slide_master_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle/><p:bodyStyle/><p:otherStyle/></p:txStyles></p:sldMaster>"#.to_string()
}

fn slide_layout_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1"><p:cSld name="Blank"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#.to_string()
}

fn theme_xml() -> String {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:clrScheme name="Office"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="44546A"/></a:dk2><a:lt2><a:srgbClr val="E7E6E6"/></a:lt2><a:accent1><a:srgbClr val="4472C4"/></a:accent1><a:accent2><a:srgbClr val="ED7D31"/></a:accent2><a:accent3><a:srgbClr val="A5A5A5"/></a:accent3><a:accent4><a:srgbClr val="FFC000"/></a:accent4><a:accent5><a:srgbClr val="5B9BD5"/></a:accent5><a:accent6><a:srgbClr val="70AD47"/></a:accent6><a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink></a:clrScheme><a:fontScheme name="Office"><a:majorFont><a:latin typeface="Calibri Light"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="Office"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="6350"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="12700"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="19050"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"#.to_string()
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use quick_xml::Reader;
    use zip::ZipArchive;

    use super::*;

    fn assert_all_xml_well_formed(bytes: Vec<u8>) -> ZipArchive<Cursor<Vec<u8>>> {
        assert!(
            bytes.starts_with(b"PK\x03\x04"),
            "must start with ZIP magic"
        );
        let mut archive = ZipArchive::new(Cursor::new(bytes)).expect("open zip archive");

        for i in 0..archive.len() {
            let mut file = archive.by_index(i).expect("entry by index");
            let name = file.name().expect("entry name").into_owned();
            if !(name.ends_with(".xml") || name.ends_with(".rels")) {
                continue;
            }
            let mut xml = String::new();
            file.read_to_string(&mut xml)
                .unwrap_or_else(|e| panic!("failed reading {name}: {e}"));

            let mut reader = Reader::from_str(&xml);
            let mut buf = Vec::new();
            loop {
                match reader.read_event_into(&mut buf) {
                    Ok(Event::Eof) => break,
                    Ok(_) => buf.clear(),
                    Err(err) => panic!("invalid XML in {name}: {err}"),
                }
            }
        }
        archive
    }

    #[test]
    fn builds_valid_minimal_pptx_zip_with_well_formed_xml() {
        let bytes = build_minimal_pptx_bytes().expect("build minimal pptx");
        let archive = assert_all_xml_well_formed(bytes);
        assert_eq!(archive.len(), 16);
    }

    #[test]
    fn builds_multi_slide_pptx_from_svgs() {
        let slides = vec![
            SlideInput {
                svg: r##"
                    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
                      <rect x="0" y="0" width="1280" height="720" fill="#0F172A"/>
                      <rect x="80" y="100" width="420" height="180" rx="12" fill="#1E293B" stroke="#38BDF8" stroke-width="2"/>
                      <text x="110" y="170" font-size="32" font-weight="bold" fill="#FFFFFF">Slide 1 Title</text>
                    </svg>
                "##
                .to_string(),
                speaker_notes: None,
            },
            SlideInput {
                svg: r##"
                    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
                      <circle cx="300" cy="360" r="100" fill="#22C55E"/>
                      <path d="M 500 260 L 900 260 Q 940 260 940 300 L 940 460 Z" fill="#F97316"/>
                      <text x="640" y="640" font-size="24" text-anchor="middle" fill="#111827">Slide 2 Footer</text>
                    </svg>
                "##
                .to_string(),
                speaker_notes: None,
            },
        ];

        let bytes = build_pptx_from_svgs(&slides, None, false).expect("build multi-slide pptx");
        let mut archive = assert_all_xml_well_formed(bytes);
        assert_eq!(archive.len(), 18);

        let mut slide1 = String::new();
        archive
            .by_name("ppt/slides/slide1.xml")
            .expect("slide1")
            .read_to_string(&mut slide1)
            .expect("read slide1");
        assert!(slide1.contains("Slide 1 Title"));
        assert!(slide1.contains(r#"prst="roundRect""#));

        let mut slide2 = String::new();
        archive
            .by_name("ppt/slides/slide2.xml")
            .expect("slide2")
            .read_to_string(&mut slide2)
            .expect("read slide2");
        assert!(slide2.contains("Slide 2 Footer"));
        assert!(slide2.contains(r#"prst="ellipse""#));
        assert!(slide2.contains("<a:quadBezTo>"));
    }

    #[test]
    fn builds_pptx_with_gradient_embedded_image_and_speaker_notes() {
        const TINY_PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";
        let slides = vec![SlideInput {
            svg: format!(
                r##"
                <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
                  <defs>
                    <linearGradient id="bg" x1="0%" y1="0%" x2="100%" y2="0%">
                      <stop offset="0%" stop-color="#0F172A"/>
                      <stop offset="100%" stop-color="#1D4ED8"/>
                    </linearGradient>
                  </defs>
                  <rect x="0" y="0" width="1280" height="720" fill="url(#bg)"/>
                  <image x="100" y="100" width="160" height="160" href="data:image/png;base64,{TINY_PNG_B64}"/>
                </svg>
                "##
            ),
            speaker_notes: Some("1行目の発表者ノート\n2行目の補足".to_string()),
        }];

        let bytes =
            build_pptx_from_svgs(&slides, None, false).expect("build pptx with image and notes");
        let mut archive = assert_all_xml_well_formed(bytes);

        // Verify media entry
        let mut media_bytes = Vec::new();
        archive
            .by_name("ppt/media/slide1_img1.png")
            .expect("embedded png")
            .read_to_end(&mut media_bytes)
            .expect("read png");
        assert!(media_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        // Verify speaker notes XML
        let mut notes_xml = String::new();
        archive
            .by_name("ppt/notesSlides/notesSlide1.xml")
            .expect("notesSlide1")
            .read_to_string(&mut notes_xml)
            .expect("read notesSlide1");
        assert!(notes_xml.contains("1行目の発表者ノート"));
        assert!(notes_xml.contains("2行目の補足"));

        // Verify content types include png and notesSlide
        let mut ct_xml = String::new();
        archive
            .by_name("[Content_Types].xml")
            .expect("content types")
            .read_to_string(&mut ct_xml)
            .expect("read content types");
        assert!(ct_xml.contains(r#"Extension="png""#));
        assert!(ct_xml.contains("/ppt/notesSlides/notesSlide1.xml"));
        assert!(ct_xml.contains("/ppt/notesMasters/notesMaster1.xml"));
    }

    #[test]
    fn postflight_rejects_dangling_rel_duplicate_shape_id_and_bad_color() {
        let base = vec![
            (
                "[Content_Types].xml".to_string(),
                br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/ppt/presentation.xml" ContentType="application/xml"/></Types>"#.to_vec(),
            ),
            (
                "_rels/.rels".to_string(),
                br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://example.com" Target="ppt/presentation.xml"/></Relationships>"#.to_vec(),
            ),
            (
                "ppt/presentation.xml".to_string(),
                br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:defaultTextStyle/></p:presentation>"#.to_vec(),
            ),
        ];
        verify_pptx_package(&base).expect("valid package passes");

        let mut dangling = base.clone();
        dangling.push((
            "ppt/_rels/presentation.xml.rels".to_string(),
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://example.com" Target="slides/missing.xml"/></Relationships>"#.to_vec(),
        ));
        assert!(verify_pptx_package(&dangling).is_err());

        let mut dup_id = base.clone();
        dup_id[2].1 = br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:defaultTextStyle/><p:cNvPr id="1" name="a"/><p:cNvPr id="1" name="b"/></p:presentation>"#.to_vec();
        assert!(verify_pptx_package(&dup_id).is_err());

        let mut bad_color = base.clone();
        bad_color[2].1 = br##"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:defaultTextStyle/><a:srgbClr val="#FF0000"/></p:presentation>"##.to_vec();
        assert!(verify_pptx_package(&bad_color).is_err());

        // Missing reverse Override in [Content_Types].xml
        let mut missing_override = base.clone();
        missing_override.push((
            "ppt/slides/slide1.xml".to_string(),
            br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#
                .to_vec(),
        ));
        assert!(verify_pptx_package(&missing_override).is_err());

        // Slide <p:sp> missing <p:txBody>
        let mut missing_txbody = base.clone();
        missing_txbody[0].1 = br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/ppt/presentation.xml" ContentType="application/xml"/><Override PartName="/ppt/slides/slide1.xml" ContentType="application/xml"/></Types>"#.to_vec();
        missing_txbody.push((
            "ppt/slides/slide1.xml".to_string(),
            br#"<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:sp/></p:sld>"#.to_vec(),
        ));
        assert!(verify_pptx_package(&missing_txbody).is_err());

        // Negative a:ext
        let mut neg_ext = base;
        neg_ext[2].1 = br#"<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><p:defaultTextStyle/><a:ext cx="-1" cy="10"/></p:presentation>"#.to_vec();
        assert!(verify_pptx_package(&neg_ext).is_err());
    }

    #[test]
    fn builds_pptx_with_native_charts_and_embedded_xlsx() {
        let svg1 = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <rect width="1280" height="720" fill="#FFFFFF"/>
            <g data-pptx-replace-with="chart" data-x="60" data-y="120" data-width="560" data-height="420">
                <metadata type="application/json">
                    {"type":"column","title":"売上推移","categories":["2023","2024","2025"],"series":[{"name":"A社","values":[120,145,168],"color":"#2563EB"},{"name":"B社","values":[95,110,132],"color":"#F97316"}]}
                </metadata>
                <rect x="60" y="120" width="560" height="420" fill="#F8FAFC"/>
            </g>
            <g data-pptx-replace-with="chart" data-x="660" data-y="120" data-width="560" data-height="420">
                <metadata type="application/json">
                    {"type":"line","title":"利益率推移","categories":["2023","2024","2025"],"series":[{"name":"A社","values":[8.2,9.1,10.4]}]}
                </metadata>
                <rect x="660" y="120" width="560" height="420" fill="#F8FAFC"/>
            </g>
        </svg>"##;
        let svg2 = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <rect width="1280" height="720" fill="#FFFFFF"/>
            <g data-pptx-replace-with="chart" data-x="60" data-y="120" data-width="560" data-height="420">
                <metadata type="application/json">
                    {"type":"bar","title":"部門別売上","categories":["生命","損害","資産運用"],"series":[{"name":"FY25","values":[320,180,95]}]}
                </metadata>
                <rect x="60" y="120" width="560" height="420" fill="#F8FAFC"/>
            </g>
            <g data-pptx-replace-with="chart" data-x="660" data-y="120" data-width="560" data-height="420">
                <metadata type="application/json">
                    {"type":"pie","title":"構成比","categories":["国内","海外","その他"],"series":[{"name":"比率","values":[62,28,10]}]}
                </metadata>
                <rect x="660" y="120" width="560" height="420" fill="#F8FAFC"/>
            </g>
        </svg>"##;

        let slides = vec![
            SlideInput {
                svg: svg1.to_string(),
                speaker_notes: Some("縦棒・折れ線のネイティブグラフ検証".to_string()),
            },
            SlideInput {
                svg: svg2.to_string(),
                speaker_notes: None,
            },
        ];

        let bytes = build_pptx_from_svgs(&slides, None, true).expect("build native charts pptx");
        let mut archive = assert_all_xml_well_formed(bytes);

        for i in 1..=4 {
            assert!(archive.by_name(&format!("ppt/charts/chart{i}.xml")).is_ok());
            assert!(
                archive
                    .by_name(&format!("ppt/charts/_rels/chart{i}.xml.rels"))
                    .is_ok()
            );
            assert!(
                archive
                    .by_name(&format!("ppt/embeddings/Microsoft_Excel_Worksheet{i}.xlsx"))
                    .is_ok()
            );
        }

        let mut slide1_xml = String::new();
        archive
            .by_name("ppt/slides/slide1.xml")
            .expect("slide1")
            .read_to_string(&mut slide1_xml)
            .expect("read slide1");
        assert!(slide1_xml.contains("<p:graphicFrame>"));
        assert!(slide1_xml.contains("http://schemas.openxmlformats.org/drawingml/2006/chart"));
    }

    #[test]
    fn builds_formulas_and_slide_jump_links() {
        let svg1 = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <text x="80" y="100" font-size="28" fill="#173B57">比率 <tspan data-pptx-inline-formula="\frac{a}{b}">a/b</tspan> と <a href="https://example.com"><tspan>出典</tspan></a></text>
            <g data-pptx-replace-with="formula" data-x="100" data-y="200" data-width="800" data-height="120">
                <metadata type="application/json">{"latex":"\\sqrt{x^2+y^2}","font_size":40,"color":"#173B57","align":"left"}</metadata>
                <text x="100" y="260" font-size="40">√(x²+y²)</text>
            </g>
            <a href="#slide-2"><rect x="80" y="600" width="200" height="60" fill="#2563EB"/></a>
        </svg>"##;
        let svg2 = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><text x="80" y="100"><a href="#slide-1"><tspan>戻る</tspan></a></text></svg>"##;
        for svg in [svg1, svg2] {
            let report = crate::svg::validate_svg(svg);
            assert!(report.valid, "{:?}", report.errors);
        }
        let slides: Vec<SlideInput> = [svg1, svg2]
            .iter()
            .map(|svg| SlideInput {
                svg: svg.to_string(),
                speaker_notes: None,
            })
            .collect();
        let bytes = build_pptx_from_svgs(&slides, None, false).expect("build");
        let mut archive = assert_all_xml_well_formed(bytes);
        let mut read = |name: &str| {
            let mut out = String::new();
            archive
                .by_name(name)
                .unwrap()
                .read_to_string(&mut out)
                .unwrap();
            out
        };
        let slide = read("ppt/slides/slide1.xml");
        // Inline math box + block formula, each with a preview fallback.
        assert_eq!(slide.matches("<mc:AlternateContent").count(), 2);
        assert!(slide.contains(r#"<a14:m><m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:f>"#));
        assert!(slide.contains(r#"<m:oMathParaPr><m:jc m:val="left"/></m:oMathParaPr>"#));
        assert!(slide.contains("<mc:Fallback><p:sp>"));
        assert!(
            slide.contains(r#"<a:hlinkClick r:id="rId1002" action="ppaction://hlinksldjump"/>"#)
        );
        let rels = read("ppt/slides/_rels/slide1.xml.rels");
        assert!(rels.contains(r#"Id="rId1002" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slide2.xml""#));
        assert!(rels.contains(r#"Target="https://example.com" TargetMode="External""#));
        assert!(read("ppt/slides/_rels/slide2.xml.rels").contains(r#"Target="slide1.xml""#));

        // A jump past the last slide fails the build.
        let lone = vec![SlideInput {
            svg: svg2.replace("#slide-1", "#slide-3"),
            speaker_notes: None,
        }];
        assert!(build_pptx_from_svgs(&lone, None, false).is_err());
    }

    #[test]
    fn builds_combo_and_chartex_charts_with_their_parts() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <g data-pptx-replace-with="chart" data-x="60" data-y="120" data-width="560" data-height="420">
                <metadata type="application/json">
                    {"type":"combo","categories":["Q1","Q2"],"series":[{"name":"売上","type":"column","values":[30,40]},{"name":"率","type":"line","axis":"secondary","values":[0.1,null]}],"axes":{"secondary_value":{"number_format":"0%"}}}
                </metadata>
            </g>
            <g data-pptx-replace-with="chart" data-x="660" data-y="120" data-width="560" data-height="420">
                <metadata type="application/json">
                    {"type":"waterfall","title":"増減","categories":["期首","増","期末"],"values":[100,20,120],"subtotals":[0,2],"style":{"colors":["#0F766E"]}}
                </metadata>
            </g>
        </svg>"##;
        let slides = vec![SlideInput {
            svg: svg.to_string(),
            speaker_notes: None,
        }];
        let bytes = build_pptx_from_svgs(&slides, None, true).expect("build");
        let mut archive = assert_all_xml_well_formed(bytes);
        let mut read = |name: &str| {
            let mut out = String::new();
            archive
                .by_name(name)
                .unwrap_or_else(|_| panic!("{name}"))
                .read_to_string(&mut out)
                .unwrap();
            out
        };

        let combo = read("ppt/charts/chart1.xml");
        assert!(combo.contains("<c:barChart>") && combo.contains("<c:lineChart>"));
        assert!(combo.contains(r#"<c:axId val="100004"/>"#));
        assert!(combo.contains(r#"<c:crosses val="max"/>"#));
        assert!(combo.contains(r#"formatCode="0%""#));
        // The null value leaves a gap: one cached point for the line.
        assert!(
            combo.contains(
                r#"<c:ptCount val="2"/><c:pt idx="0"><c:v>0.1</c:v></c:pt></c:numCache>"#
            )
        );

        let cx = read("ppt/charts/chart2.xml");
        assert!(cx.starts_with("<?xml") && cx.contains("<cx:chartSpace"));
        assert!(cx.contains(r#"layoutId="waterfall""#));
        assert!(cx.contains(r#"<cx:subtotals><cx:idx val="0"/><cx:idx val="2"/></cx:subtotals>"#));
        assert!(read("ppt/charts/colors2.xml").contains(r#"<a:srgbClr val="0F766E"/>"#));
        assert!(read("ppt/charts/style2.xml").contains("<cs:chartStyle"));
        let rels = read("ppt/charts/_rels/chart2.xml.rels");
        assert!(rels.contains("chartStyle") && rels.contains("chartColorStyle"));

        let types = read("[Content_Types].xml");
        assert!(types.contains(
            r#"PartName="/ppt/charts/chart2.xml" ContentType="application/vnd.ms-office.chartex+xml""#
        ));
        assert!(types.contains(r#"PartName="/ppt/charts/style2.xml""#));
        let slide_rels = read("ppt/slides/_rels/slide1.xml.rels");
        assert!(
            slide_rels.contains("http://schemas.microsoft.com/office/2014/relationships/chartEx")
        );
        let slide = read("ppt/slides/slide1.xml");
        assert!(slide.contains(
            r#"<cx:chart xmlns:cx="http://schemas.microsoft.com/office/drawing/2014/chartex""#
        ));
    }
}
