use std::str::FromStr;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use roxmltree::Document;
use serde::{Deserialize, Serialize};
use svgtypes::Color;

use crate::store::ValidationStatus;

/// Elements allowed by the MVP `ppt-master` SVG contract.
/// Any element outside this list is rejected (fail-closed).
pub const ALLOWED_ELEMENTS: &[&str] = &[
    "svg",
    "defs",
    "g",
    "a",
    "title",
    "desc",
    "rect",
    "circle",
    "ellipse",
    "line",
    "path",
    "polygon",
    "polyline",
    "text",
    "tspan",
    "image",
    "linearGradient",
    "radialGradient",
    "stop",
    "use",
    "metadata",
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewBox {
    pub min_x: f64,
    pub min_y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationError {
    pub code: String,
    pub message: String,
    pub element: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub valid: bool,
    pub view_box: Option<ViewBox>,
    pub errors: Vec<ValidationError>,
    pub warnings: Vec<ValidationError>,
}

impl ValidationReport {
    pub fn status(&self) -> ValidationStatus {
        if self.valid {
            ValidationStatus::Valid
        } else {
            ValidationStatus::Invalid
        }
    }
}

/// Validates an SVG document against the MVP `ppt-master` contract using a fail-closed policy.
pub fn validate_svg(svg: &str) -> ValidationReport {
    let mut errors = Vec::new();
    let mut reader = Reader::from_str(svg);
    reader.config_mut().trim_text(false);

    let mut buf = Vec::new();
    let mut saw_root = false;
    let mut view_box: Option<ViewBox> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let raw_name = e.name().as_ref().to_string();
                let local_name = local_element_name(&raw_name);

                if !saw_root {
                    saw_root = true;
                    if local_name != "svg" {
                        errors.push(ValidationError {
                            code: "invalid_root_element".to_string(),
                            message: format!("root element must be <svg>, found <{raw_name}>"),
                            element: Some(raw_name.clone()),
                        });
                    } else {
                        view_box = inspect_root_viewbox(e, &mut errors);
                    }
                } else if !ALLOWED_ELEMENTS.contains(&local_name) {
                    errors.push(ValidationError {
                        code: "disallowed_element".to_string(),
                        message: format!(
                            "element <{raw_name}> is not allowed by the MVP ppt-master SVG contract"
                        ),
                        element: Some(raw_name.clone()),
                    });
                }

                inspect_attributes(e, &raw_name, &mut errors);
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(err) => {
                errors.push(ValidationError {
                    code: "xml_parse_error".to_string(),
                    message: format!("malformed XML: {err}"),
                    element: None,
                });
                break;
            }
        }
        buf.clear();
    }

    if !saw_root && errors.is_empty() {
        errors.push(ValidationError {
            code: "empty_document".to_string(),
            message: "SVG document has no root element".to_string(),
            element: None,
        });
    }

    if errors.is_empty() {
        validate_chart_markers(svg, &mut errors);
    }

    if errors.is_empty()
        && let Err(err) = super::parse_svg(svg)
    {
        errors.push(ValidationError {
            code: "usvg_parse_error".to_string(),
            message: format!("failed to parse SVG with usvg: {err}"),
            element: None,
        });
    }

    let warnings = match (errors.is_empty(), view_box) {
        (true, Some(vb)) => collect_quality_warnings(svg, vb),
        _ => Vec::new(),
    };

    ValidationReport {
        valid: errors.is_empty(),
        view_box,
        errors,
        warnings,
    }
}

