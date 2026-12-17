use std::fmt::Write as _;
use std::io::{Cursor, Write};

use anyhow::{Context, Result};
use quick_xml::escape::escape;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::svg::{ChartAxis, ChartSeries, ChartSpec, ChartStyle, ChartType, DataLabels};

pub const NS_CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
pub const NS_CHARTEX: &str = "http://schemas.microsoft.com/office/drawing/2014/chartex";
pub const NS_SPREADSHEETML: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
pub const REL_CHART: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
pub const REL_CHARTEX: &str = "http://schemas.microsoft.com/office/2014/relationships/chartEx";
pub const REL_PACKAGE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/package";
pub const REL_WORKSHEET: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
const REL_CHART_STYLE: &str = "http://schemas.microsoft.com/office/2011/relationships/chartStyle";
const REL_CHART_COLORS: &str =
    "http://schemas.microsoft.com/office/2011/relationships/chartColorStyle";
const CT_CHART: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const CT_CHARTEX: &str = "application/vnd.ms-office.chartex+xml";
const CT_CHART_STYLE: &str = "application/vnd.ms-office.chartstyle+xml";
const CT_CHART_COLORS: &str = "application/vnd.ms-office.chartcolorstyle+xml";
const CHARTEX_STYLE: &str = include_str!("../../assets/charts/chartex-style.xml");

const DEFAULT_PALETTE: &[&str] = &[
    "2563EB", "F97316", "10B981", "8B5CF6", "EF4444", "06B6D4", "EAB308", "EC4899",
];
const TEXT_COLOR: &str = "334155";
const TITLE_COLOR: &str = "1E293B";
// Primary category/value axis ids, then the secondary pair of a combo chart.
const AX: [u32; 4] = [100001, 100002, 100003, 100004];

/// Native chart artifacts to embed into the PPTX archive.
#[derive(Debug, Clone)]
pub struct EmbeddedChart {
    pub rel_id: String,
    pub chart_index: usize,
    pub chart_xml: Vec<u8>,
    pub xlsx_bytes: Vec<u8>,
    /// ChartEx color style part; `Some` marks a `cx:chartSpace` chart.
    pub chartex_colors: Option<Vec<u8>>,
}

impl EmbeddedChart {
    pub fn rel_type(&self) -> &'static str {
        if self.chartex_colors.is_some() {
            REL_CHARTEX
        } else {
            REL_CHART
        }
    }

    /// `[Content_Types].xml` overrides of the chart's own parts.
    pub fn overrides(&self) -> Vec<(String, &'static str)> {
        let n = self.chart_index;
        if self.chartex_colors.is_none() {
            return vec![(format!("/ppt/charts/chart{n}.xml"), CT_CHART)];
        }
        vec![
            (format!("/ppt/charts/chart{n}.xml"), CT_CHARTEX),
            (format!("/ppt/charts/style{n}.xml"), CT_CHART_STYLE),
            (format!("/ppt/charts/colors{n}.xml"), CT_CHART_COLORS),
        ]
    }

    /// Package parts: chart XML, its rels, the workbook, and ChartEx style/colors.
    pub fn into_parts(self) -> Result<Vec<(String, Vec<u8>)>> {
        let n = self.chart_index;
        let mut rels = vec![(
            "rId1",
            REL_PACKAGE,
            format!("../embeddings/Microsoft_Excel_Worksheet{n}.xlsx"),
        )];
        if self.chartex_colors.is_some() {
            rels.push(("rId2", REL_CHART_STYLE, format!("style{n}.xml")));
            rels.push(("rId3", REL_CHART_COLORS, format!("colors{n}.xml")));
        }
        let rels: Vec<(&str, &str, &str)> =
            rels.iter().map(|(i, t, p)| (*i, *t, p.as_str())).collect();
        let mut parts = vec![
            (format!("ppt/charts/chart{n}.xml"), self.chart_xml),
            (
                format!("ppt/charts/_rels/chart{n}.xml.rels"),
                super::write_relationships(&rels)?,
            ),
            (
                format!("ppt/embeddings/Microsoft_Excel_Worksheet{n}.xlsx"),
                self.xlsx_bytes,
            ),
        ];
        if let Some(colors) = self.chartex_colors {
            parts.push((format!("ppt/charts/colors{n}.xml"), colors));
            parts.push((
                format!("ppt/charts/style{n}.xml"),
                CHARTEX_STYLE.as_bytes().to_vec(),
            ));
        }
        Ok(parts)
    }
}

/// Builds the chart part and its backing workbook.
pub fn build_chart_assets(
    spec: &ChartSpec,
    rel_id: String,
    chart_index: usize,
) -> Result<EmbeddedChart> {
    let (chart_xml, sheet, chartex_colors) = if spec.chart_type.is_chartex() {
        let (xml, sheet) = chartex_xml(spec);
        (xml, sheet, Some(chartex_colors_xml(spec).into_bytes()))
    } else {
        let (xml, sheet) = chart_xml(spec);
        (xml, sheet, None)
    };
    Ok(EmbeddedChart {
        rel_id,
        chart_index,
        chart_xml: chart_xml.into_bytes(),
        xlsx_bytes: build_minimal_xlsx(&sheet)?,
        chartex_colors,
    })
}

/// One worksheet cell of the embedded workbook.
#[derive(Clone)]
enum Cell {
    S(String),
    N(f64),
    E,
}

type Sheet = Vec<Vec<Cell>>;

