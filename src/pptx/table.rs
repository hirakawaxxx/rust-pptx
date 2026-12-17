//! Native `<a:tbl>` XML for a validated [`TableSpec`].

use std::fmt::Write as _;

use quick_xml::escape::escape;

use crate::svg::{Border, Paragraph, TableCell, TableSpec};

const PX_EMU: f64 = 9525.0;
const DEFAULT_BORDER_EMU: i64 = 12700;

/// Splits `total` EMU by `weights` (equal parts when `None`), the last part taking the rounding rest.
fn split(total: i64, n: usize, weights: Option<&[f64]>) -> Vec<i64> {
    let equal = vec![1.0; n];
    let weights = weights.unwrap_or(&equal);
    let sum: f64 = weights.iter().sum();
    let mut out: Vec<i64> = weights
        .iter()
        .map(|w| ((w / sum) * total as f64).round().max(1.0) as i64)
        .collect();
    let used: i64 = out.iter().sum();
    if let Some(last) = out.last_mut() {
        *last = (*last + total - used).max(1);
    }
    out
}

fn fill(hex: &str, opacity: Option<f64>) -> String {
    match opacity {
        Some(o) if o < 1.0 => format!(
            r#"<a:solidFill><a:srgbClr val="{hex}"><a:alpha val="{}"/></a:srgbClr></a:solidFill>"#,
            (o * 100000.0).round() as i64
        ),
        _ => format!(r#"<a:solidFill><a:srgbClr val="{hex}"/></a:solidFill>"#),
    }
}

/// Character size in hundredths of a point from an SVG px size.
fn sz(px: f64) -> i64 {
    ((px * 0.75 * 100.0).round() as i64).clamp(600, 7200)
}

struct RunStyle<'a> {
    size: f64,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    color: &'a str,
}

