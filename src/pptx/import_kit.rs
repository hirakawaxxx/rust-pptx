//! Extracts a Design Kit (1 Brand + N wireframe Layouts) from an existing `.pptx` file.

use std::io::{Cursor, Read};
use std::path::Path;

use anyhow::{Context, Result, bail};
use roxmltree::Document;
use zip::ZipArchive;

use crate::store::{
    Brand, BrandColors, BrandSpacing, BrandTokens, BrandTypography, Kit, KitSourceKind, Layout,
    LayoutPageType, PageRhythm, SaveBrandInput, SaveKitInput, SaveLayoutInput, Store,
};
use crate::svg::validate_svg;

const TARGET_W: f64 = 1280.0;
const TARGET_H: f64 = 720.0;

#[derive(Debug, Clone)]
pub struct ImportedKitResult {
    pub kit: Kit,
    pub brand: Brand,
    pub layouts: Vec<Layout>,
}

/// Imports an existing `.pptx` file into SQLite as a `Kit` + `Brand` + wireframe `Layout`s.
pub fn import_pptx_kit_from_path(
    store: &Store,
    pptx_path: &Path,
    name: &str,
    max_layouts: usize,
) -> Result<ImportedKitResult> {
    if name.trim().is_empty() {
        bail!("kit name must not be empty");
    }
    let bytes = std::fs::read(pptx_path)
        .with_context(|| format!("failed to read pptx file: {}", pptx_path.display()))?;
    import_pptx_kit_from_bytes(
        store,
        &bytes,
        name,
        Some(pptx_path.display().to_string()),
        max_layouts,
    )
}

/// Imports a `.pptx` byte slice into SQLite as a `Kit` + `Brand` + wireframe `Layout`s.
pub fn import_pptx_kit_from_bytes(
    store: &Store,
    bytes: &[u8],
    name: &str,
    source_ref: Option<String>,
    max_layouts: usize,
) -> Result<ImportedKitResult> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).context("failed to open PPTX as zip archive")?;

    let theme_xml = read_entry_text(&mut archive, "ppt/theme/theme1.xml")?;
    let tokens = theme_xml
        .as_deref()
        .map(extract_brand_tokens_from_theme)
        .unwrap_or_else(default_brand_tokens);

    let (sld_cx, sld_cy) = read_entry_text(&mut archive, "ppt/presentation.xml")?
        .as_deref()
        .and_then(extract_slide_size)
        .unwrap_or((
            super::SLIDE_WIDTH_16_9_EMU as f64,
            super::SLIDE_HEIGHT_16_9_EMU as f64,
        ));

    let mut slide_entries: Vec<(u32, String)> = Vec::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let entry_name = entry
            .name()
            .with_context(|| format!("invalid zip entry #{i} name"))?
            .into_owned();
        if let Some(rest) = entry_name.strip_prefix("ppt/slides/slide")
            && let Some(num_str) = rest.strip_suffix(".xml")
            && let Ok(num) = num_str.parse::<u32>()
        {
            slide_entries.push((num, entry_name));
        }
    }
    slide_entries.sort_by_key(|(num, _)| *num);

    if slide_entries.is_empty() {
        bail!("PPTX contains no slides under ppt/slides/slide*.xml");
    }

    let limit = max_layouts.clamp(1, 30);
    let total_selected = slide_entries.len().min(limit);

    let kit = store.save_kit(SaveKitInput {
        id: None,
        name: name.to_string(),
        description: Some(format!(
            "Imported from PPTX ({total_selected} slide layout(s) extracted)"
        )),
        source_kind: KitSourceKind::Pptx,
        source_ref,
    })?;

    let brand = store.save_brand(SaveBrandInput {
        id: None,
        kit_id: Some(kit.id.clone()),
        name: format!("{name} Brand"),
        tokens,
        guidelines: Some(
            "Extracted from PPTX theme1.xml (clrScheme & fontScheme). Match palette and hierarchy consistently."
                .to_string(),
        ),
    })?;

    let mut layouts = Vec::new();
    for (idx, (slide_num, entry_path)) in slide_entries.into_iter().take(limit).enumerate() {
        let Some(slide_xml) = read_entry_text(&mut archive, &entry_path)? else {
            continue;
        };
        let boxes = extract_slide_boxes(&slide_xml, sld_cx, sld_cy);
        if boxes.is_empty() {
            continue;
        }
        let page_type = infer_page_type(idx, total_selected, &boxes);
        let page_rhythm = match page_type {
            LayoutPageType::Cover | LayoutPageType::Section => PageRhythm::Statement,
            LayoutPageType::Toc | LayoutPageType::Ending => PageRhythm::Focus,
            LayoutPageType::Content if boxes.len() <= 3 => PageRhythm::Focus,
            LayoutPageType::Content if boxes.len() <= 6 => PageRhythm::Standard,
            LayoutPageType::Content => PageRhythm::Dense,
        };
        let svg_content = render_wireframe_svg(&boxes);
        if !validate_svg(&svg_content).valid {
            continue;
        }
        let layout = store.save_layout(SaveLayoutInput {
            id: None,
            kit_id: Some(kit.id.clone()),
            name: format!("{name} — Slide {slide_num:02}"),
            page_type,
            page_rhythm: Some(page_rhythm),
            svg_content,
        })?;
        layouts.push(layout);
    }

    Ok(ImportedKitResult {
        kit,
        brand,
        layouts,
    })
}

