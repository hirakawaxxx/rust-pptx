//! Native PowerPoint table (`<a:tbl>`) marker parsing and validation.
//!
//! Format: `<g data-pptx-replace-with="table" data-x="..." data-y="..." data-width="..." data-height="...">`
//! containing `<metadata type="application/json">{ "headers": [...], "rows": [[...]] }</metadata>`
//! plus optional fallback SVG primitives rendered by `resvg` PNG preview.

use roxmltree::Node;
use serde::Deserialize;

use super::chart::{ChartBounds, normalize_hex_color};

#[derive(Debug, Clone, PartialEq)]
pub struct TableSpec {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub bounds: ChartBounds,
    pub col_widths: Option<Vec<f64>>,
    pub header_bg: String,
    pub header_text: String,
    pub row_bg: String,
    pub alt_row_bg: String,
    pub text_color: String,
    pub border_color: String,
    pub font_size: f64,
}

#[derive(Debug, Deserialize)]
struct RawTableMetadata {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
    bounds: Option<ChartBounds>,
    col_widths: Option<Vec<f64>>,
    header_bg: Option<String>,
    header_text: Option<String>,
    row_bg: Option<String>,
    alt_row_bg: Option<String>,
    text_color: Option<String>,
    border_color: Option<String>,
    font_size: Option<f64>,
}

pub fn is_table_marker_group(node: Node<'_, '_>) -> bool {
    node.is_element()
        && node.tag_name().name() == "g"
        && node
            .attribute("data-pptx-replace-with")
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("table"))
}

pub fn parse_and_validate_table_group(node: Node<'_, '_>) -> Result<TableSpec, String> {
    let meta = node
        .children()
        .find(|c| c.is_element() && c.tag_name().name() == "metadata")
        .ok_or_else(|| {
            "<g data-pptx-replace-with=\"table\"> must contain a direct <metadata> child"
                .to_string()
        })?;

    let raw_json: String = meta
        .children()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect();
    let trimmed = raw_json.trim();
    if trimmed.is_empty() {
        return Err("table <metadata> JSON must not be empty".to_string());
    }

    let parsed: RawTableMetadata = serde_json::from_str(trimmed)
        .map_err(|err| format!("invalid table <metadata> JSON: {err}"))?;

    if parsed.headers.is_empty() {
        return Err("table metadata must include at least one header column".to_string());
    }
    let col_count = parsed.headers.len();
    for (idx, row) in parsed.rows.iter().enumerate() {
        if row.len() != col_count {
            return Err(format!(
                "table row {} has {} cell(s), expected {} to match headers",
                idx + 1,
                row.len(),
                col_count
            ));
        }
    }

    if let Some(ref widths) = parsed.col_widths {
        if widths.len() != col_count {
            return Err(format!(
                "table col_widths length ({}) must match headers length ({col_count})",
                widths.len()
            ));
        }
        if widths.iter().any(|w| !w.is_finite() || *w <= 0.0) {
            return Err("table col_widths must contain finite positive numbers".to_string());
        }
    }

    let bounds = resolve_table_bounds(node, parsed.bounds).ok_or_else(|| {
        "table marker must specify positive bounds via data-x/data-y/data-width/data-height, data-pptx-bounds, metadata.bounds, or a child <rect>"
            .to_string()
    })?;

    let font_size = parsed.font_size.unwrap_or(14.0);
    if !font_size.is_finite() || font_size < 8.0 || font_size > 72.0 {
        return Err("table font_size must be between 8 and 72".to_string());
    }

    Ok(TableSpec {
        headers: parsed.headers,
        rows: parsed.rows,
        bounds,
        col_widths: parsed.col_widths,
        header_bg: parse_hex_opt(parsed.header_bg.as_deref(), "18181B")?,
        header_text: parse_hex_opt(parsed.header_text.as_deref(), "FFFFFF")?,
        row_bg: parse_hex_opt(parsed.row_bg.as_deref(), "FFFFFF")?,
        alt_row_bg: parse_hex_opt(parsed.alt_row_bg.as_deref(), "F4F4F5")?,
        text_color: parse_hex_opt(parsed.text_color.as_deref(), "18181B")?,
        border_color: parse_hex_opt(parsed.border_color.as_deref(), "E4E4E7")?,
        font_size,
    })
}

fn parse_hex_opt(raw: Option<&str>, default_hex: &str) -> Result<String, String> {
    match raw {
        Some(v) => normalize_hex_color(v)
            .ok_or_else(|| format!("invalid hex color in table metadata: '{v}'")),
        None => Ok(default_hex.to_string()),
    }
}

fn resolve_table_bounds(node: Node<'_, '_>, from_meta: Option<ChartBounds>) -> Option<ChartBounds> {
    if let Some(b) = from_meta
        && b.x.is_finite()
        && b.y.is_finite()
        && b.width.is_finite()
        && b.height.is_finite()
        && b.width > 0.0
        && b.height > 0.0
    {
        return Some(b);
    }

    let attr_f = |n: Node<'_, '_>, k: &str| {
        n.attribute(k)?
            .trim()
            .strip_suffix("px")
            .unwrap_or(n.attribute(k)?.trim())
            .parse::<f64>()
            .ok()
    };

    if let (Some(x), Some(y), Some(w), Some(h)) = (
        attr_f(node, "data-x"),
        attr_f(node, "data-y"),
        attr_f(node, "data-width"),
        attr_f(node, "data-height"),
    ) && w > 0.0
        && h > 0.0
    {
        return Some(ChartBounds {
            x,
            y,
            width: w,
            height: h,
        });
    }

    if let Some(raw) = node.attribute("data-pptx-bounds") {
        let nums: Vec<f64> = raw
            .split_whitespace()
            .filter_map(|s| s.parse::<f64>().ok())
            .collect();
        if nums.len() == 4 && nums.iter().all(|v| v.is_finite()) && nums[2] > 0.0 && nums[3] > 0.0 {
            return Some(ChartBounds {
                x: nums[0],
                y: nums[1],
                width: nums[2],
                height: nums[3],
            });
        }
    }

    for child in node.children().filter(|c| c.is_element()) {
        if child.tag_name().name() == "rect"
            && let (Some(w), Some(h)) = (attr_f(child, "width"), attr_f(child, "height"))
            && w > 0.0
            && h > 0.0
        {
            return Some(ChartBounds {
                x: attr_f(child, "x").unwrap_or(0.0),
                y: attr_f(child, "y").unwrap_or(0.0),
                width: w,
                height: h,
            });
        }
    }

    None
}
