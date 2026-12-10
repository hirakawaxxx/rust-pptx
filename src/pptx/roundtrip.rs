use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::chart::{EmbeddedChart, REL_CHART, chart_rels_xml};
use super::drawingml::{EmbeddedImage, ExternalHyperlink, svg_to_slide_with_options};
use super::{
    REL_HYPERLINK, REL_IMAGE, REL_NOTES_SLIDE, REL_SLIDE, REL_SLIDE_LAYOUT, SlideInput,
    resolve_ooxml_rel_target, verify_embedded_xlsx, write_bytes_to_file, write_relationships_ext,
};

/// Options for replacing or appending slides in an existing `.pptx` archive.
#[derive(Debug, Clone, Default)]
pub struct RoundtripOptions {
    /// 1-based page replacements: `(page_index, SlideInput)`.
    pub replacements: Vec<(usize, SlideInput)>,
    /// Slides to append to the end of the presentation.
    pub appends: Vec<SlideInput>,
    /// Optional directory boundary for local `<image>` files.
    pub allowed_base_dir: Option<PathBuf>,
    /// When true, replaces `<g data-pptx-replace-with="chart">` with editable native charts.
    pub native_charts: bool,
}

/// Replaces and/or appends slides in an existing `.pptx` package while preserving
/// untouched masters, layouts, themes, media, and other slides byte-for-byte.
pub fn roundtrip_pptx_bytes(base_pptx: &[u8], opts: &RoundtripOptions) -> Result<Vec<u8>> {
    if opts.replacements.is_empty() && opts.appends.is_empty() {
        bail!("roundtrip requires at least one replacement or appended slide");
    }

    let mut entries = read_zip_entries(base_pptx)?;
    let mut index_by_path: HashMap<String, usize> = entries
        .iter()
        .enumerate()
        .map(|(i, (p, _))| (p.clone(), i))
        .collect();

    let pres_xml_bytes = entries
        .get(
            *index_by_path
                .get("ppt/presentation.xml")
                .ok_or_else(|| anyhow!("base PPTX missing ppt/presentation.xml"))?,
        )
        .map(|(_, b)| b.clone())
        .unwrap();
    let pres_rels_bytes = entries
        .get(
            *index_by_path
                .get("ppt/_rels/presentation.xml.rels")
                .ok_or_else(|| anyhow!("base PPTX missing ppt/_rels/presentation.xml.rels"))?,
        )
        .map(|(_, b)| b.clone())
        .unwrap();

    let (pres_rel_targets, mut max_pres_rid) =
        parse_rels_map("ppt/_rels/presentation.xml.rels", &pres_rels_bytes)?;
    let (existing_slides, mut max_sld_id) =
        parse_presentation_slides(&pres_xml_bytes, &pres_rel_targets)?;

    let mut next_slide_num = find_max_numbered_part(&entries, "ppt/slides/slide", ".xml") + 1;
    let mut next_chart_num =
        find_max_numbered_part(&entries, "ppt/charts/chart", ".xml").max(find_max_numbered_part(
            &entries,
            "ppt/embeddings/Microsoft_Excel_Worksheet",
            ".xlsx",
        )) + 1;
    let default_layout_target = find_default_layout_target(&entries)?;

    let mut new_overrides: Vec<(String, &'static str)> = Vec::new();
    let mut new_defaults: BTreeMap<&'static str, &'static str> = BTreeMap::new();
    let mut added_pres_rels: Vec<(String, String)> = Vec::new();
    let mut added_sld_ids: Vec<(u32, String)> = Vec::new();
    let mut media_seq = 1usize;

    // 1. Apply 1-based page replacements
    let mut seen_pages = HashSet::new();
    for (page_index, slide_input) in &opts.replacements {
        if *page_index == 0 || *page_index > existing_slides.len() {
            bail!(
                "replace page {page_index} out of range (base deck has {} slide(s))",
                existing_slides.len()
            );
        }
        if !seen_pages.insert(*page_index) {
            bail!("duplicate replace target for page {page_index}");
        }

        let target_slide_path = &existing_slides[*page_index - 1];
        let target_rels_path = slide_rels_path_for(target_slide_path)?;

        let (layout_target, notes_target) =
            extract_preserved_slide_rels(&entries, &index_by_path, &target_rels_path)
                .unwrap_or_else(|| (default_layout_target.clone(), None));

        let mut converted = svg_to_slide_with_options(
            &slide_input.svg,
            *page_index,
            opts.allowed_base_dir.as_deref(),
            opts.native_charts,
            &mut next_chart_num,
        )
        .with_context(|| format!("failed to convert replacement SVG for page {page_index}"))?;

        uniquify_media_names(&mut converted.images, &index_by_path, &mut media_seq);
        let rels_xml = build_roundtrip_slide_rels(
            &layout_target,
            notes_target.as_deref(),
            &converted.images,
            &converted.hyperlinks,
            &converted.charts,
        )?;

        upsert_entry(
            &mut entries,
            &mut index_by_path,
            target_slide_path.clone(),
            converted.xml,
        );
        upsert_entry(&mut entries, &mut index_by_path, target_rels_path, rels_xml);
        register_slide_assets(
            &mut entries,
            &mut index_by_path,
            &converted.images,
            &converted.charts,
            &mut new_overrides,
            &mut new_defaults,
        )?;
    }

    // 2. Append new slides
    for (idx, slide_input) in opts.appends.iter().enumerate() {
        let slide_num = next_slide_num;
        next_slide_num += 1;
        max_pres_rid += 1;
        max_sld_id = max_sld_id.max(255) + 1;

        let slide_path = format!("ppt/slides/slide{slide_num}.xml");
        let slide_rels_path = format!("ppt/slides/_rels/slide{slide_num}.xml.rels");
        let pres_rid = format!("rId{max_pres_rid}");
        let rel_target = format!("slides/slide{slide_num}.xml");

        let mut converted = svg_to_slide_with_options(
            &slide_input.svg,
            slide_num,
            opts.allowed_base_dir.as_deref(),
            opts.native_charts,
            &mut next_chart_num,
        )
        .with_context(|| format!("failed to convert appended SVG #{}", idx + 1))?;

        uniquify_media_names(&mut converted.images, &index_by_path, &mut media_seq);
        let rels_xml = build_roundtrip_slide_rels(
            &default_layout_target,
            None,
            &converted.images,
            &converted.hyperlinks,
            &converted.charts,
        )?;

        upsert_entry(
            &mut entries,
            &mut index_by_path,
            slide_path.clone(),
            converted.xml,
        );
        upsert_entry(&mut entries, &mut index_by_path, slide_rels_path, rels_xml);
        new_overrides.push((
            format!("/{slide_path}"),
            "application/vnd.openxmlformats-officedocument.presentationml.slide+xml",
        ));

        register_slide_assets(
            &mut entries,
            &mut index_by_path,
            &converted.images,
            &converted.charts,
            &mut new_overrides,
            &mut new_defaults,
        )?;

        added_pres_rels.push((pres_rid.clone(), rel_target));
        added_sld_ids.push((max_sld_id, pres_rid));
    }

    // 3. Patch presentation.xml.rels & presentation.xml if any slides were appended
    if !added_pres_rels.is_empty() {
        let updated_pres_rels = patch_presentation_rels(&pres_rels_bytes, &added_pres_rels)?;
        upsert_entry(
            &mut entries,
            &mut index_by_path,
            "ppt/_rels/presentation.xml.rels".to_string(),
            updated_pres_rels,
        );

        let updated_pres_xml = patch_presentation_xml(&pres_xml_bytes, &added_sld_ids)?;
        upsert_entry(
            &mut entries,
            &mut index_by_path,
            "ppt/presentation.xml".to_string(),
            updated_pres_xml,
        );
    }

    // 4. Patch [Content_Types].xml with any new overrides/defaults
    if !new_overrides.is_empty() || !new_defaults.is_empty() {
        let ct_idx = *index_by_path
            .get("[Content_Types].xml")
            .ok_or_else(|| anyhow!("base PPTX missing [Content_Types].xml"))?;
        let updated_ct = patch_content_types(&entries[ct_idx].1, &new_overrides, &new_defaults)?;
        entries[ct_idx].1 = updated_ct;
    }

    verify_roundtrip_package(&entries).context("roundtrip OOXML postflight verification failed")?;

    write_zip_entries(&entries)
}

/// Reads `base_path`, applies `opts`, and writes the resulting `.pptx` to `output_path`.
pub fn roundtrip_pptx_file(
    base_path: &Path,
    output_path: &Path,
    opts: &RoundtripOptions,
) -> Result<()> {
    let base_bytes = std::fs::read(base_path)
        .with_context(|| format!("failed to read base PPTX: {}", base_path.display()))?;
    let out_bytes = roundtrip_pptx_bytes(&base_bytes, opts)?;
    write_bytes_to_file(output_path, &out_bytes)
}

fn read_zip_entries(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).context("failed to open base PPTX as zip archive")?;
    let mut entries = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .with_context(|| format!("failed to read zip entry #{i}"))?;
        if file.is_dir() {
            continue;
        }
        let name = file
            .name()
            .with_context(|| format!("failed to decode zip entry #{i} name"))?
            .into_owned();
        let mut buf = Vec::with_capacity(file.size() as usize);
        file.read_to_end(&mut buf)
            .with_context(|| format!("failed to read zip entry {name}"))?;
        entries.push((name, buf));
    }
    Ok(entries)
}