fn read_entry_text(archive: &mut ZipArchive<Cursor<&[u8]>>, path: &str) -> Result<Option<String>> {
    match archive.by_name(path) {
        Ok(mut file) => {
            let mut s = String::new();
            file.read_to_string(&mut s)
                .with_context(|| format!("failed to read {path} as UTF-8"))?;
            Ok(Some(s))
        }
        Err(zip::result::ZipError::FileNotFound) => Ok(None),
        Err(err) => Err(err.into()),
    }
}

fn default_brand_tokens() -> BrandTokens {
    BrandTokens {
        colors: BrandColors {
            bg: "#FFFFFF".to_string(),
            surface: "#F4F4F5".to_string(),
            primary: "#18181B".to_string(),
            accent: "#2563EB".to_string(),
            text: "#18181B".to_string(),
            muted: "#52525B".to_string(),
            border: "#E4E4E7".to_string(),
            dark_bg: Some("#18181B".to_string()),
            dark_text: Some("#FFFFFF".to_string()),
        },
        typography: BrandTypography {
            heading_font: "Noto Sans JP".to_string(),
            body_font: "Noto Sans JP".to_string(),
            mono_font: Some("JetBrains Mono".to_string()),
            title_size: 44,
            heading_size: 28,
            body_size: 16,
            caption_size: 12,
        },
        spacing: BrandSpacing {
            margin_x: 64,
            margin_y: 48,
            gutter: 24,
            radius: 0,
        },
    }
}

fn extract_brand_tokens_from_theme(theme_xml: &str) -> BrandTokens {
    let mut tokens = default_brand_tokens();
    let Ok(doc) = Document::parse(theme_xml) else {
        return tokens;
    };

    if let Some(clr_scheme) = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "clrScheme")
    {
        let get_color = |slot: &str| -> Option<String> {
            let slot_node = clr_scheme
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == slot)?;
            for child in slot_node.children().filter(|c| c.is_element()) {
                let raw = match child.tag_name().name() {
                    "srgbClr" => child.attribute("val"),
                    "sysClr" => child.attribute("lastClr"),
                    _ => None,
                };
                if let Some(hex) = raw
                    && hex.len() == 6
                    && hex.chars().all(|c| c.is_ascii_hexdigit())
                {
                    return Some(format!("#{}", hex.to_ascii_uppercase()));
                }
            }
            None
        };

        if let Some(lt1) = get_color("lt1") {
            tokens.colors.bg = lt1;
        }
        if let Some(lt2) = get_color("lt2") {
            tokens.colors.surface = lt2;
        }
        if let Some(dk1) = get_color("dk1") {
            tokens.colors.text = dk1.clone();
            tokens.colors.primary = dk1.clone();
            tokens.colors.dark_bg = Some(dk1);
        }
        if let Some(dk2) = get_color("dk2") {
            tokens.colors.muted = dk2;
        }
        if let Some(accent1) = get_color("accent1") {
            tokens.colors.accent = accent1;
        }
    }

    if let Some(font_scheme) = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "fontScheme")
    {
        let get_font = |group: &str| -> Option<String> {
            let group_node = font_scheme
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == group)?;
            let ea = group_node
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == "ea")
                .and_then(|n| n.attribute("typeface"))
                .filter(|s| !s.trim().is_empty());
            let latin = group_node
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == "latin")
                .and_then(|n| n.attribute("typeface"))
                .filter(|s| !s.trim().is_empty());
            ea.or(latin).map(String::from)
        };
        if let Some(h) = get_font("majorFont") {
            tokens.typography.heading_font = h;
        }
        if let Some(b) = get_font("minorFont") {
            tokens.typography.body_font = b;
        }
    }

    tokens
}