fn col_letter(mut col_zero_based: usize) -> String {
    let mut chars = Vec::new();
    loop {
        let rem = col_zero_based % 26;
        chars.push((b'A' + rem as u8) as char);
        if col_zero_based < 26 {
            break;
        }
        col_zero_based = col_zero_based / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

/// `Sheet1!$C$2:$C${n+1}`: rows 2.. of one column.
fn col_range(col: usize, n: usize) -> String {
    let c = col_letter(col);
    format!("Sheet1!${c}$2:${c}${}", n + 1)
}

fn palette(spec: &ChartSpec) -> Vec<&str> {
    match spec.style.as_ref().map(|s| &s.colors) {
        Some(colors) if !colors.is_empty() => colors.iter().map(String::as_str).collect(),
        _ => DEFAULT_PALETTE.to_vec(),
    }
}

fn style_color(spec: &ChartSpec, pick: fn(&ChartStyle) -> &Option<String>) -> Option<&str> {
    spec.style.as_ref().and_then(|s| pick(s).as_deref())
}

fn solid(hex: &str) -> String {
    format!(r#"<a:solidFill><a:srgbClr val="{hex}"/></a:solidFill>"#)
}

fn solid_alpha(hex: &str, opacity: Option<f64>) -> String {
    match opacity {
        Some(o) if o < 1.0 => format!(
            r#"<a:solidFill><a:srgbClr val="{hex}"><a:alpha val="{}"/></a:srgbClr></a:solidFill>"#,
            (o * 100000.0).round() as i64
        ),
        _ => solid(hex),
    }
}

fn line(hex: &str, w: u32) -> String {
    format!(r#"<a:ln w="{w}" cap="rnd">{}<a:round/></a:ln>"#, solid(hex))
}

const NO_LINE: &str = "<a:ln><a:noFill/></a:ln>";

fn num(v: f64) -> String {
    v.to_string()
}

fn str_cache(items: &[&str]) -> String {
    let mut out = format!(r#"<c:strCache><c:ptCount val="{}"/>"#, items.len());
    for (i, v) in items.iter().enumerate() {
        let _ = write!(out, r#"<c:pt idx="{i}"><c:v>{}</c:v></c:pt>"#, escape(*v));
    }
    out + "</c:strCache>"
}

fn str_ref(f: &str, items: &[&str]) -> String {
    format!("<c:strRef><c:f>{f}</c:f>{}</c:strRef>", str_cache(items))
}

/// A number reference whose cache leaves `None` points out (a gap).
fn num_ref(f: &str, values: &[Option<f64>]) -> String {
    let mut out = format!(
        r#"<c:numRef><c:f>{f}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{}"/>"#,
        values.len()
    );
    for (i, v) in values.iter().enumerate() {
        if let Some(v) = v {
            let _ = write!(out, r#"<c:pt idx="{i}"><c:v>{}</c:v></c:pt>"#, num(*v));
        }
    }
    out + "</c:numCache></c:numRef>"
}

fn some(values: &[f64]) -> Vec<Option<f64>> {
    values.iter().copied().map(Some).collect()
}

fn title_xml(text: &str, sz: u32, bold: bool, color: &str, rot: bool) -> String {
    format!(
        r#"<c:title><c:tx><c:rich><a:bodyPr{}/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="{sz}" b="{b}">{fill}</a:defRPr></a:pPr><a:r><a:rPr lang="ja-JP" sz="{sz}" b="{b}">{fill}</a:rPr><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title>"#,
        if rot {
            r#" rot="-5400000" vert="horz""#
        } else {
            ""
        },
        escape(text),
        b = u8::from(bold),
        fill = solid(color),
    )
}

fn tx_pr(color: &str, sz: u32) -> String {
    format!(
        r#"<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="{sz}">{}</a:defRPr></a:pPr><a:endParaRPr lang="ja-JP"/></a:p></c:txPr>"#,
        solid(color)
    )
}

/// The category sheet: `A` = categories, then one value column per series.
fn category_sheet(spec: &ChartSpec) -> Sheet {
    let mut sheet = vec![
        std::iter::once(Cell::E)
            .chain(spec.series.iter().map(|s| Cell::S(s.name.clone())))
            .collect::<Vec<_>>(),
    ];
    for (i, cat) in spec.categories.iter().enumerate() {
        let mut row = vec![Cell::S(cat.clone())];
        row.extend(
            spec.series
                .iter()
                .map(|s| s.values[i].map_or(Cell::E, Cell::N)),
        );
        sheet.push(row);
    }
    sheet
}

/// The XY sheet: per series `x`, `y` (and `size`) columns side by side.
fn xy_sheet(spec: &ChartSpec, width: usize) -> Sheet {
    let rows = spec.series.iter().map(|s| s.x.len()).max().unwrap_or(0);
    let mut sheet = vec![vec![Cell::E; width * spec.series.len()]; rows + 1];
    for (i, s) in spec.series.iter().enumerate() {
        let c = i * width;
        sheet[0][c] = Cell::S(format!("{} X", s.name));
        sheet[0][c + 1] = Cell::S(s.name.clone());
        if width == 3 {
            sheet[0][c + 2] = Cell::S(format!("{} Size", s.name));
        }
        for (r, ((x, y), size)) in
            s.x.iter()
                .zip(&s.y)
                .zip(s.size.iter().map(Some).chain(std::iter::repeat(None)))
                .enumerate()
        {
            sheet[r + 1][c] = Cell::N(*x);
            sheet[r + 1][c + 1] = Cell::N(*y);
            if let Some(size) = size {
                sheet[r + 1][c + 2] = Cell::N(*size);
            }
        }
    }
    sheet
}

fn series_head(idx: usize, name_col: usize, name: &str) -> String {
    let c = col_letter(name_col);
    format!(
        r#"<c:ser><c:idx val="{idx}"/><c:order val="{idx}"/><c:tx>{}</c:tx>"#,
        str_ref(&format!("Sheet1!${c}$1"), &[name])
    )
}

fn marker(symbol: &str, hex: &str) -> String {
    if symbol == "none" {
        return r#"<c:marker><c:symbol val="none"/></c:marker>"#.to_string();
    }
    format!(
        r#"<c:marker><c:symbol val="{symbol}"/><c:size val="5"/><c:spPr>{}{}</c:spPr></c:marker>"#,
        solid(hex),
        line(hex, 9525)
    )
}

/// One `c:ser` of a category plot (`kind` is the plot's own type).
fn category_series(spec: &ChartSpec, kind: ChartType, idx: usize, s: &ChartSeries) -> String {
    use ChartType::*;
    let pal = palette(spec);
    let hex = s.color.as_deref().unwrap_or(pal[idx % pal.len()]);
    let markers = spec.line_style.as_deref() != Some("line");
    let mut out = series_head(idx, idx + 1, &s.name);
    let point = |i: usize| s.point_colors.get(i).and_then(|c| c.as_deref());
    match kind {
        Column | Bar => {
            let _ = write!(
                out,
                r#"<c:spPr>{}{NO_LINE}</c:spPr><c:invertIfNegative val="0"/>"#,
                solid(hex)
            );
            for (i, c) in (0..s.values.len()).filter_map(|i| point(i).map(|c| (i, c))) {
                let _ = write!(
                    out,
                    r#"<c:dPt><c:idx val="{i}"/><c:invertIfNegative val="0"/><c:bubble3D val="0"/><c:spPr>{}{NO_LINE}</c:spPr></c:dPt>"#,
                    solid(c)
                );
            }
        }
        Line | Radar | RadarMarkers | Stock => {
            let (ln, symbol) = match kind {
                Line => (line(hex, 28575), if markers { "circle" } else { "none" }),
                RadarMarkers => (line(hex, 28575), "circle"),
                Radar => (line(hex, 28575), "none"),
                _ => (NO_LINE.to_string(), "none"),
            };
            let _ = write!(out, "<c:spPr>{ln}</c:spPr>{}", marker(symbol, hex));
            for (i, c) in (0..s.values.len()).filter_map(|i| point(i).map(|c| (i, c))) {
                let _ = write!(
                    out,
                    r#"<c:dPt><c:idx val="{i}"/>{}<c:bubble3D val="0"/></c:dPt>"#,
                    marker("circle", c)
                );
            }
        }
        Area | RadarFilled => {
            let _ = write!(
                out,
                "<c:spPr>{}{NO_LINE}</c:spPr>",
                solid_alpha(hex, s.fill_opacity)
            );
            if kind == RadarFilled {
                out.push_str(&marker("none", hex));
            }
        }
        _ => {
            // Pie family: one slice per category.
            for i in 0..s.values.len() {
                let c = point(i).unwrap_or(pal[i % pal.len()]);
                let _ = write!(
                    out,
                    r#"<c:dPt><c:idx val="{i}"/><c:bubble3D val="0"/><c:spPr>{}{}</c:spPr></c:dPt>"#,
                    solid(c),
                    line("FFFFFF", 12700)
                );
            }
        }
    }
    let n = spec.categories.len();
    let cats: Vec<&str> = spec.categories.iter().map(String::as_str).collect();
    let _ = write!(
        out,
        "<c:cat>{}</c:cat><c:val>{}</c:val>",
        str_ref(&col_range(0, n), &cats),
        num_ref(&col_range(idx + 1, n), &s.values)
    );
    if matches!(kind, Line | Stock) {
        out.push_str(r#"<c:smooth val="0"/>"#);
    }
    out + "</c:ser>"
}

fn xy_series(spec: &ChartSpec, idx: usize, s: &ChartSeries) -> String {
    let pal = palette(spec);
    let hex = s.color.as_deref().unwrap_or(pal[idx % pal.len()]);
    let bubble = spec.chart_type == ChartType::Bubble;
    let width = if bubble { 3 } else { 2 };
    let c = idx * width;
    let n = s.x.len();
    let mut out = series_head(idx, c + 1, &s.name);
    let style = spec.scatter_style.as_deref().unwrap_or("marker");
    if bubble {
        let _ = write!(
            out,
            r#"<c:spPr>{}{}</c:spPr><c:invertIfNegative val="0"/>"#,
            solid_alpha(hex, Some(0.75)),
            line(hex, 9525)
        );
    } else {
        let ln = if style != "marker" {
            line(hex, 28575)
        } else {
            NO_LINE.to_string()
        };
        let symbol = if style.ends_with("arker") {
            "circle"
        } else {
            "none"
        };
        let _ = write!(out, "<c:spPr>{ln}</c:spPr>{}", marker(symbol, hex));
    }
    let _ = write!(
        out,
        "<c:xVal>{}</c:xVal><c:yVal>{}</c:yVal>",
        num_ref(&col_range(c, n), &some(&s.x)),
        num_ref(&col_range(c + 1, n), &some(&s.y))
    );
    if bubble {
        let _ = write!(
            out,
            r#"<c:bubbleSize>{}</c:bubbleSize><c:bubble3D val="0"/>"#,
            num_ref(&col_range(c + 2, n), &some(&s.size))
        );
    } else {
        let _ = write!(
            out,
            r#"<c:smooth val="{}"/>"#,
            u8::from(style.starts_with("smooth"))
        );
    }
    out + "</c:ser>"
}

fn d_lbls(spec: &ChartSpec, kind: ChartType) -> String {
    use ChartType::*;
    let flags = |val: bool, cat: bool, pct: bool| {
        format!(
            r#"<c:showLegendKey val="0"/><c:showVal val="{}"/><c:showCatName val="{}"/><c:showSerName val="0"/><c:showPercent val="{}"/><c:showBubbleSize val="0"/>"#,
            u8::from(val),
            u8::from(cat),
            u8::from(pct)
        )
    };
    if matches!(kind, Pie | Doughnut | PieOfPie | BarOfPie) {
        return format!(
            r#"<c:dLbls>{}<c:showLeaderLines val="1"/></c:dLbls>"#,
            flags(false, true, true)
        );
    }
    let (fmt, pos) = match &spec.data_labels {
        None | Some(DataLabels::On(false)) => {
            return format!("<c:dLbls>{}</c:dLbls>", flags(false, false, false));
        }
        Some(DataLabels::On(true)) => (None, None),
        Some(DataLabels::Detailed {
            position,
            number_format,
        }) => (number_format.as_deref(), position.as_deref()),
    };
    let mut out = String::from("<c:dLbls>");
    if let Some(f) = fmt {
        let _ = write!(
            out,
            r#"<c:numFmt formatCode="{}" sourceLinked="0"/>"#,
            escape(f)
        );
    }
    out.push_str(&tx_pr(
        style_color(spec, |s| &s.text_color).unwrap_or(TEXT_COLOR),
        1000,
    ));
    if let Some(p) = pos {
        let ooxml = match p {
            "outside_end" => "outEnd",
            "inside_end" => "inEnd",
            "inside_base" => "inBase",
            "above" => "t",
            "below" => "b",
            "left" => "l",
            "right" => "r",
            _ => "ctr",
        };
        let _ = write!(out, r#"<c:dLblPos val="{ooxml}"/>"#);
    }
    out + &flags(true, false, false) + "</c:dLbls>"
}

fn scaling(axis: Option<&ChartAxis>) -> String {
    let mut out = format!(
        r#"<c:scaling><c:orientation val="{}"/>"#,
        if axis.is_some_and(|a| a.reverse) {
            "maxMin"
        } else {
            "minMax"
        }
    );
    if let Some(v) = axis.and_then(|a| a.maximum) {
        let _ = write!(out, r#"<c:max val="{}"/>"#, num(v));
    }
    if let Some(v) = axis.and_then(|a| a.minimum) {
        let _ = write!(out, r#"<c:min val="{}"/>"#, num(v));
    }
    out + "</c:scaling>"
}

struct AxisSpec<'a> {
    tag: &'static str,
    id: u32,
    cross: u32,
    pos: &'static str,
    axis: Option<&'a ChartAxis>,
    gridlines: bool,
    crosses: &'static str,
    deleted: bool,
}

fn axis_xml(spec: &ChartSpec, a: AxisSpec) -> String {
    let text = style_color(spec, |s| &s.text_color).unwrap_or(TEXT_COLOR);
    let axis_line = style_color(spec, |s| &s.axis_color).unwrap_or("CBD5E1");
    let grid = style_color(spec, |s| &s.grid_color).unwrap_or("E2E8F0");
    let value = a.tag == "c:valAx";
    let deleted = a.deleted || a.axis.is_some_and(|x| x.visible == Some(false));
    let mut out = format!(
        r#"<{tag}><c:axId val="{}"/>{}<c:delete val="{}"/><c:axPos val="{}"/>"#,
        a.id,
        scaling(a.axis),
        u8::from(deleted),
        a.pos,
        tag = a.tag
    );
    if a.axis
        .and_then(|x| x.major_gridlines)
        .unwrap_or(a.gridlines)
    {
        let _ = write!(
            out,
            "<c:majorGridlines><c:spPr>{}</c:spPr></c:majorGridlines>",
            line(grid, 9525)
        );
    }
    if let Some(t) = a.axis.and_then(|x| x.title.as_deref()) {
        out.push_str(&title_xml(
            t,
            1000,
            false,
            text,
            value && matches!(a.pos, "l" | "r"),
        ));
    }
    match a.axis.and_then(|x| x.number_format.as_deref()) {
        Some(f) => {
            let _ = write!(
                out,
                r#"<c:numFmt formatCode="{}" sourceLinked="0"/>"#,
                escape(f)
            );
        }
        None if value => out.push_str(r#"<c:numFmt formatCode="General" sourceLinked="1"/>"#),
        None => {}
    }
    let _ = write!(
        out,
        r#"<c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:spPr>{}</c:spPr>{}<c:crossAx val="{}"/><c:crosses val="{}"/>"#,
        line(axis_line, 9525),
        tx_pr(text, 1000),
        a.cross,
        a.crosses
    );
    if value {
        let between = if matches!(spec.chart_type, ChartType::Scatter | ChartType::Bubble) {
            "midCat"
        } else {
            "between"
        };
        let _ = write!(out, r#"<c:crossBetween val="{between}"/>"#);
        if let Some(u) = a.axis.and_then(|x| x.major_unit) {
            let _ = write!(out, r#"<c:majorUnit val="{}"/>"#, num(u));
        }
    } else {
        out.push_str(r#"<c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/><c:noMultiLvlLbl val="0"/>"#);
    }
    let _ = write!(out, "</{}>", a.tag);
    out
}

/// One category plot group (`c:barChart`, `c:lineChart`, …) over `members`.
fn plot_group(spec: &ChartSpec, kind: ChartType, members: &[usize], secondary: bool) -> String {
    use ChartType::*;
    let series: String = members
        .iter()
        .map(|&i| category_series(spec, kind, i, &spec.series[i]))
        .collect();
    let labels = d_lbls(spec, kind);
    let ax = if secondary { &AX[2..] } else { &AX[..2] };
    let ax_ids = format!(r#"<c:axId val="{}"/><c:axId val="{}"/>"#, ax[0], ax[1]);
    let grouping = spec.grouping.as_deref();
    match kind {
        Column | Bar => {
            let g = grouping.unwrap_or("clustered");
            let overlap = match (spec.overlap, g) {
                (Some(o), _) => format!(r#"<c:overlap val="{o}"/>"#),
                (None, "clustered") => String::new(),
                _ => r#"<c:overlap val="100"/>"#.to_string(),
            };
            format!(
                r#"<c:barChart><c:barDir val="{}"/><c:grouping val="{g}"/><c:varyColors val="0"/>{series}{labels}<c:gapWidth val="{}"/>{overlap}{ax_ids}</c:barChart>"#,
                if kind == Bar { "bar" } else { "col" },
                spec.gap_width.unwrap_or(150)
            )
        }
        Line => format!(
            r#"<c:lineChart><c:grouping val="{}"/><c:varyColors val="0"/>{series}{labels}<c:marker val="1"/>{ax_ids}</c:lineChart>"#,
            grouping.unwrap_or("standard")
        ),
        Area => format!(
            r#"<c:areaChart><c:grouping val="{}"/><c:varyColors val="0"/>{series}{labels}{ax_ids}</c:areaChart>"#,
            grouping.unwrap_or("standard")
        ),
        Radar | RadarMarkers | RadarFilled => format!(
            r#"<c:radarChart><c:radarStyle val="{}"/><c:varyColors val="0"/>{series}{labels}{ax_ids}</c:radarChart>"#,
            if kind == RadarFilled {
                "filled"
            } else {
                "marker"
            }
        ),
        Stock => format!(
            r#"<c:stockChart>{series}{labels}<c:hiLowLines><c:spPr>{}</c:spPr></c:hiLowLines><c:upDownBars><c:gapWidth val="150"/><c:upBars><c:spPr>{}{}</c:spPr></c:upBars><c:downBars><c:spPr>{}{}</c:spPr></c:downBars></c:upDownBars>{ax_ids}</c:stockChart>"#,
            line("64748B", 9525),
            solid("FFFFFF"),
            line("64748B", 9525),
            solid("334155"),
            line("334155", 9525)
        ),
        Pie => format!(
            r#"<c:pieChart><c:varyColors val="1"/>{series}{labels}<c:firstSliceAng val="0"/></c:pieChart>"#
        ),
        Doughnut => format!(
            r#"<c:doughnutChart><c:varyColors val="1"/>{series}{labels}<c:firstSliceAng val="0"/><c:holeSize val="{}"/></c:doughnutChart>"#,
            spec.hole_size.unwrap_or(75)
        ),
        _ => format!(
            r#"<c:ofPieChart><c:ofPieType val="{}"/><c:varyColors val="1"/>{series}{labels}<c:gapWidth val="100"/><c:secondPieSize val="75"/><c:serLines><c:spPr>{}</c:spPr></c:serLines></c:ofPieChart>"#,
            if kind == BarOfPie { "bar" } else { "pie" },
            line("94A3B8", 9525)
        ),
    }
}

/// Plot groups and axes inside `c:plotArea`.
fn plot_area(spec: &ChartSpec) -> String {
    use ChartType::*;
    let t = spec.chart_type;
    let axes = spec.axes.clone().unwrap_or_default();
    match t {
        Pie | Doughnut | PieOfPie | BarOfPie => plot_group(spec, t, &[0], false),
        Scatter | Bubble => {
            let series: String = (0..spec.series.len())
                .map(|i| xy_series(spec, i, &spec.series[i]))
                .collect();
            let group = if t == Scatter {
                let style = spec.scatter_style.as_deref().unwrap_or("marker");
                format!(
                    r#"<c:scatterChart><c:scatterStyle val="{style}"/><c:varyColors val="0"/>{series}{}<c:axId val="{}"/><c:axId val="{}"/></c:scatterChart>"#,
                    d_lbls(spec, t),
                    AX[0],
                    AX[1]
                )
            } else {
                format!(
                    r#"<c:bubbleChart><c:varyColors val="0"/>{series}{}<c:bubbleScale val="100"/><c:showNegBubbles val="0"/><c:axId val="{}"/><c:axId val="{}"/></c:bubbleChart>"#,
                    d_lbls(spec, t),
                    AX[0],
                    AX[1]
                )
            };
            let ax = |tag, id, cross, pos, axis, gridlines| {
                axis_xml(
                    spec,
                    AxisSpec {
                        tag,
                        id,
                        cross,
                        pos,
                        axis,
                        gridlines,
                        crosses: "autoZero",
                        deleted: false,
                    },
                )
            };
            group
                + &ax("c:valAx", AX[0], AX[1], "b", axes.x.as_ref(), false)
                + &ax("c:valAx", AX[1], AX[0], "l", axes.y.as_ref(), true)
        }
        _ => {
            // Category charts; a combo splits into one group per (type, axis), areas first.
            let mut groups: Vec<(ChartType, bool, Vec<usize>)> = Vec::new();
            for (i, s) in spec.series.iter().enumerate() {
                let kind = s.series_type.unwrap_or(t);
                let secondary = s.axis.as_deref() == Some("secondary");
                match groups.iter_mut().find(|g| g.0 == kind && g.1 == secondary) {
                    Some(g) => g.2.push(i),
                    None => groups.push((kind, secondary, vec![i])),
                }
            }
            groups.sort_by_key(|g| (g.0 != Area, g.0 == Line));
            let mut out: String = groups
                .iter()
                .map(|(kind, sec, members)| plot_group(spec, *kind, members, *sec))
                .collect();
            let bar = groups.iter().any(|g| g.0 == Bar);
            let cat_reversed = axes.category.as_ref().is_some_and(|a| a.reverse);
            out += &axis_xml(
                spec,
                AxisSpec {
                    tag: "c:catAx",
                    id: AX[0],
                    cross: AX[1],
                    pos: if bar { "l" } else { "b" },
                    axis: axes.category.as_ref(),
                    gridlines: false,
                    crosses: "autoZero",
                    deleted: false,
                },
            );
            out += &axis_xml(
                spec,
                AxisSpec {
                    tag: "c:valAx",
                    id: AX[1],
                    cross: AX[0],
                    pos: if bar { "b" } else { "l" },
                    axis: axes.value.as_ref(),
                    gridlines: true,
                    // A reversed category axis would otherwise carry the value axis to the far side.
                    crosses: if cat_reversed { "max" } else { "autoZero" },
                    deleted: false,
                },
            );
            if groups.iter().any(|g| g.1) {
                out += &axis_xml(
                    spec,
                    AxisSpec {
                        tag: "c:catAx",
                        id: AX[2],
                        cross: AX[3],
                        pos: "b",
                        axis: None,
                        gridlines: false,
                        crosses: "autoZero",
                        deleted: true,
                    },
                );
                out += &axis_xml(
                    spec,
                    AxisSpec {
                        tag: "c:valAx",
                        id: AX[3],
                        cross: AX[2],
                        pos: "r",
                        axis: axes.secondary_value.as_ref(),
                        gridlines: false,
                        crosses: "max",
                        deleted: false,
                    },
                );
            }
            out
        }
    }
}

fn chart_xml(spec: &ChartSpec) -> (String, Sheet) {
    let text = style_color(spec, |s| &s.text_color).unwrap_or(TEXT_COLOR);
    let title = spec
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let title_xml = match title {
        Some(t) => {
            title_xml(
                t,
                1400,
                true,
                style_color(spec, |s| &s.text_color).unwrap_or(TITLE_COLOR),
                false,
            ) + r#"<c:autoTitleDeleted val="0"/>"#
        }
        None => r#"<c:autoTitleDeleted val="1"/>"#.to_string(),
    };
    let legend = if spec.show_legend.unwrap_or(true) {
        let pos = match spec.legend_position.as_deref() {
            Some("top") => "t",
            Some("left") => "l",
            Some("right") => "r",
            _ => "b",
        };
        format!(r#"<c:legend><c:legendPos val="{pos}"/><c:overlay val="0"/></c:legend>"#)
    } else {
        String::new()
    };
    let transparent = format!("<c:spPr><a:noFill/>{NO_LINE}</c:spPr>");
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<c:chartSpace xmlns:c="{NS_CHART}" xmlns:a="{}" xmlns:r="{}"><c:date1904 val="0"/><c:lang val="ja-JP"/><c:roundedCorners val="0"/><c:chart>{title_xml}<c:plotArea><c:layout/>{}{transparent}</c:plotArea>{legend}<c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart>{transparent}{}<c:externalData r:id="rId1"><c:autoUpdate val="0"/></c:externalData></c:chartSpace>"#,
        super::NS_DRAWINGML,
        super::NS_DOC_RELS,
        plot_area(spec),
        tx_pr(text, 1000),
    );
    let sheet = match spec.chart_type {
        ChartType::Scatter => xy_sheet(spec, 2),
        ChartType::Bubble => xy_sheet(spec, 3),
        _ => category_sheet(spec),
    };
    (xml, sheet)
}

fn cx_points<T: ToString>(values: &[T]) -> String {
    values
        .iter()
        .enumerate()
        .map(|(i, v)| format!(r#"<cx:pt idx="{i}">{}</cx:pt>"#, escape(v.to_string())))
        .collect()
}

/// `cx:strDim` over `levels` (top level first) stored in columns `start..`.
fn cx_str_dim(levels: &[&[String]], start: usize) -> String {
    let n = levels[0].len();
    let range = format!(
        "Sheet1!${}$2:${}${}",
        col_letter(start),
        col_letter(start + levels.len() - 1),
        n + 1
    );
    let lvls: String = levels
        .iter()
        .rev()
        .map(|l| format!(r#"<cx:lvl ptCount="{}">{}</cx:lvl>"#, l.len(), cx_points(l)))
        .collect();
    format!(r#"<cx:strDim type="cat"><cx:f>{range}</cx:f>{lvls}</cx:strDim>"#)
}

fn cx_num_dim(values: &[f64], dim: &str, col: usize) -> String {
    format!(
        r#"<cx:numDim type="{dim}"><cx:f>{}</cx:f><cx:lvl ptCount="{}" formatCode="General">{}</cx:lvl></cx:numDim>"#,
        col_range(col, values.len()),
        values.len(),
        cx_points(values)
    )
}

fn cx_series(layout: &str, uid: usize, name_ref: &str, name: &str, body: &str) -> String {
    format!(
        r#"<cx:series layoutId="{layout}" uniqueId="{{00000000-0000-4000-8000-{uid:012}}}"><cx:tx><cx:txData><cx:f>{name_ref}</cx:f><cx:v>{}</cx:v></cx:txData></cx:tx>{body}</cx:series>"#,
        escape(name)
    )
}

const CX_VALUE_LABELS: &str =
    r#"<cx:visibility seriesName="0" categoryName="0" value="1"/></cx:dataLabels>"#;

/// ChartEx (`cx:chartSpace`) XML and its sheet, after ppt-master's `chartex.py`.
fn chartex_xml(spec: &ChartSpec) -> (String, Sheet) {
    use ChartType::*;
    let t = spec.chart_type;
    let name = spec
        .title
        .as_deref()
        .or(spec.name.as_deref())
        .unwrap_or("Series");
    let (data, series, axes, sheet): (String, String, &str, Sheet) = match t {
        Treemap | Sunburst => {
            let levels: Vec<&[String]> = spec.levels.iter().map(Vec::as_slice).collect();
            let mut sheet: Sheet = vec![
                (1..=levels.len())
                    .map(|i| Cell::S(format!("Level {i}")))
                    .chain([Cell::S(name.to_string())])
                    .collect(),
            ];
            for (r, v) in spec.values.iter().enumerate() {
                sheet.push(
                    levels
                        .iter()
                        .map(|l| Cell::S(l[r].clone()))
                        .chain([Cell::N(*v)])
                        .collect(),
                );
            }
            let body = if t == Treemap {
                r#"<cx:dataLabels pos="inEnd"><cx:visibility seriesName="0" categoryName="1" value="1"/></cx:dataLabels><cx:dataId val="0"/><cx:layoutPr><cx:parentLabelLayout val="overlapping"/></cx:layoutPr>"#
            } else {
                r#"<cx:dataLabels pos="ctr"><cx:visibility seriesName="0" categoryName="1" value="1"/></cx:dataLabels><cx:dataId val="0"/>"#
            };
            let value_col = col_letter(levels.len());
            (
                format!(
                    r#"<cx:data id="0">{}{}</cx:data>"#,
                    cx_str_dim(&levels, 0),
                    cx_num_dim(&spec.values, "size", levels.len())
                ),
                cx_series(
                    if t == Treemap { "treemap" } else { "sunburst" },
                    1,
                    &format!("Sheet1!${value_col}$1"),
                    name,
                    body,
                ),
                "",
                sheet,
            )
        }
        Histogram => (
            format!(
                r#"<cx:data id="0">{}</cx:data>"#,
                cx_num_dim(&spec.values, "val", 0)
            ),
            cx_series(
                "clusteredColumn",
                1,
                "Sheet1!$A$1",
                name,
                r#"<cx:dataId val="0"/><cx:layoutPr><cx:binning intervalClosed="r"/></cx:layoutPr>"#,
            ),
            r#"<cx:axis id="0"><cx:catScaling gapWidth="0"/><cx:tickLabels/></cx:axis><cx:axis id="1"><cx:valScaling/><cx:majorGridlines/><cx:tickLabels/></cx:axis>"#,
            std::iter::once(vec![Cell::S(name.to_string())])
                .chain(spec.values.iter().map(|v| vec![Cell::N(*v)]))
                .collect(),
        ),
        Pareto | Waterfall | Funnel => {
            let cat_levels = [spec.categories.as_slice()];
            let data = format!(
                r#"<cx:data id="0">{}{}</cx:data>"#,
                cx_str_dim(&cat_levels, 0),
                cx_num_dim(&spec.values, "val", 1)
            );
            let sheet =
                std::iter::once(vec![Cell::S("Category".into()), Cell::S(name.to_string())])
                    .chain(
                        spec.categories
                            .iter()
                            .zip(&spec.values)
                            .map(|(c, v)| vec![Cell::S(c.clone()), Cell::N(*v)]),
                    )
                    .collect();
            let (series, axes) = match t {
                Pareto => (
                    cx_series(
                        "clusteredColumn",
                        1,
                        "Sheet1!$B$1",
                        name,
                        r#"<cx:dataId val="0"/><cx:layoutPr><cx:aggregation/></cx:layoutPr><cx:axisId>1</cx:axisId>"#,
                    ) + r#"<cx:series layoutId="paretoLine" ownerIdx="0" uniqueId="{00000000-0000-4000-8000-000000000002}"><cx:axisId>2</cx:axisId></cx:series>"#,
                    r#"<cx:axis id="0"><cx:catScaling gapWidth="0"/><cx:tickLabels/></cx:axis><cx:axis id="1"><cx:valScaling/><cx:majorGridlines/><cx:tickLabels/></cx:axis><cx:axis id="2"><cx:valScaling max="1" min="0"/><cx:units unit="percentage"/><cx:tickLabels/></cx:axis>"#,
                ),
                Waterfall => {
                    let subtotals: String = spec
                        .subtotals
                        .iter()
                        .map(|i| format!(r#"<cx:idx val="{i}"/>"#))
                        .collect();
                    let subtotals = if subtotals.is_empty() {
                        String::new()
                    } else {
                        format!("<cx:subtotals>{subtotals}</cx:subtotals>")
                    };
                    (
                        cx_series(
                            "waterfall",
                            1,
                            "Sheet1!$B$1",
                            name,
                            &format!(
                                r#"<cx:dataLabels pos="outEnd">{CX_VALUE_LABELS}<cx:dataId val="0"/><cx:layoutPr>{subtotals}</cx:layoutPr>"#
                            ),
                        ),
                        r#"<cx:axis id="0"><cx:catScaling gapWidth="0.5"/><cx:tickLabels/></cx:axis><cx:axis id="1"><cx:valScaling/><cx:majorGridlines/><cx:tickLabels/></cx:axis>"#,
                    )
                }
                _ => (
                    cx_series(
                        "funnel",
                        1,
                        "Sheet1!$B$1",
                        name,
                        &format!(r#"<cx:dataLabels>{CX_VALUE_LABELS}<cx:dataId val="0"/>"#),
                    ),
                    r#"<cx:axis id="1"><cx:catScaling gapWidth="0.06"/><cx:tickLabels/></cx:axis>"#,
                ),
            };
            (data, series, axes, sheet)
        }
        _ => {
            // Box & whisker: per series a category column and a value column.
            let rows = spec
                .series
                .iter()
                .map(|s| s.values.len())
                .max()
                .unwrap_or(0);
            let mut sheet = vec![vec![Cell::E; 2 * spec.series.len()]; rows + 1];
            let (mut data, mut series) = (String::new(), String::new());
            for (i, s) in spec.series.iter().enumerate() {
                let values: Vec<f64> = s.values.iter().flatten().copied().collect();
                let cats: Vec<String> = if s.categories.is_empty() {
                    vec![s.name.clone(); values.len()]
                } else {
                    s.categories.clone()
                };
                sheet[0][2 * i] = Cell::S(format!("{} Category", s.name));
                sheet[0][2 * i + 1] = Cell::S(s.name.clone());
                for (r, (c, v)) in cats.iter().zip(&values).enumerate() {
                    sheet[r + 1][2 * i] = Cell::S(c.clone());
                    sheet[r + 1][2 * i + 1] = Cell::N(*v);
                }
                let _ = write!(
                    data,
                    r#"<cx:data id="{i}">{}{}</cx:data>"#,
                    cx_str_dim(&[cats.as_slice()], 2 * i),
                    cx_num_dim(&values, "val", 2 * i + 1)
                );
                series += &cx_series(
                    "boxWhisker",
                    i + 1,
                    &format!("Sheet1!${}$1", col_letter(2 * i + 1)),
                    &s.name,
                    &format!(
                        r#"<cx:dataId val="{i}"/><cx:layoutPr><cx:visibility meanMarker="1" outliers="1"/><cx:statistics quartileMethod="exclusive"/></cx:layoutPr>"#
                    ),
                );
            }
            (
                data,
                series,
                r#"<cx:axis id="0"><cx:catScaling gapWidth="1"/><cx:tickLabels/></cx:axis><cx:axis id="1"><cx:valScaling/><cx:majorGridlines/><cx:tickLabels/></cx:axis>"#,
                sheet,
            )
        }
    };
    let title = spec
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| {
            format!(
                r#"<cx:title pos="t" align="ctr" overlay="0"><cx:tx><cx:txData><cx:v>{}</cx:v></cx:txData></cx:tx></cx:title>"#,
                escape(t)
            )
        })
        .unwrap_or_default();
    let legend = if spec.show_legend == Some(true) {
        let pos = match spec.legend_position.as_deref() {
            Some("top") => "t",
            Some("left") => "l",
            Some("right") => "r",
            _ => "b",
        };
        format!(r#"<cx:legend pos="{pos}" align="ctr" overlay="0"/>"#)
    } else {
        String::new()
    };
    let text = style_color(spec, |s| &s.text_color).unwrap_or(TEXT_COLOR);
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cx:chartSpace xmlns:a="{}" xmlns:r="{}" xmlns:cx="{NS_CHARTEX}"><cx:chartData><cx:externalData r:id="rId1"/>{data}</cx:chartData><cx:chart>{title}<cx:plotArea><cx:plotAreaRegion>{series}</cx:plotAreaRegion>{axes}</cx:plotArea>{legend}</cx:chart><cx:spPr><a:noFill/>{NO_LINE}</cx:spPr><cx:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr>{}</a:defRPr></a:pPr><a:endParaRPr lang="ja-JP"/></a:p></cx:txPr></cx:chartSpace>"#,
        super::NS_DRAWINGML,
        super::NS_DOC_RELS,
        solid(text)
    );
    (xml, sheet)
}

fn chartex_colors_xml(spec: &ChartSpec) -> String {
    let colors: String = palette(spec)
        .iter()
        .map(|c| format!(r#"<a:srgbClr val="{c}"/>"#))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cs:colorStyle xmlns:cs="http://schemas.microsoft.com/office/drawing/2012/chartStyle" xmlns:a="{}" meth="cycle" id="10">{colors}</cs:colorStyle>"#,
        super::NS_DRAWINGML
    )
}

fn build_minimal_xlsx(sheet: &Sheet) -> Result<Vec<u8>> {
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#;
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    let workbook = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="{NS_SPREADSHEETML}" xmlns:r="{}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        super::NS_DOC_RELS
    );
    let workbook_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL_WORKSHEET}" Target="worksheets/sheet1.xml"/></Relationships>"#
    );
    let sheet_xml = sheet1_xml(sheet);

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (path, bytes) in [
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", workbook_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet_xml.as_bytes()),
    ] {
        zip.start_file(path, options)
            .with_context(|| format!("failed to start xlsx entry {path}"))?;
        zip.write_all(bytes)
            .with_context(|| format!("failed to write xlsx entry {path}"))?;
    }
    let cursor = zip
        .finish()
        .context("failed to finalize embedded xlsx archive")?;
    Ok(cursor.into_inner())
}

fn sheet1_xml(sheet: &Sheet) -> String {
    let mut out = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="{NS_SPREADSHEETML}"><sheetData>"#
    );
    for (r, row) in sheet.iter().enumerate() {
        let _ = write!(out, r#"<row r="{}">"#, r + 1);
        for (c, cell) in row.iter().enumerate() {
            let at = format!("{}{}", col_letter(c), r + 1);
            match cell {
                Cell::S(s) => {
                    let _ = write!(
                        out,
                        r#"<c r="{at}" t="inlineStr"><is><t>{}</t></is></c>"#,
                        escape(s.as_str())
                    );
                }
                Cell::N(v) => {
                    let _ = write!(out, r#"<c r="{at}"><v>{}</v></c>"#, num(*v));
                }
                Cell::E => {}
            }
        }
        out.push_str("</row>");
    }
    out + "</sheetData></worksheet>"
}