fn validate_chart_markers(svg: &str, errors: &mut Vec<ValidationError>) {
    let Ok(doc) = Document::parse(svg) else {
        return;
    };
    for node in doc.descendants().filter(|n| n.is_element()) {
        if node.tag_name().name() == "metadata" {
            let in_allowed_group = node.parent_element().is_some_and(|p| {
                super::chart::is_chart_marker_group(p) || super::table::is_table_marker_group(p)
            });
            if !in_allowed_group {
                errors.push(ValidationError {
                    code: "disallowed_metadata_location".to_string(),
                    message: "<metadata> is only allowed directly inside <g data-pptx-replace-with=\"chart|table\">".to_string(),
                    element: Some("metadata".to_string()),
                });
            }
        } else if super::chart::is_chart_marker_group(node)
            && let Err(msg) = super::chart::parse_and_validate_chart_group(node)
        {
            errors.push(ValidationError {
                code: "invalid_chart_metadata".to_string(),
                message: msg,
                element: Some("g".to_string()),
            });
        } else if super::table::is_table_marker_group(node)
            && let Err(msg) = super::table::parse_and_validate_table_group(node)
        {
            errors.push(ValidationError {
                code: "invalid_table_metadata".to_string(),
                message: msg,
                element: Some("g".to_string()),
            });
        }
    }
}