fn write_zip_entries(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    let mut cursor = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut cursor);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (path, content) in entries {
        zip.start_file(path, options)
            .with_context(|| format!("failed to start zip entry {path}"))?;
        zip.write_all(content)
            .with_context(|| format!("failed to write zip entry {path}"))?;
    }
    zip.finish().context("failed to finalize roundtrip PPTX")?;
    Ok(cursor.into_inner())
}

fn upsert_entry(
    entries: &mut Vec<(String, Vec<u8>)>,
    index_by_path: &mut HashMap<String, usize>,
    path: String,
    bytes: Vec<u8>,
) {
    if let Some(&idx) = index_by_path.get(&path) {
        entries[idx].1 = bytes;
    } else {
        let idx = entries.len();
        index_by_path.insert(path.clone(), idx);
        entries.push((path, bytes));
    }
}

fn parse_rels_map(rels_path: &str, bytes: &[u8]) -> Result<(HashMap<String, String>, usize)> {
    let xml = std::str::from_utf8(bytes).with_context(|| format!("{rels_path}: invalid UTF-8"))?;
    let doc =
        roxmltree::Document::parse(xml).with_context(|| format!("{rels_path}: invalid XML"))?;
    let mut map = HashMap::new();
    let mut max_rid = 0usize;
    for node in doc
        .descendants()
        .filter(|n| n.tag_name().name() == "Relationship")
    {
        if let Some(id) = node.attribute("Id") {
            if let Some(num) = id.strip_prefix("rId").and_then(|s| s.parse::<usize>().ok()) {
                max_rid = max_rid.max(num);
            }
            if let Some(target) = node.attribute("Target") {
                map.insert(id.to_string(), resolve_ooxml_rel_target(rels_path, target));
            }
        }
    }
    Ok((map, max_rid))
}

