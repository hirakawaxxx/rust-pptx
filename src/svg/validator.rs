use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use roxmltree::Document;
use serde::{Deserialize, Serialize};

use super::{attr_num, parse_rgb};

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
    "marker",
    "clipPath",
    "pattern",
    "filter",
    "feDropShadow",
    "feGaussianBlur",
    "feOffset",
    "feFlood",
    "feComposite",
    "feMerge",
    "feMergeNode",
    "feComponentTransfer",
    "feFuncA",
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

impl ValidationError {
    pub fn new(code: &str, message: impl Into<String>, element: Option<&str>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            element: element.map(str::to_string),
        }
    }
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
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

    /// The errors as the JSON stored with a slide revision; `None` when there are none.
    pub fn errors_json(&self) -> serde_json::Result<Option<String>> {
        if self.errors.is_empty() {
            return Ok(None);
        }
        serde_json::to_string(&self.errors).map(Some)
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
                        errors.push(ValidationError::new(
                            "invalid_root_element",
                            format!("root element must be <svg>, found <{raw_name}>"),
                            Some(&raw_name),
                        ));
                    } else {
                        view_box = inspect_root_viewbox(e, &mut errors);
                    }
                } else if !ALLOWED_ELEMENTS.contains(&local_name) {
                    errors.push(ValidationError::new(
                        "disallowed_element",
                        format!(
                            "element <{raw_name}> is not allowed by the MVP ppt-master SVG contract"
                        ),
                        Some(&raw_name),
                    ));
                }

                inspect_attributes(e, &raw_name, &mut errors);
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(err) => {
                errors.push(ValidationError::new(
                    "xml_parse_error",
                    format!("malformed XML: {err}"),
                    None,
                ));
                break;
            }
        }
        buf.clear();
    }

    if !saw_root && errors.is_empty() {
        errors.push(ValidationError::new(
            "empty_document",
            "SVG document has no root element",
            None,
        ));
    }

    if errors.is_empty() {
        validate_chart_markers(svg, &mut errors);
        validate_strokes(svg, &mut errors);
        validate_clip_paths(svg, &mut errors);
        validate_filters(svg, &mut errors);
        validate_patterns(svg, &mut errors);
    }

    if errors.is_empty()
        && let Err(err) = super::parse_svg(svg)
    {
        errors.push(ValidationError::new(
            "usvg_parse_error",
            format!("failed to parse SVG with usvg: {err}"),
            None,
        ));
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
                super::chart::is_chart_marker_group(p)
                    || super::table::is_table_marker_group(p)
                    || super::math::is_formula_marker_group(p)
            });
            if !in_allowed_group {
                errors.push(ValidationError::new("disallowed_metadata_location", "<metadata> is only allowed directly inside <g data-pptx-replace-with=\"chart|table|formula\">", Some("metadata")));
            }
        } else if super::chart::is_chart_marker_group(node)
            && let Err(msg) = super::chart::parse_and_validate_chart_group(node)
        {
            errors.push(ValidationError::new(
                "invalid_chart_metadata",
                msg,
                Some("g"),
            ));
        } else if super::table::is_table_marker_group(node)
            && let Err(msg) = super::table::parse_and_validate_table_group(node)
        {
            errors.push(ValidationError::new(
                "invalid_table_metadata",
                msg,
                Some("g"),
            ));
        } else if super::math::is_formula_marker_group(node)
            && let Err(msg) = super::math::parse_formula_group(node)
        {
            errors.push(ValidationError::new("invalid_formula", msg, Some("g")));
        } else if let Some(latex) = node.attribute("data-pptx-inline-formula") {
            let leaf = node.tag_name().name() == "tspan"
                && !node.children().any(|c| c.is_element())
                && ["x", "y", "dx", "dy"]
                    .iter()
                    .all(|a| node.attribute(*a).is_none());
            let msg = if leaf {
                super::math::latex_to_omml(latex, "").err()
            } else {
                Some("data-pptx-inline-formula belongs on a leaf <tspan> without x/y/dx/dy".into())
            };
            if let Some(msg) = msg {
                errors.push(ValidationError::new("invalid_formula", msg, Some("tspan")));
            }
        } else if node.tag_name().name() == "a"
            && let Some(target) = node
                .attribute("href")
                .or_else(|| node.attribute(("http://www.w3.org/1999/xlink", "href")))
                .and_then(|h| h.trim().strip_prefix('#'))
            && slide_jump(target).is_none()
        {
            errors.push(ValidationError::new(
                "invalid_hyperlink",
                format!("in-deck links must be #slide-N (1-based), got #{target}"),
                Some("a"),
            ));
        }
    }
}

