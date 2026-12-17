use std::str::FromStr;

use roxmltree::Node;
use serde::{Deserialize, Serialize};
use svgtypes::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartType {
    Column,
    Bar,
    Line,
    Pie,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChartBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartSeries {
    pub name: String,
    pub values: Vec<f64>,
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartSpec {
    #[serde(rename = "type")]
    pub chart_type: ChartType,
    #[serde(default)]
    pub title: Option<String>,
    pub categories: Vec<String>,
    pub series: Vec<ChartSeries>,
    #[serde(default)]
    pub bounds: Option<ChartBounds>,
}

/// Returns true when the node is `<g data-pptx-replace-with="chart">`.
pub fn is_chart_marker_group(node: Node<'_, '_>) -> bool {
    node.is_element()
        && node.tag_name().name() == "g"
        && node.attribute("data-pptx-replace-with") == Some("chart")
}

/// Normalizes a CSS / `#RRGGBB` / `RRGGBB` color into uppercase 6-char `RRGGBB`.
pub fn normalize_hex_color(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() == 6 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(trimmed.to_ascii_uppercase());
    }
    let parsed = Color::from_str(trimmed).ok()?;
    Some(format!(
        "{:02X}{:02X}{:02X}",
        parsed.red, parsed.green, parsed.blue
    ))
}

/// Parses and validates a `<g data-pptx-replace-with="chart">` group, returning
/// the validated `ChartSpec` and resolved slide-pixel `ChartBounds`.
pub fn parse_and_validate_chart_group(
    node: Node<'_, '_>,
) -> Result<(ChartSpec, ChartBounds), String> {
    let meta_node = node
        .children()
        .find(|c| {
            c.is_element()
                && c.tag_name().name() == "metadata"
                && c.attribute("type") == Some("application/json")
        })
        .ok_or_else(|| {
            "chart group must contain a direct <metadata type=\"application/json\"> child"
                .to_string()
        })?;

    let raw_json: String = meta_node
        .children()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect::<Vec<_>>()
        .join("");

    let mut spec: ChartSpec = serde_json::from_str(raw_json.trim())
        .map_err(|err| format!("invalid chart JSON metadata: {err}"))?;

    if spec.categories.is_empty() {
        return Err("chart categories must not be empty".to_string());
    }
    if spec.series.is_empty() {
        return Err("chart series must not be empty".to_string());
    }
    if spec.chart_type == ChartType::Pie && spec.series.len() != 1 {
        return Err("pie chart requires exactly 1 series".to_string());
    }

    for (idx, series) in spec.series.iter_mut().enumerate() {
        if series.values.len() != spec.categories.len() {
            return Err(format!(
                "series[{idx}] ({:?}) has {} values but {} categories",
                series.name,
                series.values.len(),
                spec.categories.len()
            ));
        }
        if series.values.iter().any(|v| !v.is_finite()) {
            return Err(format!(
                "series[{idx}] ({:?}) contains non-finite value",
                series.name
            ));
        }
        if let Some(color) = series.color.as_deref() {
            let hex = normalize_hex_color(color).ok_or_else(|| {
                format!(
                    "series[{idx}] ({:?}) has invalid color {color:?}",
                    series.name
                )
            })?;
            series.color = Some(hex);
        }
    }

    let bounds = resolve_chart_bounds(node, spec.bounds)?;
    spec.bounds = Some(bounds);
    Ok((spec, bounds))
}

fn resolve_chart_bounds(
    node: Node<'_, '_>,
    json_bounds: Option<ChartBounds>,
) -> Result<ChartBounds, String> {
    let attr_f64 = |name: &str| {
        node.attribute(name)
            .and_then(|v| v.trim().parse::<f64>().ok())
    };

    let candidate = if let (Some(x), Some(y), Some(width), Some(height)) = (
        attr_f64("data-x"),
        attr_f64("data-y"),
        attr_f64("data-width"),
        attr_f64("data-height"),
    ) {
        Some(ChartBounds {
            x,
            y,
            width,
            height,
        })
    } else if let Some(b) = json_bounds {
        Some(b)
    } else {
        fallback_rect_bounds(node)
    };

    let bounds = candidate.ok_or_else(|| {
        "chart group must specify data-x/data-y/data-width/data-height, JSON bounds, or a fallback <rect>"
            .to_string()
    })?;

    if !bounds.x.is_finite()
        || !bounds.y.is_finite()
        || !bounds.width.is_finite()
        || !bounds.height.is_finite()
        || bounds.width <= 0.0
        || bounds.height <= 0.0
    {
        return Err("chart bounds must have finite coordinates and positive width/height".into());
    }

    Ok(bounds)
}

fn fallback_rect_bounds(node: Node<'_, '_>) -> Option<ChartBounds> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for child in node
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "rect")
    {
        let x = child
            .attribute("x")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        let y = child
            .attribute("y")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        let w = child
            .attribute("width")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        let h = child
            .attribute("height")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        if w > 0.0 && h > 0.0 {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x + w);
            max_y = max_y.max(y + h);
        }
    }

    if min_x.is_finite() && max_x > min_x && max_y > min_y {
        Some(ChartBounds {
            x: min_x,
            y: min_y,
            width: max_x - min_x,
            height: max_y - min_y,
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::{load_system_fontdb, render_svg_to_png, validate_svg};

    #[test]
    fn validates_chart_marker_svg_and_renders_fallback_png() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <rect width="1280" height="720" fill="#FFFFFF"/>
            <g data-pptx-replace-with="chart" data-x="80" data-y="160" data-width="520" data-height="360">
                <metadata type="application/json">
                    {"type":"column","title":"Revenue","categories":["Q1","Q2"],"series":[{"name":"FY25","values":[10,20],"color":"#2563EB"}]}
                </metadata>
                <rect x="80" y="160" width="520" height="360" fill="#F1F5F9"/>
            </g>
        </svg>"##;

        let report = validate_svg(svg);
        assert!(report.valid, "errors: {:?}", report.errors);

        let rendered = render_svg_to_png(svg, 1.0, load_system_fontdb(), None).expect("render png");
        assert!(rendered.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let doc = roxmltree::Document::parse(svg).expect("parse xml");
        let g = doc
            .descendants()
            .find(|n| is_chart_marker_group(*n))
            .expect("chart group");
        let (spec, bounds) = parse_and_validate_chart_group(g).expect("parse chart");
        assert_eq!(spec.chart_type, ChartType::Column);
        assert_eq!(spec.series[0].color.as_deref(), Some("2563EB"));
        assert_eq!(bounds.width, 520.0);
    }

    #[test]
    fn rejects_invalid_chart_metadata_and_orphan_metadata() {
        let bad_len = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <g data-pptx-replace-with="chart" data-x="0" data-y="0" data-width="400" data-height="300">
                <metadata type="application/json">
                    {"type":"line","categories":["Q1","Q2"],"series":[{"name":"S1","values":[1]}]}
                </metadata>
            </g>
        </svg>"#;
        let report = validate_svg(bad_len);
        assert!(!report.valid);
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.code == "invalid_chart_metadata")
        );

        let orphan = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
            <metadata type="application/json">{}</metadata>
        </svg>"#;
        let report = validate_svg(orphan);
        assert!(!report.valid);
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.code == "disallowed_metadata_location")
        );
    }
}
