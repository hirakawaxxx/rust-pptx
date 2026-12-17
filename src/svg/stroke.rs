//! Line-end markers, dash patterns and miter limits shared by the validator and the DrawingML
//! converter, so a marker the validator accepts is exactly one the converter can map natively.

use std::collections::HashMap;

use roxmltree::Node;
use svgtypes::{PathParser, PathSegment, PointsParser};

/// DrawingML `ST_LineEndType` values an SVG `<marker>` can map to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEndKind {
    Triangle,
    Stealth,
    Arrow,
    Diamond,
    Oval,
}

impl LineEndKind {
    pub fn as_ooxml(self) -> &'static str {
        match self {
            Self::Triangle => "triangle",
            Self::Stealth => "stealth",
            Self::Arrow => "arrow",
            Self::Diamond => "diamond",
            Self::Oval => "oval",
        }
    }
}

/// A classified `<marker>` ready to become `<a:headEnd>` / `<a:tailEnd>`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineEnd {
    pub kind: LineEndKind,
    /// `markerHeight` (across the line), in user units or stroke widths per `user_space`.
    pub width: f64,
    /// `markerWidth` (along the line).
    pub length: f64,
    pub user_space: bool,
}

impl LineEnd {
    /// `(w, len)` DrawingML size buckets for a line of `stroke_width` user units.
    pub fn size_buckets(&self, stroke_width: f64) -> (&'static str, &'static str) {
        let unit = if self.user_space && stroke_width > 0.0 {
            1.0 / stroke_width
        } else {
            1.0
        };
        (bucket(self.width * unit), bucket(self.length * unit))
    }
}

fn bucket(ratio: f64) -> &'static str {
    if ratio <= 2.0 {
        "sm"
    } else if ratio >= 3.5 {
        "lg"
    } else {
        "med"
    }
}

/// Elements that may carry `marker-start` / `marker-end`.
pub const MARKER_TARGETS: &[&str] = &["line", "path", "polyline"];

/// Resolves `url(#id)` to `id`; `None` for anything else (quoted, external, `none`).
pub fn local_url_id(raw: &str) -> Option<&str> {
    let inner = raw.trim().strip_prefix("url(#")?.strip_suffix(')')?;
    (!inner.is_empty() && !inner.contains(['\'', '"', ' ', ')', '#'])).then_some(inner)
}

/// The single visual child of a marker (ignoring `title` / `desc`).
fn marker_shape<'a, 'i>(marker: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
    let mut visual = marker
        .children()
        .filter(|n| n.is_element() && !matches!(n.tag_name().name(), "title" | "desc"));
    let first = visual.next()?;
    visual.next().is_none().then_some(first)
}

fn cross(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)
}

fn segments_cross(a0: (f64, f64), a1: (f64, f64), b0: (f64, f64), b1: (f64, f64)) -> bool {
    cross(a0, a1, b0) * cross(a0, a1, b1) < 0.0 && cross(b0, b1, a0) * cross(b0, b1, a1) < 0.0
}

fn quad_kind(p: &[(f64, f64)]) -> Option<LineEndKind> {
    if p.len() != 4
        || segments_cross(p[0], p[1], p[2], p[3])
        || segments_cross(p[1], p[2], p[3], p[0])
    {
        return None;
    }
    let turns: Vec<f64> = (0..4)
        .map(|i| cross(p[i], p[(i + 1) % 4], p[(i + 2) % 4]))
        .collect();
    if turns.iter().any(|t| t.abs() <= 1e-12) {
        return None;
    }
    let all_same = turns.iter().all(|t| *t > 0.0) || turns.iter().all(|t| *t < 0.0);
    Some(if all_same {
        LineEndKind::Diamond
    } else {
        LineEndKind::Stealth
    })
}

/// Vertices of an `M`/`L`-only marker path and whether it ends with `Z`.
fn path_points(d: &str) -> Option<(Vec<(f64, f64)>, bool)> {
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut closed = false;
    for (i, seg) in PathParser::from(d).enumerate() {
        if closed {
            return None;
        }
        let (abs, x, y) = match seg.ok()? {
            PathSegment::MoveTo { abs, x, y } if i == 0 => (abs, x, y),
            PathSegment::LineTo { abs, x, y } if i > 0 => (abs, x, y),
            PathSegment::ClosePath { .. } if i > 0 => {
                closed = true;
                continue;
            }
            _ => return None,
        };
        let (x, y) = match (abs, pts.last()) {
            (false, Some(&(px, py))) => (px + x, py + y),
            _ => (x, y),
        };
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        pts.push((x, y));
    }
    Some((pts, closed))
}

