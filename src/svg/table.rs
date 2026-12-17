//! Native PowerPoint table (`<a:tbl>`) marker parsing and validation.
//!
//! Format: `<g data-pptx-replace-with="table" data-x="..." data-y="..." data-width="..." data-height="...">`
//! containing `<metadata type="application/json">{ "headers": [...], "rows": [[...]] }</metadata>`
//! plus optional fallback SVG primitives rendered by `resvg` PNG preview.

use roxmltree::Node;
use serde::Deserialize;

use super::chart::{ChartBounds, normalize_hex_color};

/// A validated native table: header rows first, every row `cols` cells wide.
#[derive(Debug, Clone, PartialEq)]
pub struct TableSpec {
    pub rows: Vec<Vec<TableCell>>,
    pub header_rows: usize,
    pub bounds: ChartBounds,
    pub col_widths: Option<Vec<f64>>,
    pub row_heights: Option<Vec<f64>>,
    pub header_bg: String,
    pub header_text: String,
    pub row_bg: String,
    pub alt_row_bg: String,
    pub band_row: bool,
    pub text_color: String,
    pub border_color: String,
    /// Uniform border width in px; `None` keeps the 1 pt default.
    pub border_width: Option<f64>,
    pub font_size: f64,
    pub font_family: Option<String>,
}