/// `slide-N` (1-based) → `N`.
pub fn slide_jump(fragment: &str) -> Option<usize> {
    fragment
        .strip_prefix("slide-")?
        .parse()
        .ok()
        .filter(|&n| n > 0)
}

/// Checks `data-pptx-preset` shapes, `marker-start` / `marker-end` against the native line-end
/// contract, and validates
/// `stroke-dasharray` / `stroke-miterlimit` values (svg-contract.md §5.1).
fn validate_strokes(svg: &str, errors: &mut Vec<ValidationError>) {
    use super::stroke::{local_url_id, parse_dasharray, parse_miterlimit, resolve_line_end};
    let Ok(doc) = Document::parse(svg) else {
        return;
    };
    for node in doc.descendants().filter(|n| n.is_element()) {
        let tag = node.tag_name().name();
        if super::preset::preset_name(node).is_some()
            && let Err(msg) = super::preset::validate_preset_element(node)
        {
            errors.push(ValidationError::new("invalid_preset", msg, Some(tag)));
        }
        let mut declared: Vec<(&str, String)> = node
            .attributes()
            .map(|a| (a.name(), a.value().to_string()))
            .collect();
        if let Some(style) = node.attribute("style") {
            for decl in style.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    let k = k.trim();
                    if matches!(k, "marker-start" | "marker-end" | "marker") {
                        errors.push(ValidationError::new(
                            "invalid_marker",
                            format!("<{tag}> {k} must be a direct attribute, not inline style"),
                            Some(tag),
                        ));
                    } else if matches!(k, "stroke-dasharray" | "stroke-miterlimit") {
                        declared.push((k, v.trim().to_string()));
                    }
                }
            }
        }
        for (name, value) in declared {
            let value = value.trim();
            match name {
                "marker" | "marker-mid" if !value.eq_ignore_ascii_case("none") => {
                    errors.push(ValidationError::new(
                        "invalid_marker",
                        format!("<{tag}> {name} has no DrawingML equivalent; use marker-start / marker-end"),
                        Some(tag),
                    ));
                }
                "marker-start" | "marker-end" if !value.eq_ignore_ascii_case("none") => {
                    if !matches!(tag, "line" | "path" | "polyline")
                        && super::preset::preset_name(node).is_none()
                    {
                        errors.push(ValidationError::new(
                            "invalid_marker",
                            format!("{name} is allowed only on <line>, <path> or <polyline>, not <{tag}>"),
                            Some(tag),
                        ));
                        continue;
                    }
                    let marker = local_url_id(value).and_then(|id| {
                        doc.descendants()
                            .find(|n| n.has_tag_name("marker") && n.attribute("id") == Some(id))
                    });
                    let Some(marker) = marker else {
                        errors.push(ValidationError::new(
                            "invalid_marker",
                            format!("<{tag}> {name}={value:?} must reference a local <marker> as url(#id)"),
                            Some(tag),
                        ));
                        continue;
                    };
                    if let Err(msg) = resolve_line_end(marker, name) {
                        errors.push(ValidationError::new("invalid_marker", msg, Some("marker")));
                    }
                }
                "stroke-dasharray" => {
                    if let Err(msg) = parse_dasharray(value, 1.0) {
                        errors.push(ValidationError::new("invalid_stroke", msg, Some(tag)));
                    }
                }
                "stroke-miterlimit" => {
                    if let Err(msg) = parse_miterlimit(value) {
                        errors.push(ValidationError::new("invalid_stroke", msg, Some(tag)));
                    }
                }
                _ => {}
            }
        }
    }
}