fn shape_points(shape: Node<'_, '_>) -> Option<Vec<(f64, f64)>> {
    match shape.tag_name().name() {
        "path" => path_points(shape.attribute("d")?).map(|(p, _)| p),
        "polygon" => Some(PointsParser::from(shape.attribute("points")?).collect()),
        _ => None,
    }
}

/// Classifies one marker's single child into a DrawingML line end.
pub fn classify_marker_shape(marker: Node<'_, '_>) -> Option<LineEndKind> {
    let shape = marker_shape(marker)?;
    match shape.tag_name().name() {
        "circle" | "ellipse" => Some(LineEndKind::Oval),
        "path" => {
            let (pts, closed) = path_points(shape.attribute("d")?)?;
            match pts.len() {
                3 if cross(pts[0], pts[1], pts[2]).abs() > 1e-12 => Some(if closed {
                    LineEndKind::Triangle
                } else {
                    LineEndKind::Arrow
                }),
                4 if closed => quad_kind(&pts),
                _ => None,
            }
        }
        "polygon" => {
            let pts: Vec<(f64, f64)> = PointsParser::from(shape.attribute("points")?).collect();
            match pts.len() {
                3 if cross(pts[0], pts[1], pts[2]).abs() > 1e-12 => Some(LineEndKind::Triangle),
                4 => quad_kind(&pts),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether a directional tip points along +x (`forward`) or -x, in the marker's local frame.
fn points_outward(shape: Node<'_, '_>, kind: LineEndKind, forward: bool) -> bool {
    let Some(pts) = shape_points(shape) else {
        return false;
    };
    let n = pts.len();
    for (i, &(x, y)) in pts.iter().enumerate() {
        if kind == LineEndKind::Arrow && i != 1 {
            continue;
        }
        let left = pts[(i + n - 1) % n];
        let right = pts[(i + 1) % n];
        if (left.0 - right.0).abs() > 1e-9 || !(left.1.min(right.1) < y && y < left.1.max(right.1))
        {
            continue;
        }
        if kind == LineEndKind::Stealth {
            let notch_x = pts[(i + 2) % 4].0;
            if !(x.min(left.0) < notch_x && notch_x < x.max(left.0)) {
                continue;
            }
        }
        return (x > left.0) == forward;
    }
    false
}

fn positive_attr(node: Node<'_, '_>, name: &str) -> Result<Option<f64>, String> {
    match node.attribute(name) {
        None => Ok(None),
        Some(raw) => match raw.trim().parse::<f64>() {
            Ok(v) if v.is_finite() && v > 0.0 => Ok(Some(v)),
            _ => Err(format!(
                "{name} must be a positive finite number; got {raw:?}"
            )),
        },
    }
}

/// Validates one `<marker>` and returns its native line end. `attribute` is `marker-start`
/// or `marker-end`, used for the outward-orientation check.
pub fn resolve_line_end(marker: Node<'_, '_>, attribute: &str) -> Result<LineEnd, String> {
    let id = marker.attribute("id").unwrap_or("");
    let label = format!("<marker id=\"{id}\">");
    let orient = marker.attribute("orient").unwrap_or("");
    if !matches!(orient, "auto" | "auto-start-reverse") {
        return Err(format!(
            "{label} requires orient=\"auto\" or orient=\"auto-start-reverse\""
        ));
    }
    let user_space = match marker.attribute("markerUnits").unwrap_or("strokeWidth") {
        "strokeWidth" => false,
        "userSpaceOnUse" => true,
        other => return Err(format!("{label} has unsupported markerUnits={other:?}")),
    };
    let length = positive_attr(marker, "markerWidth")
        .map_err(|e| format!("{label} {e}"))?
        .unwrap_or(3.0);
    let width = positive_attr(marker, "markerHeight")
        .map_err(|e| format!("{label} {e}"))?
        .unwrap_or(3.0);
    let Some(shape) = marker_shape(marker) else {
        return Err(format!(
            "{label} must contain exactly one triangle, stealth, arrow, diamond, or oval shape"
        ));
    };
    if shape.attribute("transform").is_some() {
        return Err(format!("{label} child cannot use transform"));
    }
    let Some(kind) = classify_marker_shape(marker) else {
        return Err(format!(
            "{label} has no native line-end mapping: use a 3-vertex <polygon>/closed path \
             (triangle), an open 3-vertex path (arrow), a 4-vertex polygon (diamond/stealth), \
             or one <circle>/<ellipse> (oval), with M/L commands only"
        ));
    };
    if matches!(
        kind,
        LineEndKind::Triangle | LineEndKind::Arrow | LineEndKind::Stealth
    ) {
        let forward = attribute == "marker-end" || orient == "auto-start-reverse";
        if !points_outward(shape, kind, forward) {
            return Err(format!(
                "{attribute}=url(#{id}) must point outward along the line: draw a right-facing \
                 tip and use orient=\"auto-start-reverse\""
            ));
        }
    }
    if kind == LineEndKind::Arrow && shape.attribute("fill").map(str::trim) != Some("none") {
        return Err(format!("{label} open arrow marker requires fill=\"none\""));
    }
    Ok(LineEnd {
        kind,
        width,
        length,
        user_space,
    })
}

/// The marker paint that should match the parent stroke (fill, or stroke for open arrows).
pub fn marker_paint<'a>(marker: Node<'a, '_>, kind: LineEndKind) -> Option<&'a str> {
    let shape = marker_shape(marker)?;
    if kind == LineEndKind::Arrow {
        shape.attribute("stroke")
    } else {
        shape.attribute("fill")
    }
}

/// Maps each `<marker id>` in the document to its validated line end (invalid ones are skipped).
pub fn collect_line_ends(root: Node<'_, '_>) -> HashMap<String, (LineEnd, LineEnd)> {
    root.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "marker")
        .filter_map(|m| {
            let id = m.attribute("id")?.to_string();
            // Orientation differs between start and end, so resolve both.
            let start = resolve_line_end(m, "marker-start");
            let end = resolve_line_end(m, "marker-end");
            let any = start.clone().or(end.clone()).ok()?;
            Some((id, (start.unwrap_or(any), end.unwrap_or(any))))
        })
        .collect()
}

/// DrawingML dash for an SVG `stroke-dasharray`.
#[derive(Debug, Clone, PartialEq)]
pub enum Dash {
    Preset(&'static str),
    /// `(dash, space)` pairs in 1/1000 % of the line width.
    Custom(Vec<(i64, i64)>),
}

/// DrawingML preset dashes as multiples of the line width (ECMA-376 `ST_PresetLineDashVal`).
const PRESET_DASHES: &[(&str, &[f64])] = &[
    ("sysDot", &[1.0, 1.0]),
    ("sysDash", &[3.0, 1.0]),
    ("sysDashDot", &[3.0, 1.0, 1.0, 1.0]),
    ("sysDashDotDot", &[3.0, 1.0, 1.0, 1.0, 1.0, 1.0]),
    ("dot", &[1.0, 3.0]),
    ("dash", &[4.0, 3.0]),
    ("lgDash", &[8.0, 3.0]),
    ("dashDot", &[4.0, 3.0, 1.0, 3.0]),
    ("lgDashDot", &[8.0, 3.0, 1.0, 3.0]),
    ("lgDashDotDot", &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0]),
];

/// Parses `stroke-dasharray`; `Ok(None)` for `none`. SVG dashes are absolute lengths while
/// DrawingML dashes scale with the line, so the array is divided by `stroke_width`: an exact
/// preset ratio becomes `a:prstDash`, anything else `a:custDash` with every dash/gap pair.
pub fn parse_dasharray(raw: &str, stroke_width: f64) -> Result<Option<Dash>, String> {
    let raw = raw.trim();
    if raw.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let mut values: Vec<f64> = raw
        .split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .map(|s| s.strip_suffix("px").unwrap_or(s).parse::<f64>())
        .collect::<Result<_, _>>()
        .map_err(|_| format!("invalid stroke-dasharray {raw:?}"))?;
    if values.is_empty()
        || values.iter().any(|v| !v.is_finite() || *v < 0.0)
        || values.iter().all(|v| *v == 0.0)
    {
        return Err(format!(
            "stroke-dasharray {raw:?} needs non-negative numbers with at least one above zero"
        ));
    }
    if values.len() % 2 == 1 {
        // SVG repeats an odd-length list to make it even.
        values.extend(values.clone());
    }
    let sw = stroke_width.max(0.001);
    let ratios: Vec<f64> = values.iter().map(|v| v / sw).collect();
    if let Some((name, _)) = PRESET_DASHES.iter().find(|(_, pattern)| {
        pattern.len() == ratios.len()
            && pattern
                .iter()
                .zip(&ratios)
                .all(|(p, r)| (p - r).abs() <= 0.02 * p.max(1.0))
    }) {
        return Ok(Some(Dash::Preset(name)));
    }
    let pct = |r: f64| (r * 100_000.0).round().max(0.0) as i64;
    Ok(Some(Dash::Custom(
        ratios.chunks(2).map(|c| (pct(c[0]), pct(c[1]))).collect(),
    )))
}

/// `stroke-miterlimit` as DrawingML `a:miter@lim` (100000 per unit).
pub fn parse_miterlimit(raw: &str) -> Result<i64, String> {
    match raw.trim().parse::<f64>() {
        Ok(v) if v.is_finite() && (1.0..=21_474.836_47).contains(&v) => {
            Ok((v * 100_000.0 + 0.5).floor() as i64)
        }
        _ => Err(format!(
            "stroke-miterlimit must be a number in [1, 21474.83647]; got {raw:?}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(body: &str, orient: &str) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><marker id="m" orient="{orient}" markerWidth="4" markerHeight="4">{body}</marker></svg>"#
        )
    }

    fn classify(body: &str) -> Option<LineEndKind> {
        let svg = marker(body, "auto");
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let m = doc
            .descendants()
            .find(|n| n.has_tag_name("marker"))
            .unwrap();
        classify_marker_shape(m)
    }

    #[test]
    fn classifies_the_five_native_line_ends() {
        assert_eq!(
            classify(r#"<polygon points="0,0 10,5 0,10"/>"#),
            Some(LineEndKind::Triangle)
        );
        assert_eq!(
            classify(r#"<path d="M0 0 L10 5 L0 10 Z"/>"#),
            Some(LineEndKind::Triangle)
        );
        assert_eq!(
            classify(r#"<path d="M0 0 L10 5 L0 10" fill="none"/>"#),
            Some(LineEndKind::Arrow)
        );
        assert_eq!(
            classify(r#"<polygon points="0,5 5,0 10,5 5,10"/>"#),
            Some(LineEndKind::Diamond)
        );
        assert_eq!(
            classify(r#"<polygon points="0,0 10,5 0,10 3,5"/>"#),
            Some(LineEndKind::Stealth)
        );
        assert_eq!(
            classify(r#"<circle cx="5" cy="5" r="5"/>"#),
            Some(LineEndKind::Oval)
        );
        assert_eq!(classify(r#"<rect width="5" height="5"/>"#), None);
        assert_eq!(classify(r#"<path d="M0 0 C 1 1 2 2 3 3"/>"#), None);
        assert_eq!(classify(r#"<polygon points="0,0 5,5 10,10"/>"#), None);
    }

    #[test]
    fn rejects_inward_start_marker_without_auto_start_reverse() {
        let svg = marker(r#"<polygon points="0,0 10,5 0,10"/>"#, "auto");
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let m = doc
            .descendants()
            .find(|n| n.has_tag_name("marker"))
            .unwrap();
        assert!(resolve_line_end(m, "marker-end").is_ok());
        assert!(resolve_line_end(m, "marker-start").is_err());

        let svg = marker(r#"<polygon points="0,0 10,5 0,10"/>"#, "auto-start-reverse");
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let m = doc
            .descendants()
            .find(|n| n.has_tag_name("marker"))
            .unwrap();
        let end = resolve_line_end(m, "marker-start").expect("outward start");
        assert_eq!(end.kind, LineEndKind::Triangle);
        assert_eq!(end.size_buckets(1.0), ("lg", "lg"));
    }

    #[test]
    fn maps_dash_presets_and_custom_pairs() {
        assert_eq!(
            parse_dasharray("8,6", 2.0).unwrap(),
            Some(Dash::Preset("dash"))
        );
        assert_eq!(
            parse_dasharray("16 6 2 6", 2.0).unwrap(),
            Some(Dash::Preset("lgDashDot"))
        );
        assert_eq!(
            parse_dasharray("2", 2.0).unwrap(),
            Some(Dash::Preset("sysDot"))
        );
        assert_eq!(
            parse_dasharray("6,4", 2.0).unwrap(),
            Some(Dash::Custom(vec![(300_000, 200_000)]))
        );
        assert_eq!(
            parse_dasharray("4 2 1 2", 1.0).unwrap(),
            Some(Dash::Custom(vec![(400_000, 200_000), (100_000, 200_000)]))
        );
        assert_eq!(parse_dasharray("none", 2.0).unwrap(), None);
        assert!(parse_dasharray("0 0", 2.0).is_err());
        assert!(parse_dasharray("4,-1", 2.0).is_err());
        assert_eq!(parse_miterlimit("4").unwrap(), 400_000);
        assert!(parse_miterlimit("0.5").is_err());
    }
}