/// One table cell. A JSON string or `null` is a plain cell.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableCell {
    #[serde(default)]
    pub text: String,
    /// Replaces `text` with several paragraphs and styled runs.
    #[serde(default)]
    pub paragraphs: Vec<Paragraph>,
    #[serde(default)]
    pub fill: Option<String>,
    #[serde(default)]
    pub fill_opacity: Option<f64>,
    #[serde(default)]
    pub color: Option<String>,
    /// `l` / `ctr` / `r`.
    #[serde(default)]
    pub align: Option<String>,
    /// `top` / `middle` / `bottom`.
    #[serde(default)]
    pub valign: Option<String>,
    #[serde(default)]
    pub bold: Option<bool>,
    #[serde(default)]
    pub font_size: Option<f64>,
    #[serde(default)]
    pub col_span: Option<usize>,
    #[serde(default)]
    pub row_span: Option<usize>,
    /// Marks a cell covered by another cell's span.
    #[serde(default)]
    pub merge_continuation: bool,
    #[serde(default)]
    pub borders: Option<Borders>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Paragraph {
    Text(String),
    Styled(StyledParagraph),
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyledParagraph {
    #[serde(default)]
    pub align: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub text: String,
    #[serde(default)]
    pub bold: Option<bool>,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strike: bool,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub font_size: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Borders {
    #[serde(default)]
    pub left: Option<Border>,
    #[serde(default)]
    pub right: Option<Border>,
    #[serde(default)]
    pub top: Option<Border>,
    #[serde(default)]
    pub bottom: Option<Border>,
    #[serde(default)]
    pub diagonal_down: Option<Border>,
    #[serde(default)]
    pub diagonal_up: Option<Border>,
}

/// `{"style":"none"}` or `{"style":"solid","color":"#RRGGBB","width":1}` (px).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Border {
    pub style: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub width: Option<f64>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawCell {
    Text(String),
    Cell(Box<TableCell>),
}

fn cell(raw: Option<RawCell>) -> TableCell {
    match raw {
        None => TableCell::default(),
        Some(RawCell::Text(text)) => TableCell {
            text,
            ..TableCell::default()
        },
        Some(RawCell::Cell(c)) => *c,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTableMetadata {
    #[serde(default)]
    headers: Vec<Option<RawCell>>,
    rows: Vec<Vec<Option<RawCell>>>,
    bounds: Option<ChartBounds>,
    col_widths: Option<Vec<f64>>,
    row_heights: Option<Vec<f64>>,
    header_bg: Option<String>,
    header_text: Option<String>,
    row_bg: Option<String>,
    alt_row_bg: Option<String>,
    band_row: Option<bool>,
    text_color: Option<String>,
    border_color: Option<String>,
    border_width: Option<f64>,
    font_size: Option<f64>,
    font_family: Option<String>,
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

    let header_rows = usize::from(!parsed.headers.is_empty());
    let mut rows: Vec<Vec<TableCell>> = std::iter::once(parsed.headers)
        .filter(|h| !h.is_empty())
        .chain(parsed.rows)
        .map(|r| r.into_iter().map(cell).collect())
        .collect();
    let col_count = rows.first().map_or(0, Vec::len);
    if col_count == 0 {
        return Err("table metadata must include at least one header or row cell".to_string());
    }
    for (idx, row) in rows.iter().enumerate() {
        if row.len() != col_count {
            return Err(format!(
                "table row {} has {} cell(s), expected {col_count}",
                idx + 1,
                row.len(),
            ));
        }
    }

    for (name, weights, n) in [
        ("col_widths", &parsed.col_widths, col_count),
        ("row_heights", &parsed.row_heights, rows.len()),
    ] {
        if let Some(w) = weights {
            if w.len() != n {
                return Err(format!("table {name} must have {n} entries"));
            }
            if w.iter().any(|w| !w.is_finite() || *w <= 0.0) {
                return Err(format!("table {name} must contain finite positive numbers"));
            }
        }
    }

    let bounds = resolve_table_bounds(node, parsed.bounds).ok_or_else(|| {
        "table marker must specify positive bounds via data-x/data-y/data-width/data-height, data-pptx-bounds, metadata.bounds, or a child <rect>"
            .to_string()
    })?;

    let font_size = parsed.font_size.unwrap_or(14.0);
    check_font_size(font_size)?;
    if parsed
        .border_width
        .is_some_and(|w| !w.is_finite() || w <= 0.0)
    {
        return Err("table border_width must be positive".to_string());
    }
    for row in rows.iter_mut() {
        for c in row.iter_mut() {
            validate_cell(c)?;
        }
    }
    validate_merges(&rows)?;

    Ok(TableSpec {
        rows,
        header_rows,
        bounds,
        col_widths: parsed.col_widths,
        row_heights: parsed.row_heights,
        header_bg: parse_hex_opt(parsed.header_bg.as_deref(), "18181B")?,
        header_text: parse_hex_opt(parsed.header_text.as_deref(), "FFFFFF")?,
        row_bg: parse_hex_opt(parsed.row_bg.as_deref(), "FFFFFF")?,
        alt_row_bg: parse_hex_opt(parsed.alt_row_bg.as_deref(), "F4F4F5")?,
        band_row: parsed.band_row.unwrap_or(true),
        text_color: parse_hex_opt(parsed.text_color.as_deref(), "18181B")?,
        border_color: parse_hex_opt(parsed.border_color.as_deref(), "E4E4E7")?,
        border_width: parsed.border_width,
        font_size,
        font_family: parsed.font_family.filter(|f| !f.trim().is_empty()),
    })
}

fn check_font_size(size: f64) -> Result<(), String> {
    if size.is_finite() && (8.0..=72.0).contains(&size) {
        Ok(())
    } else {
        Err("table font_size must be between 8 and 72".to_string())
    }
}

fn hex(slot: &mut Option<String>) -> Result<(), String> {
    if let Some(v) = slot.as_mut() {
        *v = normalize_hex_color(v)
            .ok_or_else(|| format!("invalid hex color in table metadata: '{v}'"))?;
    }
    Ok(())
}

fn one_of(value: Option<&str>, allowed: &[&str], what: &str) -> Result<(), String> {
    match value {
        Some(v) if !allowed.contains(&v) => Err(format!("table {what} must be one of {allowed:?}")),
        _ => Ok(()),
    }
}

/// Checks enums and sizes and normalizes every color of one cell to `RRGGBB`.
fn validate_cell(c: &mut TableCell) -> Result<(), String> {
    hex(&mut c.fill)?;
    hex(&mut c.color)?;
    one_of(c.align.as_deref(), &["l", "ctr", "r"], "align")?;
    one_of(c.valign.as_deref(), &["top", "middle", "bottom"], "valign")?;
    if c.fill_opacity.is_some_and(|o| !(0.0..=1.0).contains(&o)) {
        return Err("table fill_opacity must be 0..=1".to_string());
    }
    if let Some(size) = c.font_size {
        check_font_size(size)?;
    }
    if !c.paragraphs.is_empty() && !c.text.is_empty() {
        return Err("table cell takes text or paragraphs, not both".to_string());
    }
    for p in c.paragraphs.iter_mut() {
        if let Paragraph::Styled(p) = p {
            one_of(
                p.align.as_deref(),
                &["l", "ctr", "r", "just"],
                "paragraph align",
            )?;
            if p.text.is_some() == !p.runs.is_empty() {
                return Err("table paragraph needs exactly one of text or runs".to_string());
            }
            for r in p.runs.iter_mut() {
                hex(&mut r.color)?;
                if let Some(size) = r.font_size {
                    check_font_size(size)?;
                }
            }
        }
    }
    if let Some(b) = c.borders.as_mut() {
        for side in [
            &mut b.left,
            &mut b.right,
            &mut b.top,
            &mut b.bottom,
            &mut b.diagonal_down,
            &mut b.diagonal_up,
        ]
        .into_iter()
        .flatten()
        {
            one_of(Some(&side.style), &["none", "solid"], "border style")?;
            hex(&mut side.color)?;
            if side.width.is_some_and(|w| !w.is_finite() || w <= 0.0) {
                return Err("table border width must be positive".to_string());
            }
        }
    }
    if c.col_span == Some(0) || c.row_span == Some(0) {
        return Err("table col_span / row_span must be positive".to_string());
    }
    Ok(())
}

/// Spans must stay inside the grid, never overlap, and cover only blank
/// `merge_continuation` cells; every continuation cell must be covered.
fn validate_merges(rows: &[Vec<TableCell>]) -> Result<(), String> {
    let cols = rows[0].len();
    let mut covered = vec![vec![false; cols]; rows.len()];
    for (r, row) in rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            if cell.merge_continuation {
                if !covered[r][c] {
                    return Err(format!(
                        "table cell ({r},{c}) is a merge_continuation outside any span"
                    ));
                }
                if !cell.text.is_empty()
                    || !cell.paragraphs.is_empty()
                    || cell.col_span.is_some()
                    || cell.row_span.is_some()
                {
                    return Err(format!(
                        "table merge_continuation cell ({r},{c}) must be blank"
                    ));
                }
                continue;
            }
            if covered[r][c] {
                return Err(format!(
                    "table cell ({r},{c}) is covered by a span; mark it merge_continuation"
                ));
            }
            let (cs, rs) = (cell.col_span.unwrap_or(1), cell.row_span.unwrap_or(1));
            if c + cs > cols || r + rs > rows.len() {
                return Err(format!("table span at ({r},{c}) runs outside the grid"));
            }
            for rr in r..r + rs {
                for cc in c..c + cs {
                    if (rr, cc) != (r, c) {
                        if !rows[rr][cc].merge_continuation || covered[rr][cc] {
                            return Err(format!(
                                "table cell ({rr},{cc}) must be a merge_continuation covered by one span"
                            ));
                        }
                        covered[rr][cc] = true;
                    }
                }
            }
        }
    }
    Ok(())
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

    if let (Some(x), Some(y), Some(w), Some(h)) = (
        super::attr_num(node, "data-x"),
        super::attr_num(node, "data-y"),
        super::attr_num(node, "data-width"),
        super::attr_num(node, "data-height"),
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

    if let Some((x, y, width, height)) = super::pptx_bounds(node) {
        return Some(ChartBounds {
            x,
            y,
            width,
            height,
        });
    }

    for child in node.children().filter(|c| c.is_element()) {
        if child.tag_name().name() == "rect"
            && let (Some(w), Some(h)) = (
                super::attr_num(child, "width"),
                super::attr_num(child, "height"),
            )
            && w > 0.0
            && h > 0.0
        {
            return Some(ChartBounds {
                x: super::attr_num(child, "x").unwrap_or(0.0),
                y: super::attr_num(child, "y").unwrap_or(0.0),
                width: w,
                height: h,
            });
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(json: &str) -> Result<TableSpec, String> {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><g data-pptx-replace-with="table" data-x="0" data-y="0" data-width="300" data-height="200"><metadata type="application/json">{json}</metadata></g></svg>"#
        );
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let g = doc
            .descendants()
            .find(|n| is_table_marker_group(*n))
            .unwrap();
        parse_and_validate_table_group(g)
    }

    #[test]
    fn validates_merges_cells_and_borders() {
        let spec = parse(
            r#"{"headers":[{"text":"A","col_span":2},{"merge_continuation":true}],
                "rows":[[{"text":"x","row_span":2,"fill":"red"},"y"],[{"merge_continuation":true},null]]}"#,
        )
        .unwrap();
        assert_eq!(spec.header_rows, 1);
        assert_eq!(spec.rows.len(), 3);
        assert_eq!(spec.rows[1][0].fill.as_deref(), Some("FF0000"));

        // A table without headers is fine.
        assert_eq!(parse(r#"{"rows":[["a"]]}"#).unwrap().header_rows, 0);

        let bad = [
            r#"{"rows":[[{"text":"a","col_span":2},"b"]]}"#,
            r#"{"rows":[[{"text":"a","col_span":3},{"merge_continuation":true}]]}"#,
            r#"{"rows":[["a",{"merge_continuation":true}]]}"#,
            r#"{"rows":[[{"text":"a","col_span":2},{"merge_continuation":true,"text":"b"}]]}"#,
            r#"{"rows":[[{"text":"a","row_span":2},{"text":"b","row_span":2}],[{"merge_continuation":true},{"merge_continuation":true}],["c",{"text":"d","align":"center"}]]}"#,
            r#"{"rows":[[{"text":"a","borders":{"left":{"style":"dashed"}}}]]}"#,
            r#"{"rows":[[{"paragraphs":[{"text":"a","runs":[{"text":"b"}]}]}]]}"#,
            r#"{"rows":[[{"text":"a","colour":"red"}]]}"#,
            r#"{"rows":[["a"]],"row_heights":[1,2]}"#,
        ];
        for json in bad {
            assert!(parse(json).is_err(), "accepted {json}");
        }
    }
}