/// `clip-path` maps only onto picture geometry: one `<image>`, one simple clip shape
/// (svg-contract.md §5.3).
fn validate_clip_paths(svg: &str, errors: &mut Vec<ValidationError>) {
    let Ok(doc) = Document::parse(svg) else {
        return;
    };
    let mut err = |msg: String, tag: &str| {
        errors.push(ValidationError::new("invalid_clip_path", msg, Some(tag)));
    };
    for node in doc.descendants().filter(|n| n.is_element()) {
        let tag = node.tag_name().name();
        let in_style = node
            .attribute("style")
            .is_some_and(|s| s.contains("clip-path") || s.contains("clip-rule"));
        let Some(raw) = node.attribute("clip-path") else {
            if in_style {
                err(format!("<{tag}> clip-path must be a direct attribute"), tag);
            }
            continue;
        };
        if tag != "image" {
            err(
                format!("clip-path is only supported on <image>, not <{tag}>"),
                tag,
            );
            continue;
        }
        let clip = super::stroke::local_url_id(raw).and_then(|id| {
            doc.descendants()
                .find(|n| n.has_tag_name("clipPath") && n.attribute("id") == Some(id))
        });
        let Some(clip) = clip else {
            err(
                format!("clip-path={raw:?} must reference a local <clipPath> as url(#id)"),
                tag,
            );
            continue;
        };
        if !matches!(
            clip.attribute("clipPathUnits"),
            None | Some("userSpaceOnUse" | "objectBoundingBox")
        ) {
            err("unsupported clipPathUnits".into(), "clipPath");
        }
        if super::preset::preset_name(clip).is_some() {
            if let Err(msg) = super::preset::validate_preset_element(clip) {
                err(msg, "clipPath");
            }
            continue;
        }
        let shapes: Vec<_> = clip.children().filter(|n| n.is_element()).collect();
        let ok = matches!(shapes.as_slice(), [s] if matches!(
            s.tag_name().name(),
            "circle" | "ellipse" | "rect" | "path" | "polygon"
        ));
        if !ok {
            err(
                "<clipPath> must contain exactly one <circle>, <ellipse>, <rect>, <path> or <polygon>"
                    .into(),
                "clipPath",
            );
        }
        for n in std::iter::once(clip).chain(shapes) {
            if ["transform", "clip-rule", "fill-rule"]
                .iter()
                .any(|a| n.attribute(*a).is_some())
            {
                err(
                    "<clipPath> and its shape cannot use transform, clip-rule or fill-rule".into(),
                    "clipPath",
                );
            }
        }
    }
}

/// `filter` maps to one native shadow or glow on a shape, image, text or preset (§5.4).
fn validate_filters(svg: &str, errors: &mut Vec<ValidationError>) {
    let Ok(doc) = Document::parse(svg) else {
        return;
    };
    let mut err = |msg: String, tag: &str| {
        errors.push(ValidationError::new("invalid_filter", msg, Some(tag)));
    };
    for node in doc.descendants().filter(|n| n.is_element()) {
        let tag = node.tag_name().name();
        if node
            .attribute("style")
            .is_some_and(|s| s.contains("filter"))
        {
            err(format!("<{tag}> filter must be a direct attribute"), tag);
        }
        if tag == "filter" {
            if let Err(msg) = super::effect::parse_filter(node) {
                err(msg, tag);
            }
            continue;
        }
        let Some(raw) = node.attribute("filter").filter(|v| v.trim() != "none") else {
            continue;
        };
        if !super::effect::is_filter_target(node) {
            err(
                format!(
                    "filter is not supported on <{tag}>; put it on the shape, image or text itself"
                ),
                tag,
            );
        } else if node.attribute("clip-path").is_some() {
            err(
                "a clipped <image> takes its filter on a parent <g> holding only that image".into(),
                tag,
            );
        } else if !super::stroke::local_url_id(raw).is_some_and(|id| {
            doc.descendants()
                .any(|n| n.has_tag_name("filter") && n.attribute("id") == Some(id))
        }) {
            err(
                format!("filter={raw:?} must reference a local <filter> as url(#id)"),
                tag,
            );
        }
    }
}