fn collect_quality_warnings(svg: &str, vb: ViewBox) -> Vec<ValidationError> {
    let Ok(doc) = Document::parse(svg) else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    let mut bg_rgb: (u8, u8, u8) = (255, 255, 255);
    let mut found_bg = false;
    let mut text_boxes: Vec<(f64, f64, f64, f64, String)> = Vec::new();

    for node in doc.descendants().filter(|n| n.is_element()) {
        let tag = node.tag_name().name();
        match tag {
            "rect" => {
                let x = attr_num(node, "x").unwrap_or(0.0);
                let y = attr_num(node, "y").unwrap_or(0.0);
                let w = attr_num(node, "width").unwrap_or(0.0);
                let h = attr_num(node, "height").unwrap_or(0.0);
                // shortcut: detect solid full-canvas bg rect only; upgrade to resvg pixel sampling for gradient/card backgrounds
                if !found_bg
                    && w >= vb.width * 0.8
                    && h >= vb.height * 0.8
                    && let Some(fill) = node.attribute("fill").and_then(parse_hex_or_css_rgb)
                {
                    bg_rgb = fill;
                    found_bg = true;
                }
                if w > 0.0
                    && h > 0.0
                    && !has_ancestor_transform(node)
                    && is_out_of_viewbox(x, y, x + w, y + h, vb)
                {
                    warnings.push(ValidationError {
                        code: "canvas_overflow".to_string(),
                        message: format!(
                            "<rect> ({x:.0},{y:.0} {}x{}) extends outside viewBox",
                            w.round(),
                            h.round()
                        ),
                        element: Some("rect".to_string()),
                    });
                }
            }
            "text" | "tspan" => {
                if let Some(fs) = attr_num(node, "font-size")
                    && fs < 12.0
                {
                    warnings.push(ValidationError {
                        code: "small_font_size".to_string(),
                        message: format!(
                            "<{tag}> font-size {fs}px is below recommended minimum (12px)"
                        ),
                        element: Some(tag.to_string()),
                    });
                }
                if tag == "text" {
                    let fs = attr_num(node, "font-size").unwrap_or(16.0);
                    if let Some(fill) = node.attribute("fill").and_then(parse_hex_or_css_rgb) {
                        let ratio = contrast_ratio(fill, bg_rgb);
                        if ratio < 3.0 {
                            warnings.push(ValidationError {
                                code: "low_contrast".to_string(),
                                message: format!(
                                    "<text> contrast ratio {ratio:.2}:1 against slide background is below 3.0:1"
                                ),
                                element: Some("text".to_string()),
                            });
                        }
                    }

                    let lines = collect_text_lines(node);
                    let first_line = lines.first().map(String::as_str).unwrap_or("");
                    if !lines.is_empty() && !has_ancestor_transform(node) {
                        let x = attr_num(node, "x").unwrap_or(0.0);
                        let y = attr_num(node, "y").unwrap_or(0.0);
                        // shortcut: axis-aligned estimated text box; upgrade to font glyph metrics if false positives appear
                        let est_w: f64 = lines
                            .iter()
                            .map(|line| {
                                line.chars()
                                    .map(|c| if c.is_ascii() { fs * 0.6 } else { fs * 1.0 })
                                    .sum::<f64>()
                            })
                            .fold(0.0_f64, f64::max);
                        let left = match node.attribute("text-anchor") {
                            Some("middle") => x - est_w * 0.5,
                            Some("end") => x - est_w,
                            _ => x,
                        };
                        let top = y - fs * 0.85;
                        let right = left + est_w;
                        let bottom = top + (lines.len() as f64) * fs * 1.25;

                        if is_out_of_viewbox(left, top, right, bottom, vb) {
                            warnings.push(ValidationError {
                                code: "canvas_overflow".to_string(),
                                message: format!(
                                    "<text> '{}' may extend outside viewBox",
                                    first_line.chars().take(24).collect::<String>()
                                ),
                                element: Some("text".to_string()),
                            });
                        }

                        if let Some((bx, by, bw, bh)) = nearest_pptx_bounds(node) {
                            const PAD: f64 = 8.0;
                            if left < bx - PAD
                                || top < by - PAD
                                || right > bx + bw + PAD
                                || bottom > by + bh + PAD
                            {
                                warnings.push(ValidationError {
                                    code: "bounds_overflow".to_string(),
                                    message: format!(
                                        "<text> '{}' may overflow data-pptx-bounds ({bx} {by} {bw} {bh})",
                                        first_line.chars().take(24).collect::<String>()
                                    ),
                                    element: Some("text".to_string()),
                                });
                            }
                        }

                        for (ox1, oy1, ox2, oy2, other) in &text_boxes {
                            let iw = right.min(*ox2) - left.max(*ox1);
                            let ih = bottom.min(*oy2) - top.max(*oy1);
                            if iw > 4.0 && ih > 4.0 {
                                warnings.push(ValidationError {
                                    code: "text_overlap".to_string(),
                                    message: format!(
                                        "<text> '{}' overlaps with '{}'",
                                        first_line.chars().take(16).collect::<String>(),
                                        other
                                    ),
                                    element: Some("text".to_string()),
                                });
                                break;
                            }
                        }
                        text_boxes.push((
                            left,
                            top,
                            right,
                            bottom,
                            first_line.chars().take(16).collect(),
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    super::slop::collect_slop_warnings(&doc, vb, &mut warnings);
    warnings
}

fn collect_text_lines(node: roxmltree::Node<'_, '_>) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for child in node.children() {
        if child.is_text() {
            let t = child.text().unwrap_or("").trim();
            if !t.is_empty() {
                current.push_str(t);
            }
        } else if child.is_element() && child.tag_name().name() == "tspan" {
            let starts_new = !current.is_empty()
                && (attr_num(child, "dy").is_some_and(|dy| dy > 0.0)
                    || attr_num(child, "y").is_some());
            if starts_new {
                lines.push(std::mem::take(&mut current));
            }
            let t: String = child
                .descendants()
                .filter(|n| n.is_text())
                .filter_map(|n| n.text())
                .collect();
            let t = t.trim();
            if !t.is_empty() {
                current.push_str(t);
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn attr_num(node: roxmltree::Node<'_, '_>, name: &str) -> Option<f64> {
    let raw = node.attribute(name)?.trim();
    raw.strip_suffix("px").unwrap_or(raw).parse::<f64>().ok()
}

fn has_ancestor_transform(node: roxmltree::Node<'_, '_>) -> bool {
    node.ancestors().any(|a| a.attribute("transform").is_some())
}

fn nearest_pptx_bounds(node: roxmltree::Node<'_, '_>) -> Option<(f64, f64, f64, f64)> {
    for anc in node.ancestors() {
        let Some(raw) = anc.attribute("data-pptx-bounds") else {
            continue;
        };
        let nums: Vec<f64> = raw
            .split_whitespace()
            .filter_map(|s| s.parse::<f64>().ok())
            .collect();
        if nums.len() == 4 && nums.iter().all(|v| v.is_finite()) && nums[2] > 0.0 && nums[3] > 0.0 {
            return Some((nums[0], nums[1], nums[2], nums[3]));
        }
    }
    None
}

fn is_out_of_viewbox(x1: f64, y1: f64, x2: f64, y2: f64, vb: ViewBox) -> bool {
    const EPS: f64 = 1.0;
    x1 < vb.min_x - EPS
        || y1 < vb.min_y - EPS
        || x2 > vb.min_x + vb.width + EPS
        || y2 > vb.min_y + vb.height + EPS
}

fn parse_hex_or_css_rgb(raw: &str) -> Option<(u8, u8, u8)> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("none") || trimmed.starts_with("url(") {
        return None;
    }
    Color::from_str(trimmed)
        .ok()
        .map(|c| (c.red, c.green, c.blue))
}

fn relative_luminance((r, g, b): (u8, u8, u8)) -> f64 {
    let ch = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
}

fn contrast_ratio(c1: (u8, u8, u8), c2: (u8, u8, u8)) -> f64 {
    let l1 = relative_luminance(c1);
    let l2 = relative_luminance(c2);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn local_element_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn inspect_root_viewbox(e: &BytesStart<'_>, errors: &mut Vec<ValidationError>) -> Option<ViewBox> {
    let mut raw_viewbox: Option<String> = None;

    for attr_res in e.attributes() {
        let Ok(attr) = attr_res else {
            continue;
        };
        if attr.key.as_ref() == "viewBox"
            && let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0)
        {
            raw_viewbox = Some(val.into_owned());
        }
    }

    let Some(raw) = raw_viewbox else {
        errors.push(ValidationError {
            code: "missing_viewbox".to_string(),
            message: "root <svg> element must specify a valid viewBox attribute".to_string(),
            element: Some("svg".to_string()),
        });
        return None;
    };

    match parse_viewbox(&raw) {
        Some(vb) => Some(vb),
        None => {
            errors.push(ValidationError {
                code: "invalid_viewbox".to_string(),
                message: format!(
                    "invalid viewBox '{raw}': expected 4 finite numbers with width > 0 and height > 0"
                ),
                element: Some("svg".to_string()),
            });
            None
        }
    }
}

fn parse_viewbox(raw: &str) -> Option<ViewBox> {
    let nums: Vec<f64> = raw
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .map(|s| s.parse::<f64>().ok())
        .collect::<Option<Vec<_>>>()?;

    if nums.len() != 4 || !nums.iter().all(|n| n.is_finite()) {
        return None;
    }

    let (min_x, min_y, width, height) = (nums[0], nums[1], nums[2], nums[3]);
    if width <= 0.0 || height <= 0.0 {
        return None;
    }

    Some(ViewBox {
        min_x,
        min_y,
        width,
        height,
    })
}

fn inspect_attributes(e: &BytesStart<'_>, element_name: &str, errors: &mut Vec<ValidationError>) {
    for attr_res in e.attributes() {
        let attr = match attr_res {
            Ok(a) => a,
            Err(err) => {
                errors.push(ValidationError {
                    code: "xml_attribute_error".to_string(),
                    message: format!("invalid attribute on <{element_name}>: {err}"),
                    element: Some(element_name.to_string()),
                });
                continue;
            }
        };

        let key = attr.key.as_ref();
        let lower_key = key.to_ascii_lowercase();

        if lower_key.starts_with("on") && lower_key.len() > 2 {
            errors.push(ValidationError {
                code: "disallowed_attribute".to_string(),
                message: format!("event handler attribute '{key}' is not allowed"),
                element: Some(element_name.to_string()),
            });
            continue;
        }

        if (lower_key == "href" || lower_key == "xlink:href")
            && let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0)
            && val.trim().to_ascii_lowercase().starts_with("javascript:")
        {
            errors.push(ValidationError {
                code: "disallowed_attribute".to_string(),
                message: format!("javascript: URI in '{key}' is not allowed"),
                element: Some(element_name.to_string()),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_mvp_svg() {
        let svg = r##"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <defs>
                <linearGradient id="bg" x1="0%" y1="0%" x2="100%" y2="0%">
                  <stop offset="0%" stop-color="#1E3A8A"/>
                  <stop offset="100%" stop-color="#2563EB"/>
                </linearGradient>
              </defs>
              <rect x="0" y="0" width="1280" height="720" fill="url(#bg)"/>
              <g>
                <circle cx="100" cy="100" r="40" fill="#FFFFFF"/>
                <text x="200" y="120" font-size="36" fill="#FFFFFF">
                  <tspan>Hello Slide</tspan>
                </text>
              </g>
            </svg>
        "##;

        let report = validate_svg(svg);
        assert!(report.valid, "unexpected errors: {:?}", report.errors);
        assert_eq!(report.status(), ValidationStatus::Valid);
        assert_eq!(
            report.view_box,
            Some(ViewBox {
                min_x: 0.0,
                min_y: 0.0,
                width: 1280.0,
                height: 720.0,
            })
        );
    }

    #[test]
    fn rejects_disallowed_elements_fail_closed() {
        let svg = r#"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <foreignObject x="0" y="0" width="100" height="100"/>
              <script>alert(1)</script>
              <filter id="f1"><feGaussianBlur stdDeviation="5"/></filter>
            </svg>
        "#;

        let report = validate_svg(svg);
        assert!(!report.valid);
        assert_eq!(report.status(), ValidationStatus::Invalid);

        let rejected: Vec<&str> = report
            .errors
            .iter()
            .filter(|e| e.code == "disallowed_element")
            .filter_map(|e| e.element.as_deref())
            .collect();
        assert_eq!(
            rejected,
            vec!["foreignObject", "script", "filter", "feGaussianBlur"]
        );
    }

    #[test]
    fn rejects_missing_or_invalid_viewbox() {
        let missing =
            r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>"#;
        let report = validate_svg(missing);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.code == "missing_viewbox"));

        let invalid = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 0 720"><rect width="10" height="10"/></svg>"#;
        let report = validate_svg(invalid);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.code == "invalid_viewbox"));
    }

    #[test]
    fn rejects_non_svg_root_and_event_attributes() {
        let non_svg = r#"<html><body>nope</body></html>"#;
        let report = validate_svg(non_svg);
        assert!(!report.valid);
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.code == "invalid_root_element")
        );

        let with_event = r#"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <a href="javascript:alert(1)">
                <rect width="100" height="100" onclick="alert(1)"/>
              </a>
            </svg>
        "#;
        let report = validate_svg(with_event);
        assert!(!report.valid);
        assert_eq!(
            report
                .errors
                .iter()
                .filter(|e| e.code == "disallowed_attribute")
                .count(),
            2
        );
    }

    #[test]
    fn rejects_malformed_xml() {
        let broken = r#"<svg viewBox="0 0 1280 720"><rect></svg>"#;
        let report = validate_svg(broken);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.code == "xml_parse_error"));
    }

    #[test]
    fn rejects_unsupported_clip_path_fail_closed() {
        let svg = r#"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <defs><clipPath id="c"><rect width="100" height="100"/></clipPath></defs>
              <rect width="100" height="100"/>
            </svg>
        "#;
        let report = validate_svg(svg);
        assert!(!report.valid);
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.code == "disallowed_element" && e.element.as_deref() == Some("clipPath"))
        );
    }

    #[test]
    fn reports_non_blocking_quality_warnings() {
        let svg = r##"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <rect x="0" y="0" width="1280" height="720" fill="#111111"/>
              <rect x="1200" y="20" width="200" height="100" fill="#333333"/>
              <text x="80" y="100" font-size="9" fill="#222222">Tiny low contrast</text>
              <text x="80" y="200" font-size="24" fill="#FFFFFF">Overlap A</text>
              <text x="90" y="204" font-size="24" fill="#FFFFFF">Overlap B</text>
            </svg>
        "##;
        let report = validate_svg(svg);
        assert!(report.valid, "warnings must not fail validation");
        let codes: Vec<&str> = report.warnings.iter().map(|w| w.code.as_str()).collect();
        assert!(codes.contains(&"canvas_overflow"));
        assert!(codes.contains(&"small_font_size"));
        assert!(codes.contains(&"low_contrast"));
        assert!(codes.contains(&"text_overlap"));
    }
}