fn extract_slide_size(pres_xml: &str) -> Option<(f64, f64)> {
    let doc = Document::parse(pres_xml).ok()?;
    let sld_sz = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "sldSz")?;
    let cx = sld_sz.attribute("cx")?.parse::<f64>().ok()?;
    let cy = sld_sz.attribute("cy")?.parse::<f64>().ok()?;
    if cx > 0.0 && cy > 0.0 {
        Some((cx, cy))
    } else {
        None
    }
}

#[derive(Debug, Clone)]
struct ExtractedBox {
    placeholder: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

fn extract_slide_boxes(slide_xml: &str, sld_cx: f64, sld_cy: f64) -> Vec<ExtractedBox> {
    let Ok(doc) = Document::parse(slide_xml) else {
        return Vec::new();
    };
    let sx = TARGET_W / sld_cx;
    let sy = TARGET_H / sld_cy;
    let mut boxes = Vec::new();

    for node in doc.descendants().filter(|n| n.is_element()) {
        let tag = node.tag_name().name();
        if !matches!(tag, "sp" | "pic" | "graphicFrame") {
            continue;
        }
        let Some(xfrm) = node
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "xfrm")
        else {
            continue;
        };
        let off = xfrm
            .children()
            .find(|n| n.is_element() && n.tag_name().name() == "off");
        let ext = xfrm
            .children()
            .find(|n| n.is_element() && n.tag_name().name() == "ext");
        let (Some(off), Some(ext)) = (off, ext) else {
            continue;
        };
        let (Some(x), Some(y), Some(cx), Some(cy)) = (
            off.attribute("x").and_then(|v| v.parse::<f64>().ok()),
            off.attribute("y").and_then(|v| v.parse::<f64>().ok()),
            ext.attribute("cx").and_then(|v| v.parse::<f64>().ok()),
            ext.attribute("cy").and_then(|v| v.parse::<f64>().ok()),
        ) else {
            continue;
        };

        let x = (x * sx).clamp(0.0, TARGET_W);
        let y = (y * sy).clamp(0.0, TARGET_H);
        let w = (cx * sx).min(TARGET_W - x);
        let h = (cy * sy).min(TARGET_H - y);

        // Skip full-canvas background rects and tiny decorative ticks.
        if w < 32.0 || h < 16.0 || (w >= TARGET_W * 0.96 && h >= TARGET_H * 0.96) {
            continue;
        }

        let ph_type = node
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "ph")
            .and_then(|n| n.attribute("type"))
            .map(normalize_placeholder);

        let placeholder = ph_type.unwrap_or_else(|| match tag {
            "pic" => "visual".to_string(),
            "graphicFrame" => "chart".to_string(),
            _ => {
                if y < 130.0 && w > 400.0 {
                    "title".to_string()
                } else if y > 620.0 {
                    "footer".to_string()
                } else {
                    "body".to_string()
                }
            }
        });

        boxes.push(ExtractedBox {
            placeholder,
            x: x.round(),
            y: y.round(),
            w: w.round(),
            h: h.round(),
        });
        if boxes.len() >= 12 {
            break;
        }
    }

    boxes
}

fn normalize_placeholder(raw: &str) -> String {
    match raw {
        "ctrTitle" | "title" => "title".to_string(),
        "subTitle" => "subtitle".to_string(),
        "body" | "obj" => "body".to_string(),
        "pic" => "visual".to_string(),
        "tbl" => "table".to_string(),
        "chart" => "chart".to_string(),
        "ftr" | "dt" | "sldNum" => "footer".to_string(),
        other => other.to_string(),
    }
}