fn parse_presentation_slides(
    pres_xml_bytes: &[u8],
    rel_targets: &HashMap<String, String>,
) -> Result<(Vec<String>, u32)> {
    let xml = std::str::from_utf8(pres_xml_bytes).context("presentation.xml: invalid UTF-8")?;
    let doc = roxmltree::Document::parse(xml).context("presentation.xml: invalid XML")?;
    let mut slides = Vec::new();
    let mut max_sld_id = 255u32;
    for node in doc.descendants().filter(|n| n.tag_name().name() == "sldId") {
        let id = node
            .attribute("id")
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(|| anyhow!("presentation.xml: <p:sldId> missing numeric id"))?;
        max_sld_id = max_sld_id.max(id);
        let rid = node
            .attributes()
            .find(|a| a.name() == "id" && a.namespace().is_some())
            .map(|a| a.value())
            .ok_or_else(|| anyhow!("presentation.xml: <p:sldId> missing r:id"))?;
        let target = rel_targets
            .get(rid)
            .ok_or_else(|| anyhow!("presentation.xml: unresolved slide r:id {rid:?}"))?;
        slides.push(target.clone());
    }
    Ok((slides, max_sld_id))
}

fn find_max_numbered_part(entries: &[(String, Vec<u8>)], prefix: &str, suffix: &str) -> usize {
    entries
        .iter()
        .filter_map(|(path, _)| {
            path.strip_prefix(prefix)?
                .strip_suffix(suffix)?
                .parse::<usize>()
                .ok()
        })
        .max()
        .unwrap_or(0)
}