/// DrawingML `ST_PresetPatternVal`; any other name makes PowerPoint repair the file.
const PATTERN_PRESETS: &[&str] = &[
    "pct5",
    "pct10",
    "pct20",
    "pct25",
    "pct30",
    "pct40",
    "pct50",
    "pct60",
    "pct70",
    "pct75",
    "pct80",
    "pct90",
    "horz",
    "vert",
    "ltHorz",
    "ltVert",
    "dkHorz",
    "dkVert",
    "narHorz",
    "narVert",
    "dashHorz",
    "dashVert",
    "cross",
    "dnDiag",
    "upDiag",
    "ltDnDiag",
    "ltUpDiag",
    "dkDnDiag",
    "dkUpDiag",
    "wdDnDiag",
    "wdUpDiag",
    "dashDnDiag",
    "dashUpDiag",
    "diagCross",
    "smCheck",
    "lgCheck",
    "smGrid",
    "lgGrid",
    "dotGrid",
    "smConfetti",
    "lgConfetti",
    "horzBrick",
    "diagBrick",
    "solidDmnd",
    "openDmnd",
    "dotDmnd",
    "plaid",
    "sphere",
    "weave",
    "divot",
    "shingle",
    "wave",
    "trellis",
    "zigZag",
];

/// `<pattern>` must name a DrawingML preset or be a text picture fill (§5.5).
fn validate_patterns(svg: &str, errors: &mut Vec<ValidationError>) {
    let Ok(doc) = Document::parse(svg) else {
        return;
    };
    for p in doc.descendants().filter(|n| n.has_tag_name("pattern")) {
        let msg = if p.attribute("patternTransform").is_some() {
            Some("patternTransform has no DrawingML equivalent".to_string())
        } else if let Some(mode) = p.attribute("data-pptx-text-image-fill") {
            let images = p.children().filter(|c| c.has_tag_name("image")).count();
            (!matches!(mode, "stretch" | "tile") || images != 1).then(|| {
                "a text picture fill needs data-pptx-text-image-fill=\"stretch|tile\" and exactly one <image>".to_string()
            })
        } else {
            match p.attribute("data-pptx-pattern") {
                Some(name) if PATTERN_PRESETS.contains(&name) => None,
                Some(name) => Some(format!("unknown data-pptx-pattern {name:?}")),
                None => Some(
                    "<pattern> needs data-pptx-pattern=\"<preset>\" (the tile is preview only)"
                        .to_string(),
                ),
            }
        };
        if let Some(msg) = msg {
            errors.push(ValidationError::new(
                "invalid_pattern",
                msg,
                Some("pattern"),
            ));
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
                    && let Some(fill) = node.attribute("fill").and_then(parse_rgb)
                {
                    bg_rgb = fill;
                    found_bg = true;
                }
                if w > 0.0
                    && h > 0.0
                    && !has_ancestor_transform(node)
                    && is_out_of_viewbox(x, y, x + w, y + h, vb)
                {
                    warnings.push(ValidationError::new(
                        "canvas_overflow",
                        format!(
                            "<rect> ({x:.0},{y:.0} {}x{}) extends outside viewBox",
                            w.round(),
                            h.round()
                        ),
                        Some("rect"),
                    ));
                }
            }
            "text" | "tspan" => {
                if let Some(fs) = attr_num(node, "font-size")
                    && fs < 12.0
                {
                    warnings.push(ValidationError::new(
                        "small_font_size",
                        format!("<{tag}> font-size {fs}px is below recommended minimum (12px)"),
                        Some(tag),
                    ));
                }
                if tag == "text" {
                    let fs = attr_num(node, "font-size").unwrap_or(16.0);
                    if let Some(fill) = node.attribute("fill").and_then(parse_rgb) {
                        let ratio = contrast_ratio(fill, bg_rgb);
                        if ratio < 3.0 {
                            warnings.push(ValidationError::new("low_contrast", format!(
                                    "<text> contrast ratio {ratio:.2}:1 against slide background is below 3.0:1"
                                ), Some("text")));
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
                            warnings.push(ValidationError::new(
                                "canvas_overflow",
                                format!(
                                    "<text> '{}' may extend outside viewBox",
                                    first_line.chars().take(24).collect::<String>()
                                ),
                                Some("text"),
                            ));
                        }

                        if let Some((bx, by, bw, bh)) = nearest_pptx_bounds(node) {
                            const PAD: f64 = 8.0;
                            if left < bx - PAD
                                || top < by - PAD
                                || right > bx + bw + PAD
                                || bottom > by + bh + PAD
                            {
                                warnings.push(ValidationError::new("bounds_overflow", format!(
                                        "<text> '{}' may overflow data-pptx-bounds ({bx} {by} {bw} {bh})",
                                        first_line.chars().take(24).collect::<String>()
                                    ), Some("text")));
                            }
                        }

                        for (ox1, oy1, ox2, oy2, other) in &text_boxes {
                            let iw = right.min(*ox2) - left.max(*ox1);
                            let ih = bottom.min(*oy2) - top.max(*oy1);
                            if iw > 4.0 && ih > 4.0 {
                                warnings.push(ValidationError::new(
                                    "text_overlap",
                                    format!(
                                        "<text> '{}' overlaps with '{}'",
                                        first_line.chars().take(16).collect::<String>(),
                                        other
                                    ),
                                    Some("text"),
                                ));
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

    collect_marker_color_warnings(&doc, &mut warnings);
    super::slop::collect_slop_warnings(&doc, vb, &mut warnings);
    warnings
}

/// DrawingML line ends take the line's color, so a marker painted differently will change color.
fn collect_marker_color_warnings(doc: &Document<'_>, warnings: &mut Vec<ValidationError>) {
    use super::stroke::{classify_marker_shape, local_url_id, marker_paint};
    for node in doc.descendants().filter(|n| n.is_element()) {
        let stroke = node
            .ancestors()
            .find_map(|a| a.attribute("stroke"))
            .and_then(parse_rgb);
        for name in ["marker-start", "marker-end"] {
            let Some(marker) = node.attribute(name).and_then(local_url_id).and_then(|id| {
                doc.descendants()
                    .find(|n| n.has_tag_name("marker") && n.attribute("id") == Some(id))
            }) else {
                continue;
            };
            let Some(kind) = classify_marker_shape(marker) else {
                continue;
            };
            let paint = marker_paint(marker, kind).and_then(parse_rgb);
            if paint.is_some() && paint != stroke {
                warnings.push(ValidationError::new(
                    "marker_color_mismatch",
                    format!(
                        "{name} marker color differs from the line stroke; PowerPoint draws line ends in the line color"
                    ),
                    Some(node.tag_name().name()),
                ));
            }
        }
    }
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

fn has_ancestor_transform(node: roxmltree::Node<'_, '_>) -> bool {
    node.ancestors().any(|a| a.attribute("transform").is_some())
}

fn nearest_pptx_bounds(node: roxmltree::Node<'_, '_>) -> Option<(f64, f64, f64, f64)> {
    node.ancestors().find_map(super::pptx_bounds)
}

fn is_out_of_viewbox(x1: f64, y1: f64, x2: f64, y2: f64, vb: ViewBox) -> bool {
    const EPS: f64 = 1.0;
    x1 < vb.min_x - EPS
        || y1 < vb.min_y - EPS
        || x2 > vb.min_x + vb.width + EPS
        || y2 > vb.min_y + vb.height + EPS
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
        errors.push(ValidationError::new(
            "missing_viewbox",
            "root <svg> element must specify a valid viewBox attribute",
            Some("svg"),
        ));
        return None;
    };

    match parse_viewbox(&raw) {
        Some(vb) => Some(vb),
        None => {
            errors.push(ValidationError::new("invalid_viewbox", format!(
                    "invalid viewBox '{raw}': expected 4 finite numbers with width > 0 and height > 0"
                ), Some("svg")));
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
                errors.push(ValidationError::new(
                    "xml_attribute_error",
                    format!("invalid attribute on <{element_name}>: {err}"),
                    Some(element_name),
                ));
                continue;
            }
        };

        let key = attr.key.as_ref();
        let lower_key = key.to_ascii_lowercase();

        if lower_key.starts_with("on") && lower_key.len() > 2 {
            errors.push(ValidationError::new(
                "disallowed_attribute",
                format!("event handler attribute '{key}' is not allowed"),
                Some(element_name),
            ));
            continue;
        }

        if (lower_key == "href" || lower_key == "xlink:href")
            && let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0)
            && val.trim().to_ascii_lowercase().starts_with("javascript:")
        {
            errors.push(ValidationError::new(
                "disallowed_attribute",
                format!("javascript: URI in '{key}' is not allowed"),
                Some(element_name),
            ));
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
              <filter id="f1"><feTurbulence baseFrequency="0.1"/></filter>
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
        assert_eq!(rejected, vec!["foreignObject", "script", "feTurbulence"]);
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
    fn validates_image_clip_paths() {
        let svg = |defs: &str, target: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><defs>{defs}</defs>{target}</svg>"#
            )
        };
        let img =
            r#"<image href="photo.png" x="0" y="0" width="100" height="100" clip-path="url(#c)"/>"#;
        let ok = [
            r#"<clipPath id="c"><circle cx="50" cy="50" r="50"/></clipPath>"#,
            r#"<clipPath id="c" clipPathUnits="objectBoundingBox"><rect width="1" height="1" rx="0.1"/></clipPath>"#,
            r#"<clipPath id="c" data-pptx-preset="hexagon" data-pptx-frame="0 0 100 100"/>"#,
        ];
        for defs in ok {
            let report = validate_svg(&svg(defs, img));
            assert!(report.valid, "{defs}: {:?}", report.errors);
        }
        let bad = [
            (
                r#"<clipPath id="c"><rect width="100" height="100"/></clipPath>"#,
                r#"<rect width="100" height="100" clip-path="url(#c)"/>"#,
            ),
            (
                r#"<clipPath id="c"><circle r="5"/><circle r="6"/></clipPath>"#,
                img,
            ),
            (r#"<clipPath id="c"><text>x</text></clipPath>"#, img),
            (
                r#"<clipPath id="c"><path d="M0 0 L9 9 Z" clip-rule="evenodd"/></clipPath>"#,
                img,
            ),
            ("", img),
        ];
        for (defs, target) in bad {
            assert!(
                error_codes(&svg(defs, target)).contains(&"invalid_clip_path".to_string()),
                "{defs} {target}"
            );
        }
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

    const ARROW_DEFS: &str = r##"<defs>
        <marker id="tri" orient="auto-start-reverse" markerWidth="4" markerHeight="4" refX="5" refY="5" viewBox="0 0 10 10"><polygon points="0,0 10,5 0,10" fill="#334155"/></marker>
        <marker id="open" orient="auto" markerWidth="3" markerHeight="3" viewBox="0 0 10 10"><path d="M0 0 L10 5 L0 10" fill="none" stroke="#334155"/></marker>
        <marker id="dot" orient="auto" markerWidth="2" markerHeight="2"><circle cx="5" cy="5" r="5" fill="#334155"/></marker>
        <marker id="back" orient="auto" markerWidth="4" markerHeight="4"><polygon points="0,0 10,5 0,10" fill="#334155"/></marker>
      </defs>"##;

    fn svg_with(body: &str) -> String {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">{ARROW_DEFS}{body}</svg>"##
        )
    }

    fn error_codes(svg: &str) -> Vec<String> {
        validate_svg(svg)
            .errors
            .into_iter()
            .map(|e| e.code)
            .collect()
    }

    #[test]
    fn accepts_native_line_end_markers_and_dash_presets() {
        let svg = svg_with(
            r##"<line x1="100" y1="100" x2="400" y2="100" stroke="#334155" stroke-width="2" marker-start="url(#tri)" marker-end="url(#open)"/>
               <path d="M100 200 L400 260" fill="none" stroke="#334155" stroke-width="2" marker-end="url(#dot)" stroke-dasharray="8,4,2,4" stroke-linejoin="miter" stroke-miterlimit="4"/>"##,
        );
        let report = validate_svg(&svg);
        assert!(report.valid, "{:?}", report.errors);
        assert!(
            report
                .warnings
                .iter()
                .all(|w| w.code != "marker_color_mismatch")
        );
    }

    #[test]
    fn rejects_markers_outside_the_native_contract() {
        // A left-facing tip at the start under orient="auto" points inward in PowerPoint.
        let inward = svg_with(
            r##"<line x1="100" y1="100" x2="400" y2="100" stroke="#334155" marker-start="url(#back)"/>"##,
        );
        assert!(error_codes(&inward).contains(&"invalid_marker".to_string()));

        let on_rect = svg_with(
            r##"<rect x="0" y="0" width="10" height="10" stroke="#334155" marker-end="url(#tri)"/>"##,
        );
        assert!(error_codes(&on_rect).contains(&"invalid_marker".to_string()));

        let missing = svg_with(
            r##"<line x1="0" y1="0" x2="10" y2="0" stroke="#334155" marker-end="url(#nope)"/>"##,
        );
        assert!(error_codes(&missing).contains(&"invalid_marker".to_string()));

        let unmappable = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <defs><marker id="sq" orient="auto"><rect width="10" height="10"/></marker></defs>
            <line x1="0" y1="0" x2="10" y2="0" stroke="#000000" marker-end="url(#sq)"/></svg>"##;
        assert!(error_codes(unmappable).contains(&"invalid_marker".to_string()));

        let bad_dash = svg_with(
            r##"<line x1="0" y1="0" x2="10" y2="0" stroke="#334155" stroke-dasharray="4 -1"/>"##,
        );
        assert!(error_codes(&bad_dash).contains(&"invalid_stroke".to_string()));
    }

    #[test]
    fn warns_when_marker_color_differs_from_line() {
        let svg = svg_with(
            r##"<line x1="100" y1="100" x2="400" y2="100" stroke="#DC2626" marker-end="url(#tri)"/>"##,
        );
        let report = validate_svg(&svg);
        assert!(report.valid);
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.code == "marker_color_mismatch")
        );
    }

    #[test]
    fn validates_preset_shapes() {
        let ok = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><rect data-pptx-preset="chevron" x="0" y="0" width="100" height="50" fill="#2563EB" data-pptx-adj="adj=30%"/></svg>"##;
        assert!(validate_svg(ok).valid);
        for bad in [
            r#"data-pptx-preset="blob" x="0" y="0" width="10" height="10""#,
            r#"data-pptx-preset="chevron" x="0" y="0" width="10" height="10" data-pptx-adj="adj7=1""#,
            r##"data-pptx-preset="bentConnector3" x="0" y="0" width="10" height="10" fill="#000000""##,
        ] {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><rect {bad}/></svg>"##
            );
            assert!(
                error_codes(&svg).contains(&"invalid_preset".to_string()),
                "{bad}"
            );
        }
    }

    #[test]
    fn validates_native_filters() {
        let defs = r##"<defs>
            <filter id="sh"><feDropShadow dx="0" dy="4" stdDeviation="6" flood-color="#0F172A" flood-opacity="0.3"/></filter>
          </defs>"##;
        let svg = |body: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">{defs}{body}</svg>"#
            )
        };
        let ok = validate_svg(&svg(
            r##"<rect width="10" height="10" filter="url(#sh)"/><text x="0" y="20" filter="url(#sh)">A</text>"##,
        ));
        assert!(ok.valid, "{:?}", ok.errors);
        for body in [
            r#"<filter id="bad"><feOffset dx="2"/></filter>"#,
            r#"<g filter="url(#sh)"><rect width="1" height="1"/><rect width="1" height="1"/></g>"#,
            r#"<rect width="10" height="10" style="filter:url(#sh)"/>"#,
            r#"<rect width="10" height="10" filter="url(#nope)"/>"#,
        ] {
            assert!(
                error_codes(&svg(body)).contains(&"invalid_filter".to_string()),
                "{body}"
            );
        }
    }
}