fn infer_page_type(idx: usize, total: usize, boxes: &[ExtractedBox]) -> LayoutPageType {
    if idx == 0 {
        return LayoutPageType::Cover;
    }
    if total > 2 && idx + 1 == total {
        return LayoutPageType::Ending;
    }
    if boxes.len() <= 2 && boxes.iter().any(|b| b.placeholder == "title") {
        return LayoutPageType::Section;
    }
    LayoutPageType::Content
}

fn render_wireframe_svg(boxes: &[ExtractedBox]) -> String {
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720" width="1280" height="720">
  <rect x="0" y="0" width="1280" height="720" fill="#FFFFFF"/>
"##,
    );
    for (i, b) in boxes.iter().enumerate() {
        let fill = if b.placeholder == "title" {
            "#F4F4F5"
        } else {
            "#FAFAFA"
        };
        let label = format!(
            "{} ({}x{})",
            b.placeholder.to_uppercase(),
            b.w as i64,
            b.h as i64
        );
        let tx = (b.x + 12.0).min(TARGET_W - 20.0);
        let ty = (b.y + 24.0).min(TARGET_H - 8.0);
        svg.push_str(&format!(
            "  <g id=\"slot-{i}\" data-pptx-placeholder=\"{ph}\" data-pptx-bounds=\"{x} {y} {w} {h}\">\n",
            ph = b.placeholder,
            x = b.x as i64,
            y = b.y as i64,
            w = b.w as i64,
            h = b.h as i64,
        ));
        svg.push_str(&format!(
            "    <rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"{fill}\" stroke=\"#D4D4D8\" stroke-width=\"1\"/>\n",
            x = b.x as i64,
            y = b.y as i64,
            w = b.w as i64,
            h = b.h as i64,
        ));
        svg.push_str(&format!(
            "    <text x=\"{tx}\" y=\"{ty}\" font-family=\"sans-serif\" font-size=\"13\" font-weight=\"600\" fill=\"#71717A\">{label}</text>\n",
            tx = tx as i64,
            ty = ty as i64,
        ));
        svg.push_str("  </g>\n");
    }
    svg.push_str("</svg>\n");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pptx::{SlideInput, build_pptx_from_svgs};
    use crate::store::extract_layout_slots;

    #[test]
    fn imports_kit_brand_and_wireframe_layouts_from_pptx() {
        let slides = vec![
            SlideInput {
                svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
                    <rect x="0" y="0" width="1280" height="720" fill="#FFFFFF"/>
                    <rect x="64" y="160" width="900" height="120" fill="#111111"/>
                    <text x="64" y="240" font-size="44" fill="#FFFFFF">Cover Title</text>
                </svg>"##
                    .to_string(),
                speaker_notes: None,
            },
            SlideInput {
                svg: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
                    <rect x="0" y="0" width="1280" height="720" fill="#FFFFFF"/>
                    <rect x="64" y="48" width="1152" height="64" fill="#222222"/>
                    <rect x="64" y="160" width="540" height="440" fill="#EEEEEE"/>
                    <rect x="676" y="160" width="540" height="440" fill="#EEEEEE"/>
                </svg>"##
                    .to_string(),
                speaker_notes: None,
            },
        ];
        let pptx_bytes = build_pptx_from_svgs(&slides, None, false).expect("build sample pptx");

        let store = Store::open_in_memory().expect("open store");
        let imported = import_pptx_kit_from_bytes(
            &store,
            &pptx_bytes,
            "Sample Imported Deck",
            Some("/tmp/sample.pptx".to_string()),
            10,
        )
        .expect("import pptx kit");

        assert_eq!(imported.kit.source_kind, KitSourceKind::Pptx);
        assert_eq!(
            imported.brand.kit_id.as_deref(),
            Some(imported.kit.id.as_str())
        );
        assert_eq!(imported.layouts.len(), 2);
        assert_eq!(imported.layouts[0].page_type, LayoutPageType::Cover);
        assert!(!extract_layout_slots(&imported.layouts[1].svg_content).is_empty());
    }
}