fn find_default_layout_target(entries: &[(String, Vec<u8>)]) -> Result<String> {
    let mut fallback: Option<String> = None;
    for (path, bytes) in entries {
        if let Some(file_name) = path.strip_prefix("ppt/slideLayouts/")
            && file_name.ends_with(".xml")
            && !file_name.contains('/')
        {
            let target = format!("../slideLayouts/{file_name}");
            if let Ok(xml) = std::str::from_utf8(bytes)
                && let Ok(doc) = roxmltree::Document::parse(xml)
                && doc.root_element().attribute("type") == Some("blank")
            {
                return Ok(target);
            }
            if file_name == "slideLayout1.xml" || fallback.is_none() {
                fallback = Some(target);
            }
        }
    }
    fallback.ok_or_else(|| anyhow!("base PPTX contains no slideLayouts"))
}

fn slide_rels_path_for(slide_path: &str) -> Result<String> {
    let (dir, file) = slide_path
        .rsplit_once('/')
        .ok_or_else(|| anyhow!("unexpected slide path: {slide_path}"))?;
    Ok(format!("{dir}/_rels/{file}.rels"))
}

fn extract_preserved_slide_rels(
    entries: &[(String, Vec<u8>)],
    index_by_path: &HashMap<String, usize>,
    rels_path: &str,
) -> Option<(String, Option<String>)> {
    let &idx = index_by_path.get(rels_path)?;
    let xml = std::str::from_utf8(&entries[idx].1).ok()?;
    let doc = roxmltree::Document::parse(xml).ok()?;
    let mut layout = None;
    let mut notes = None;
    for node in doc
        .descendants()
        .filter(|n| n.tag_name().name() == "Relationship")
    {
        let rel_type = node.attribute("Type").unwrap_or_default();
        let target = node.attribute("Target")?;
        if rel_type == REL_SLIDE_LAYOUT && layout.is_none() {
            layout = Some(target.to_string());
        } else if rel_type == REL_NOTES_SLIDE && notes.is_none() {
            notes = Some(target.to_string());
        }
    }
    Some((layout?, notes))
}

fn uniquify_media_names(
    images: &mut [EmbeddedImage],
    index_by_path: &HashMap<String, usize>,
    media_seq: &mut usize,
) {
    for img in images {
        loop {
            let candidate = format!("rt_img{}.{}", *media_seq, img.extension);
            *media_seq += 1;
            let full = format!("ppt/media/{candidate}");
            if !index_by_path.contains_key(&full) {
                img.media_name = candidate;
                break;
            }
        }
    }
}

fn build_roundtrip_slide_rels(
    layout_target: &str,
    notes_target: Option<&str>,
    images: &[EmbeddedImage],
    hyperlinks: &[ExternalHyperlink],
    charts: &[EmbeddedChart],
) -> Result<Vec<u8>> {
    let mut owned: Vec<(String, &'static str, String, Option<&'static str>)> = vec![(
        "rId1".to_string(),
        REL_SLIDE_LAYOUT,
        layout_target.to_string(),
        None,
    )];
    if let Some(notes) = notes_target {
        owned.push(("rId2".to_string(), REL_NOTES_SLIDE, notes.to_string(), None));
    }
    for img in images {
        owned.push((
            img.rel_id.clone(),
            REL_IMAGE,
            format!("../media/{}", img.media_name),
            None,
        ));
    }
    for link in hyperlinks {
        owned.push((
            link.rel_id.clone(),
            REL_HYPERLINK,
            link.target_url.clone(),
            Some("External"),
        ));
    }
    for chart in charts {
        owned.push((
            chart.rel_id.clone(),
            REL_CHART,
            format!("../charts/chart{}.xml", chart.chart_index),
            None,
        ));
    }
    let borrowed: Vec<(&str, &str, &str, Option<&str>)> = owned
        .iter()
        .map(|(id, rel_type, target, mode)| (id.as_str(), *rel_type, target.as_str(), *mode))
        .collect();
    write_relationships_ext(&borrowed)
}

