use std::str::FromStr;

use roxmltree::Node;
use serde::{Deserialize, Serialize};
use svgtypes::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChartType {
    Column,
    Bar,
    Line,
    Area,
    Pie,
    Doughnut,
    PieOfPie,
    BarOfPie,
    Radar,
    RadarMarkers,
    RadarFilled,
    Scatter,
    Bubble,
    Combo,
    Stock,
    Treemap,
    Sunburst,
    Histogram,
    Pareto,
    BoxWhisker,
    Waterfall,
    Funnel,
}

impl ChartType {
    /// Office 2016 chart families written as `cx:chartSpace` (ChartEx) parts.
    pub fn is_chartex(self) -> bool {
        use ChartType::*;
        matches!(
            self,
            Treemap | Sunburst | Histogram | Pareto | BoxWhisker | Waterfall | Funnel
        )
    }

    fn is_pie_family(self) -> bool {
        use ChartType::*;
        matches!(self, Pie | Doughnut | PieOfPie | BarOfPie)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChartBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChartSeries {
    #[serde(default)]
    pub name: String,
    /// Category values; `null` leaves a gap.
    #[serde(default)]
    pub values: Vec<Option<f64>>,
    #[serde(default)]
    pub color: Option<String>,
    /// Per-point colors (`null` keeps the series color).
    #[serde(default)]
    pub point_colors: Vec<Option<String>>,
    /// Combo only: `column` / `line` / `area`.
    #[serde(default, rename = "type")]
    pub series_type: Option<ChartType>,
    /// Combo only: `"secondary"` plots against a right-hand value axis.
    #[serde(default)]
    pub axis: Option<String>,
    /// Area fill opacity `0..1`.
    #[serde(default)]
    pub fill_opacity: Option<f64>,
    /// Scatter / bubble coordinates and bubble sizes.
    #[serde(default)]
    pub x: Vec<f64>,
    #[serde(default)]
    pub y: Vec<f64>,
    #[serde(default)]
    pub size: Vec<f64>,
    /// Box & whisker: optional category per value.
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChartAxis {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub minimum: Option<f64>,
    #[serde(default)]
    pub maximum: Option<f64>,
    #[serde(default)]
    pub major_unit: Option<f64>,
    #[serde(default)]
    pub number_format: Option<String>,
    #[serde(default)]
    pub reverse: bool,
    #[serde(default)]
    pub visible: Option<bool>,
    #[serde(default)]
    pub major_gridlines: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChartAxes {
    #[serde(default)]
    pub category: Option<ChartAxis>,
    #[serde(default)]
    pub value: Option<ChartAxis>,
    #[serde(default)]
    pub secondary_value: Option<ChartAxis>,
    /// Scatter / bubble horizontal and vertical value axes.
    #[serde(default)]
    pub x: Option<ChartAxis>,
    #[serde(default)]
    pub y: Option<ChartAxis>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum DataLabels {
    On(bool),
    Detailed {
        #[serde(default)]
        position: Option<String>,
        #[serde(default)]
        number_format: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChartStyle {
    /// Series (or pie slice / ChartEx tile) palette, in order.
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default)]
    pub text_color: Option<String>,
    #[serde(default)]
    pub axis_color: Option<String>,
    #[serde(default)]
    pub grid_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChartSpec {
    #[serde(rename = "type")]
    pub chart_type: ChartType,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub series: Vec<ChartSeries>,
    #[serde(default)]
    pub bounds: Option<ChartBounds>,
    /// `clustered` / `stacked` / `percentStacked` (column, bar); `standard` /
    /// `stacked` / `percentStacked` (line, area).
    #[serde(default)]
    pub grouping: Option<String>,
    #[serde(default)]
    pub gap_width: Option<u32>,
    #[serde(default)]
    pub overlap: Option<i32>,
    /// Doughnut hole, percent `10..=90`.
    #[serde(default)]
    pub hole_size: Option<u32>,
    /// Line: `lineMarker` (default) or `line`.
    #[serde(default)]
    pub line_style: Option<String>,
    /// Scatter: `marker` (default) / `lineMarker` / `line` / `smoothMarker` / `smooth`.
    #[serde(default)]
    pub scatter_style: Option<String>,
    #[serde(default)]
    pub data_labels: Option<DataLabels>,
    #[serde(default)]
    pub axes: Option<ChartAxes>,
    #[serde(default)]
    pub show_legend: Option<bool>,
    /// `bottom` (default) / `top` / `left` / `right`.
    #[serde(default)]
    pub legend_position: Option<String>,
    #[serde(default)]
    pub style: Option<ChartStyle>,
    /// ChartEx data: histogram / pareto / waterfall / funnel / treemap / sunburst values.
    #[serde(default)]
    pub values: Vec<f64>,
    /// Treemap / sunburst: `levels[level][point]`, top level first.
    #[serde(default)]
    pub levels: Vec<Vec<String>>,
    /// Waterfall: indices drawn as totals.
    #[serde(default)]
    pub subtotals: Vec<usize>,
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

    validate_spec(&mut spec)?;

    let bounds = resolve_chart_bounds(node, spec.bounds)?;
    spec.bounds = Some(bounds);
    Ok((spec, bounds))
}

fn color(raw: &str, what: &str) -> Result<String, String> {
    normalize_hex_color(raw).ok_or_else(|| format!("{what} has invalid color {raw:?}"))
}

fn one_of(value: Option<&str>, allowed: &[&str], what: &str) -> Result<(), String> {
    match value {
        Some(v) if !allowed.contains(&v) => Err(format!("{what} must be one of {allowed:?}")),
        _ => Ok(()),
    }
}

fn finite(values: &[f64], what: &str) -> Result<(), String> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(format!("{what} contains a non-finite value"))
    }
}

/// Data-label positions PowerPoint accepts per plot, keyed by the payload names.
fn label_positions(chart_type: ChartType, grouping: Option<&str>) -> &'static [&'static str] {
    match chart_type {
        ChartType::Column | ChartType::Bar if matches!(grouping, None | Some("clustered")) => {
            &["outside_end", "inside_end", "inside_base", "center"]
        }
        ChartType::Column | ChartType::Bar => &["inside_end", "inside_base", "center"],
        ChartType::Line => &["above", "below", "center", "left", "right"],
        _ => &[],
    }
}

/// Checks the payload shape for its chart type and normalizes every color to `RRGGBB`.
fn validate_spec(spec: &mut ChartSpec) -> Result<(), String> {
    use ChartType::*;
    let t = spec.chart_type;

    if let Some(style) = spec.style.as_mut() {
        for c in style.colors.iter_mut() {
            *c = color(c, "style.colors")?;
        }
        for (name, slot) in [
            ("text_color", &mut style.text_color),
            ("axis_color", &mut style.axis_color),
            ("grid_color", &mut style.grid_color),
        ] {
            if let Some(c) = slot.as_mut() {
                *c = color(c, &format!("style.{name}"))?;
            }
        }
    }
    one_of(
        spec.legend_position.as_deref(),
        &["bottom", "top", "left", "right"],
        "legend_position",
    )?;
    if spec.hole_size.is_some_and(|h| !(10..=90).contains(&h)) {
        return Err("hole_size must be 10..=90".into());
    }
    if spec.gap_width.is_some_and(|g| g > 500) {
        return Err("gap_width must be 0..=500".into());
    }
    if spec.overlap.is_some_and(|o| !(-100..=100).contains(&o)) {
        return Err("overlap must be -100..=100".into());
    }
    one_of(
        spec.line_style.as_deref(),
        &["line", "lineMarker"],
        "line_style",
    )?;
    one_of(
        spec.scatter_style.as_deref(),
        &["marker", "lineMarker", "line", "smoothMarker", "smooth"],
        "scatter_style",
    )?;
    let grouping = spec.grouping.as_deref();
    match t {
        Column | Bar => one_of(
            grouping,
            &["clustered", "stacked", "percentStacked"],
            "grouping",
        )?,
        Line | Area => one_of(
            grouping,
            &["standard", "stacked", "percentStacked"],
            "grouping",
        )?,
        _ if grouping.is_some() => return Err(format!("grouping is not supported on {t:?}")),
        _ => {}
    }
    if let Some(axes) = &spec.axes {
        for axis in [
            &axes.category,
            &axes.value,
            &axes.secondary_value,
            &axes.x,
            &axes.y,
        ]
        .into_iter()
        .flatten()
        {
            let bounds = [axis.minimum, axis.maximum, axis.major_unit];
            finite(&bounds.into_iter().flatten().collect::<Vec<_>>(), "axes")?;
            if axis.major_unit.is_some_and(|u| u <= 0.0) {
                return Err("axes major_unit must be positive".into());
            }
        }
    }
    if let Some(DataLabels::Detailed { position, .. }) = &spec.data_labels {
        let plots: Vec<ChartType> = if t == Combo {
            spec.series.iter().filter_map(|s| s.series_type).collect()
        } else {
            vec![t]
        };
        for plot in plots {
            if !matches!(plot, Column | Bar | Line | Area) {
                return Err(format!("data_labels are not supported on {t:?}"));
            }
            one_of(
                position.as_deref(),
                label_positions(plot, grouping),
                &format!("data_labels.position for {plot:?}"),
            )?;
        }
    } else if spec.data_labels == Some(DataLabels::On(true))
        && !matches!(t, Column | Bar | Line | Area | Combo)
    {
        return Err(format!("data_labels are not supported on {t:?}"));
    }

    for (idx, series) in spec.series.iter_mut().enumerate() {
        let what = format!("series[{idx}] ({:?})", series.name);
        if let Some(c) = series.color.as_mut() {
            *c = color(c, &what)?;
        }
        for c in series.point_colors.iter_mut().flatten() {
            *c = color(c, &what)?;
        }
        finite(
            &series.values.iter().flatten().copied().collect::<Vec<_>>(),
            &what,
        )?;
        finite(&series.x, &what)?;
        finite(&series.y, &what)?;
        finite(&series.size, &what)?;
        if series
            .fill_opacity
            .is_some_and(|o| !(0.0..=1.0).contains(&o))
        {
            return Err(format!("{what} fill_opacity must be 0..=1"));
        }
        if t == Combo {
            if !matches!(series.series_type, Some(Column | Line | Area)) {
                return Err(format!(
                    "{what} needs type column, line or area in a combo chart"
                ));
            }
            one_of(
                series.axis.as_deref(),
                &["primary", "secondary"],
                &format!("{what} axis"),
            )?;
        } else if series.series_type.is_some() || series.axis.is_some() {
            return Err(format!(
                "{what}: type/axis are only allowed in combo charts"
            ));
        }
    }

    let n_series = spec.series.len();
    match t {
        Scatter | Bubble => {
            if n_series == 0 {
                return Err("chart series must not be empty".into());
            }
            for (idx, s) in spec.series.iter().enumerate() {
                let sizes_ok = if t == Bubble {
                    s.size.len() == s.x.len()
                } else {
                    s.size.is_empty()
                };
                if s.x.is_empty() || s.x.len() != s.y.len() || !sizes_ok {
                    return Err(format!(
                        "series[{idx}] needs equally long non-empty x and y{}",
                        if t == Bubble { " and size" } else { "" }
                    ));
                }
            }
        }
        Histogram => {
            if spec.values.is_empty() {
                return Err("histogram needs non-empty values".into());
            }
        }
        Pareto | Waterfall | Funnel => {
            if spec.values.is_empty() || spec.values.len() != spec.categories.len() {
                return Err(format!(
                    "{t:?} needs equally long non-empty categories and values"
                ));
            }
            if spec.subtotals.iter().any(|&i| i >= spec.values.len()) {
                return Err("subtotals index is out of range".into());
            }
        }
        Treemap | Sunburst => {
            if spec.values.is_empty()
                || spec.levels.is_empty()
                || spec.levels.iter().any(|l| l.len() != spec.values.len())
            {
                return Err(format!(
                    "{t:?} needs values and levels[level][point] of the same length"
                ));
            }
        }
        BoxWhisker => {
            if n_series == 0 {
                return Err("chart series must not be empty".into());
            }
            for (idx, s) in spec.series.iter().enumerate() {
                if s.values.is_empty() || s.values.iter().any(Option::is_none) {
                    return Err(format!("series[{idx}] needs non-empty numeric values"));
                }
                if !s.categories.is_empty() && s.categories.len() != s.values.len() {
                    return Err(format!("series[{idx}] categories must match values"));
                }
            }
        }
        _ => {
            if spec.categories.is_empty() {
                return Err("chart categories must not be empty".into());
            }
            if n_series == 0 {
                return Err("chart series must not be empty".into());
            }
            if t.is_pie_family() && n_series != 1 {
                return Err(format!("{t:?} chart requires exactly 1 series"));
            }
            if t == Stock && n_series != 4 {
                return Err("stock chart requires 4 series: open, high, low, close".into());
            }
            for (idx, s) in spec.series.iter().enumerate() {
                if s.values.len() != spec.categories.len() {
                    return Err(format!(
                        "series[{idx}] ({:?}) has {} values but {} categories",
                        s.name,
                        s.values.len(),
                        spec.categories.len()
                    ));
                }
                if s.values.iter().all(Option::is_none) {
                    return Err(format!("series[{idx}] needs at least one number"));
                }
                if !s.point_colors.is_empty() && s.point_colors.len() != s.values.len() {
                    return Err(format!("series[{idx}] point_colors must match values"));
                }
            }
        }
    }
    Ok(())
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

    fn check(json: &str) -> Result<ChartSpec, String> {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><g data-pptx-replace-with="chart" data-x="0" data-y="0" data-width="10" data-height="10"><metadata type="application/json">{json}</metadata></g></svg>"#
        );
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let g = doc
            .descendants()
            .find(|n| is_chart_marker_group(*n))
            .unwrap();
        parse_and_validate_chart_group(g).map(|(spec, _)| spec)
    }

    #[test]
    fn validates_payload_shape_per_chart_type() {
        let ok = [
            r#"{"type":"area","grouping":"percentStacked","categories":["a"],"series":[{"name":"s","values":[1],"fill_opacity":0.5}]}"#,
            r#"{"type":"bubble","series":[{"name":"s","x":[1],"y":[2],"size":[3]}]}"#,
            r#"{"type":"stock","categories":["d"],"series":[{"values":[1]},{"values":[2]},{"values":[0]},{"values":[1]}]}"#,
            r#"{"type":"treemap","levels":[["A","B"]],"values":[1,2]}"#,
            r#"{"type":"boxWhisker","series":[{"name":"s","values":[1,2,3]}]}"#,
            r#"{"type":"column","categories":["a"],"series":[{"values":[1]}],"data_labels":{"position":"outside_end","number_format":"0.0"}}"#,
        ];
        for json in ok {
            check(json).unwrap_or_else(|e| panic!("{json}: {e}"));
        }
        let spec = check(r#"{"type":"pie","categories":["a"],"series":[{"values":[1]}],"style":{"colors":["red"]}}"#).unwrap();
        assert_eq!(spec.style.unwrap().colors, ["FF0000"]);

        let bad = [
            r#"{"type":"column","categories":["a"],"series":[{"values":[1]}],"colour":"red"}"#,
            r#"{"type":"column","grouping":"standard","categories":["a"],"series":[{"values":[1]}]}"#,
            r#"{"type":"column","grouping":"stacked","categories":["a"],"series":[{"values":[1]}],"data_labels":{"position":"outside_end"}}"#,
            r#"{"type":"pie","categories":["a"],"series":[{"values":[1]}],"data_labels":true}"#,
            r#"{"type":"line","categories":["a"],"series":[{"values":[null]}]}"#,
            r#"{"type":"combo","categories":["a"],"series":[{"type":"pie","values":[1]}]}"#,
            r#"{"type":"line","categories":["a"],"series":[{"axis":"secondary","values":[1]}]}"#,
            r#"{"type":"bubble","series":[{"x":[1],"y":[2]}]}"#,
            r#"{"type":"stock","categories":["d"],"series":[{"values":[1]}]}"#,
            r#"{"type":"sunburst","levels":[["A"]],"values":[1,2]}"#,
            r#"{"type":"waterfall","categories":["a"],"values":[1],"subtotals":[1]}"#,
            r#"{"type":"column","categories":["a"],"series":[{"values":[1]}],"data_labels":{"show_value":false}}"#,
            r#"{"type":"doughnut","hole_size":95,"categories":["a"],"series":[{"values":[1]}]}"#,
        ];
        for json in bad {
            assert!(check(json).is_err(), "accepted {json}");
        }
    }
}