fn run(out: &mut String, text: &str, s: &RunStyle, font: Option<&str>) {
    let _ = write!(
        out,
        r#"<a:r><a:rPr lang="ja-JP" sz="{}"{}{}{}{} dirty="0">{}"#,
        sz(s.size),
        if s.bold { r#" b="1""# } else { "" },
        if s.italic { r#" i="1""# } else { "" },
        if s.underline { r#" u="sng""# } else { "" },
        if s.strike {
            r#" strike="sngStrike""#
        } else {
            ""
        },
        fill(s.color, None)
    );
    if let Some(f) = font {
        let f = escape(f);
        let _ = write!(out, r#"<a:latin typeface="{f}"/><a:ea typeface="{f}"/>"#);
    }
    let _ = write!(out, "</a:rPr><a:t>{}</a:t></a:r>", escape(text));
}

fn paragraph(out: &mut String, align: Option<&str>, body: impl FnOnce(&mut String)) {
    out.push_str("<a:p>");
    if let Some(a) = align {
        let _ = write!(out, r#"<a:pPr algn="{a}"/>"#);
    }
    body(out);
    out.push_str("</a:p>");
}

fn border(tag: &str, side: Option<&Border>, color: &str, w: i64) -> String {
    match side {
        Some(b) if b.style == "none" => format!("<{tag}><a:noFill/></{tag}>"),
        Some(b) => format!(
            r#"<{tag} w="{}">{}</{tag}>"#,
            b.width.map_or(w, |px| (px * PX_EMU).round() as i64),
            fill(b.color.as_deref().unwrap_or(color), None)
        ),
        None => format!(r#"<{tag} w="{w}">{}</{tag}>"#, fill(color, None)),
    }
}

/// `<a:tbl>` sized to `cx` × `cy` EMU.
pub fn table_xml(spec: &TableSpec, cx: i64, cy: i64) -> String {
    let cols = spec.rows[0].len();
    let widths = split(cx, cols, spec.col_widths.as_deref());
    let heights = split(cy, spec.rows.len(), spec.row_heights.as_deref());
    let border_w = spec
        .border_width
        .map_or(DEFAULT_BORDER_EMU, |px| (px * PX_EMU).round() as i64);
    let font = spec.font_family.as_deref();

    let mut out = format!(
        r#"<a:tbl><a:tblPr firstRow="{}" bandRow="{}"/><a:tblGrid>"#,
        u8::from(spec.header_rows > 0),
        u8::from(spec.band_row)
    );
    for w in &widths {
        let _ = write!(out, r#"<a:gridCol w="{w}"/>"#);
    }
    out.push_str("</a:tblGrid>");

    // Covered cells: (hMerge, vMerge) by their offset from the span's anchor.
    let mut merged = vec![vec![None::<(bool, bool)>; cols]; spec.rows.len()];
    for (r, row) in spec.rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let (cs, rs) = (cell.col_span.unwrap_or(1), cell.row_span.unwrap_or(1));
            for (rr, mrow) in merged.iter_mut().enumerate().skip(r).take(rs) {
                for (cc, m) in mrow.iter_mut().enumerate().skip(c).take(cs) {
                    if (rr, cc) != (r, c) && !cell.merge_continuation {
                        *m = Some((cc > c, rr > r));
                    }
                }
            }
        }
    }

    for (r, row) in spec.rows.iter().enumerate() {
        let header = r < spec.header_rows;
        let body_index = r.saturating_sub(spec.header_rows);
        let bg = if header {
            &spec.header_bg
        } else if spec.band_row && body_index % 2 == 1 {
            &spec.alt_row_bg
        } else {
            &spec.row_bg
        };
        let fg = if header {
            &spec.header_text
        } else {
            &spec.text_color
        };
        let _ = write!(out, r#"<a:tr h="{}">"#, heights[r]);
        for (c, cell) in row.iter().enumerate() {
            write_cell(
                &mut out,
                spec,
                cell,
                merged[r][c],
                header,
                bg,
                fg,
                border_w,
                font,
            );
        }
        out.push_str("</a:tr>");
    }
    out + "</a:tbl>"
}

#[allow(clippy::too_many_arguments)]
fn write_cell(
    out: &mut String,
    spec: &TableSpec,
    cell: &TableCell,
    merged: Option<(bool, bool)>,
    header: bool,
    bg: &str,
    fg: &str,
    border_w: i64,
    font: Option<&str>,
) {
    out.push_str("<a:tc");
    if let Some(n) = cell.col_span.filter(|&n| n > 1) {
        let _ = write!(out, r#" gridSpan="{n}""#);
    }
    if let Some(n) = cell.row_span.filter(|&n| n > 1) {
        let _ = write!(out, r#" rowSpan="{n}""#);
    }
    if let Some((h, v)) = merged {
        if h {
            out.push_str(r#" hMerge="1""#);
        }
        if v {
            out.push_str(r#" vMerge="1""#);
        }
    }
    out.push_str("><a:txBody><a:bodyPr/><a:lstStyle/>");

    let base = RunStyle {
        size: cell.font_size.unwrap_or(spec.font_size),
        bold: cell.bold.unwrap_or(header),
        italic: false,
        underline: false,
        strike: false,
        color: cell.color.as_deref().unwrap_or(fg),
    };
    let align = cell.align.as_deref();
    if cell.paragraphs.is_empty() {
        for line in cell.text.split('\n') {
            paragraph(out, align, |out| {
                if !line.is_empty() {
                    run(out, line, &base, font);
                }
            });
        }
    }
    for p in &cell.paragraphs {
        match p {
            Paragraph::Text(t) => paragraph(out, align, |out| {
                if !t.is_empty() {
                    run(out, t, &base, font);
                }
            }),
            Paragraph::Styled(p) => paragraph(out, p.align.as_deref().or(align), |out| {
                if let Some(t) = &p.text {
                    run(out, t, &base, font);
                }
                for r in &p.runs {
                    let style = RunStyle {
                        size: r.font_size.unwrap_or(base.size),
                        bold: r.bold.unwrap_or(base.bold),
                        italic: r.italic,
                        underline: r.underline,
                        strike: r.strike,
                        color: r.color.as_deref().unwrap_or(base.color),
                    };
                    run(out, &r.text, &style, font);
                }
            }),
        }
    }

    let anchor = match cell.valign.as_deref() {
        Some("top") => "t",
        Some("bottom") => "b",
        _ => "ctr",
    };
    let _ = write!(
        out,
        r#"</a:txBody><a:tcPr marL="91440" marR="91440" marT="45720" marB="45720" anchor="{anchor}">"#
    );
    let b = cell.borders.clone().unwrap_or_default();
    let color = &spec.border_color;
    for (tag, side) in [
        ("a:lnL", &b.left),
        ("a:lnR", &b.right),
        ("a:lnT", &b.top),
        ("a:lnB", &b.bottom),
    ] {
        out.push_str(&border(tag, side.as_ref(), color, border_w));
    }
    for (tag, side) in [
        ("a:lnTlToBr", &b.diagonal_down),
        ("a:lnBlToTr", &b.diagonal_up),
    ] {
        if side.is_some() {
            out.push_str(&border(tag, side.as_ref(), color, border_w));
        }
    }
    out.push_str(&fill(cell.fill.as_deref().unwrap_or(bg), cell.fill_opacity));
    out.push_str("</a:tcPr></a:tc>");
}

#[cfg(test)]
mod tests {
    use crate::svg::{is_table_marker_group, parse_and_validate_table_group};

    #[test]
    fn writes_merges_borders_and_runs() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg"><g data-pptx-replace-with="table" data-x="0" data-y="0" data-width="300" data-height="200"><metadata type="application/json">
            {"headers":[{"text":"A","col_span":2,"row_span":2},{"merge_continuation":true}],
             "rows":[[{"merge_continuation":true},{"merge_continuation":true}],
                     [{"paragraphs":[{"runs":[{"text":"up","bold":true,"color":"#16A34A"},{"text":"x","strike":true}]}]},
                      {"text":"b\nc","borders":{"top":{"style":"none"},"diagonal_up":{"style":"solid","width":2}},"fill":"#2563EB","fill_opacity":0.5}]],
             "band_row":false,"font_family":"Noto Sans JP"}
        </metadata></g></svg>"##;
        let doc = roxmltree::Document::parse(svg).unwrap();
        let g = doc
            .descendants()
            .find(|n| is_table_marker_group(*n))
            .unwrap();
        let spec = parse_and_validate_table_group(g).unwrap();
        let xml = super::table_xml(&spec, 3_000_000, 2_000_000);

        assert!(xml.contains(r#"<a:tblPr firstRow="1" bandRow="0"/>"#));
        assert!(xml.contains(r#"<a:tc gridSpan="2" rowSpan="2">"#));
        assert!(xml.contains(r#"<a:tc hMerge="1">"#));
        assert!(xml.contains(r#"<a:tc vMerge="1">"#));
        assert!(xml.contains(r#"<a:tc hMerge="1" vMerge="1">"#));
        assert!(xml.contains(r#"b="1" dirty="0"><a:solidFill><a:srgbClr val="16A34A"/>"#));
        assert!(xml.contains(r#"strike="sngStrike""#));
        assert!(xml.contains(r#"<a:latin typeface="Noto Sans JP"/>"#));
        assert!(xml.contains("<a:lnT><a:noFill/></a:lnT>"));
        assert!(xml.contains(r#"<a:lnBlToTr w="19050">"#));
        assert!(xml.contains(r#"<a:alpha val="50000"/>"#));
        // "b\nc" is two paragraphs.
        assert!(xml.contains("<a:t>b</a:t></a:r></a:p><a:p>"));
    }
}