fn register_slide_assets(
    entries: &mut Vec<(String, Vec<u8>)>,
    index_by_path: &mut HashMap<String, usize>,
    images: &[EmbeddedImage],
    charts: &[EmbeddedChart],
    new_overrides: &mut Vec<(String, &'static str)>,
    new_defaults: &mut BTreeMap<&'static str, &'static str>,
) -> Result<()> {
    for img in images {
        upsert_entry(
            entries,
            index_by_path,
            format!("ppt/media/{}", img.media_name),
            img.bytes.clone(),
        );
        new_defaults.insert(img.extension, img.content_type);
    }
    for chart in charts {
        let chart_path = format!("ppt/charts/chart{}.xml", chart.chart_index);
        upsert_entry(
            entries,
            index_by_path,
            chart_path.clone(),
            chart.chart_xml.clone(),
        );
        upsert_entry(
            entries,
            index_by_path,
            format!("ppt/charts/_rels/chart{}.xml.rels", chart.chart_index),
            chart_rels_xml(chart.chart_index)?,
        );
        upsert_entry(
            entries,
            index_by_path,
            format!(
                "ppt/embeddings/Microsoft_Excel_Worksheet{}.xlsx",
                chart.chart_index
            ),
            chart.xlsx_bytes.clone(),
        );
        new_overrides.push((
            format!("/{chart_path}"),
            "application/vnd.openxmlformats-officedocument.drawingml.chart+xml",
        ));
        new_defaults.insert(
            "xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        );
    }
    Ok(())
}

fn patch_presentation_rels(bytes: &[u8], added: &[(String, String)]) -> Result<Vec<u8>> {
    let xml = std::str::from_utf8(bytes).context("presentation.xml.rels: invalid UTF-8")?;
    let mut insert = String::new();
    for (rid, target) in added {
        insert.push_str(&format!(
            r#"<Relationship Id="{rid}" Type="{REL_SLIDE}" Target="{target}"/>"#
        ));
    }
    let pos = xml
        .rfind("</Relationships>")
        .ok_or_else(|| anyhow!("presentation.xml.rels missing </Relationships>"))?;
    let mut out = String::with_capacity(xml.len() + insert.len());
    out.push_str(&xml[..pos]);
    out.push_str(&insert);
    out.push_str(&xml[pos..]);
    Ok(out.into_bytes())
}

fn patch_presentation_xml(bytes: &[u8], added: &[(u32, String)]) -> Result<Vec<u8>> {
    let xml = std::str::from_utf8(bytes).context("presentation.xml: invalid UTF-8")?;
    let mut insert = String::new();
    for (sld_id, rid) in added {
        insert.push_str(&format!(r#"<p:sldId id="{sld_id}" r:id="{rid}"/>"#));
    }
    if let Some(pos) = xml.rfind("</p:sldIdLst>") {
        let mut out = String::with_capacity(xml.len() + insert.len());
        out.push_str(&xml[..pos]);
        out.push_str(&insert);
        out.push_str(&xml[pos..]);
        return Ok(out.into_bytes());
    }
    if let Some(pos) = xml.find("<p:sldIdLst/>") {
        let mut out = String::with_capacity(xml.len() + insert.len() + 20);
        out.push_str(&xml[..pos]);
        out.push_str("<p:sldIdLst>");
        out.push_str(&insert);
        out.push_str("</p:sldIdLst>");
        out.push_str(&xml[pos + "<p:sldIdLst/>".len()..]);
        return Ok(out.into_bytes());
    }
    let pos = xml
        .find("<p:sldSz")
        .or_else(|| xml.rfind("</p:presentation>"))
        .ok_or_else(|| anyhow!("presentation.xml missing <p:sldIdLst> and <p:sldSz>"))?;
    let mut out = String::with_capacity(xml.len() + insert.len() + 30);
    out.push_str(&xml[..pos]);
    out.push_str("<p:sldIdLst>");
    out.push_str(&insert);
    out.push_str("</p:sldIdLst>");
    out.push_str(&xml[pos..]);
    Ok(out.into_bytes())
}

fn patch_content_types(
    bytes: &[u8],
    new_overrides: &[(String, &'static str)],
    new_defaults: &BTreeMap<&'static str, &'static str>,
) -> Result<Vec<u8>> {
    let xml = std::str::from_utf8(bytes).context("[Content_Types].xml: invalid UTF-8")?;
    let doc = roxmltree::Document::parse(xml).context("[Content_Types].xml: invalid XML")?;

    let mut existing_defaults: HashSet<String> = HashSet::new();
    let mut existing_overrides: HashSet<String> = HashSet::new();
    for node in doc.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "Default" => {
                if let Some(ext) = node.attribute("Extension") {
                    existing_defaults.insert(ext.to_ascii_lowercase());
                }
            }
            "Override" => {
                if let Some(part) = node.attribute("PartName") {
                    existing_overrides.insert(part.to_string());
                }
            }
            _ => {}
        }
    }

    let mut default_insert = String::new();
    for (&ext, &ct) in new_defaults {
        if !existing_defaults.contains(&ext.to_ascii_lowercase()) {
            default_insert.push_str(&format!(
                r#"<Default Extension="{ext}" ContentType="{ct}"/>"#
            ));
        }
    }

    let mut override_insert = String::new();
    for (part, ct) in new_overrides {
        if !existing_overrides.contains(part) {
            override_insert.push_str(&format!(
                r#"<Override PartName="{part}" ContentType="{ct}"/>"#
            ));
        }
    }

    let mut out = xml.to_string();
    if !default_insert.is_empty() {
        let insert_pos = out
            .find("<Override")
            .or_else(|| out.rfind("</Types>"))
            .ok_or_else(|| anyhow!("[Content_Types].xml missing </Types>"))?;
        out.insert_str(insert_pos, &default_insert);
    }
    if !override_insert.is_empty() {
        let insert_pos = out
            .rfind("</Types>")
            .ok_or_else(|| anyhow!("[Content_Types].xml missing </Types>"))?;
        out.insert_str(insert_pos, &override_insert);
    }
    Ok(out.into_bytes())
}

fn verify_roundtrip_package(entries: &[(String, Vec<u8>)]) -> Result<()> {
    let paths: HashSet<&str> = entries.iter().map(|(p, _)| p.as_str()).collect();
    let entries_map: HashMap<&str, &[u8]> = entries
        .iter()
        .map(|(p, b)| (p.as_str(), b.as_slice()))
        .collect();
    let mut rels_targets: HashMap<&str, Vec<String>> = HashMap::new();

    for (path, bytes) in entries {
        if !(path.ends_with(".xml") || path.ends_with(".rels")) {
            continue;
        }
        let xml = std::str::from_utf8(bytes)
            .with_context(|| format!("{path}: entry is not valid UTF-8"))?;
        let doc =
            roxmltree::Document::parse(xml).with_context(|| format!("{path}: invalid XML"))?;

        if path.ends_with(".rels") {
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
            rels_targets.insert(path.as_str(), resolved_list);
        } else if path == "[Content_Types].xml" {
            for node in doc
                .descendants()
                .filter(|n| n.tag_name().name() == "Override")
            {
                if let Some(part) = node.attribute("PartName")
                    && !paths.contains(part.trim_start_matches('/'))
                {
                    bail!("[Content_Types].xml: Override PartName {part:?} missing from package");
                }
            }
        }
    }

    for &path in &paths {
        if path.starts_with("ppt/charts/chart") && path.ends_with(".xml") {
            let num = path
                .trim_start_matches("ppt/charts/chart")
                .trim_end_matches(".xml");
            let chart_rels = format!("ppt/charts/_rels/chart{num}.xml.rels");
            if let Some(targets) = rels_targets.get(chart_rels.as_str()) {
                for target in targets {
                    if target.ends_with(".xlsx")
                        && let Some(xlsx_bytes) = entries_map.get(target.as_str())
                    {
                        verify_embedded_xlsx(target, xlsx_bytes)?;
                    }
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pptx::{build_pptx_from_svgs, build_pptx_from_svgs_with_options};

    #[test]
    fn roundtrip_replaces_and_appends_slides_preserving_existing_deck_and_charts() {
        let base_svg1 = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <rect width="1280" height="720" fill="#FFFFFF"/>
            <text x="60" y="80" font-size="32" fill="#111111">Base Slide 1</text>
            <g data-pptx-replace-with="chart" data-x="60" data-y="140" data-width="480" data-height="360">
                <metadata type="application/json">
                    {"type":"column","title":"Base Chart","categories":["A","B"],"series":[{"name":"S1","values":[10,20]}]}
                </metadata>
                <rect x="60" y="140" width="480" height="360" fill="#F1F5F9"/>
            </g>
        </svg>"##;
        let base_svg2 = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <rect width="1280" height="720" fill="#FFFFFF"/>
            <text x="60" y="80" font-size="32" fill="#111111">Base Slide 2 (To Replace)</text>
        </svg>"##;

        let base_bytes = build_pptx_from_svgs_with_options(
            &[
                SlideInput {
                    svg: base_svg1.to_string(),
                    speaker_notes: None,
                },
                SlideInput {
                    svg: base_svg2.to_string(),
                    speaker_notes: Some("Keep base notes".to_string()),
                },
            ],
            None,
            true,
        )
        .expect("build base deck");

        let replace_svg2 = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <rect width="1280" height="720" fill="#F8FAFC"/>
            <text x="60" y="80" font-size="32" fill="#0F172A">Replaced Slide 2</text>
        </svg>"##;
        let append_svg3 = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <rect width="1280" height="720" fill="#FFFFFF"/>
            <text x="60" y="80" font-size="32" fill="#0F172A">Appended Slide 3</text>
            <g data-pptx-replace-with="chart" data-x="60" data-y="140" data-width="480" data-height="360">
                <metadata type="application/json">
                    {"type":"pie","title":"Appended Chart","categories":["X","Y"],"series":[{"name":"Share","values":[60,40]}]}
                </metadata>
                <rect x="60" y="140" width="480" height="360" fill="#F1F5F9"/>
            </g>
        </svg>"##;

        let out_bytes = roundtrip_pptx_bytes(
            &base_bytes,
            &RoundtripOptions {
                replacements: vec![(
                    2,
                    SlideInput {
                        svg: replace_svg2.to_string(),
                        speaker_notes: None,
                    },
                )],
                appends: vec![SlideInput {
                    svg: append_svg3.to_string(),
                    speaker_notes: None,
                }],
                allowed_base_dir: None,
                native_charts: true,
            },
        )
        .expect("roundtrip pptx");

        let mut archive = ZipArchive::new(Cursor::new(out_bytes)).expect("open roundtrip zip");
        // Untouched slide 1 + chart 1 preserved
        let mut s1 = String::new();
        archive
            .by_name("ppt/slides/slide1.xml")
            .expect("slide1")
            .read_to_string(&mut s1)
            .expect("read slide1");
        assert!(s1.contains("Base Slide 1"));
        assert!(archive.by_name("ppt/charts/chart1.xml").is_ok());

        // Slide 2 replaced while keeping notesSlide2 link
        let mut s2 = String::new();
        archive
            .by_name("ppt/slides/slide2.xml")
            .expect("slide2")
            .read_to_string(&mut s2)
            .expect("read slide2");
        assert!(s2.contains("Replaced Slide 2"));
        let mut s2_rels = String::new();
        archive
            .by_name("ppt/slides/_rels/slide2.xml.rels")
            .expect("slide2 rels")
            .read_to_string(&mut s2_rels)
            .expect("read slide2 rels");
        assert!(s2_rels.contains("notesSlide2.xml"));

        // Slide 3 appended with non-colliding chart2
        let mut s3 = String::new();
        archive
            .by_name("ppt/slides/slide3.xml")
            .expect("slide3")
            .read_to_string(&mut s3)
            .expect("read slide3");
        assert!(s3.contains("Appended Slide 3"));
        assert!(archive.by_name("ppt/charts/chart2.xml").is_ok());
        assert!(
            archive
                .by_name("ppt/embeddings/Microsoft_Excel_Worksheet2.xlsx")
                .is_ok()
        );
    }

    #[test]
    fn roundtrip_rejects_out_of_range_replace_page() {
        let base_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"/>"#;
        let base_bytes = build_pptx_from_svgs(&[SlideInput {
            svg: base_svg.to_string(),
            speaker_notes: None,
        }])
        .expect("build base");

        let err = roundtrip_pptx_bytes(
            &base_bytes,
            &RoundtripOptions {
                replacements: vec![(
                    5,
                    SlideInput {
                        svg: base_svg.to_string(),
                        speaker_notes: None,
                    },
                )],
                ..RoundtripOptions::default()
            },
        );
        assert!(err.is_err());
    }
}
