use std::collections::HashMap;
use std::f64::consts::PI;
use std::io::Cursor;
use std::path::Path;
use std::str::FromStr;

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use quick_xml::Writer;
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use roxmltree::{Document, Node};
use svgtypes::{
    Color, PathParser, PathSegment, PointsParser, TransformListParser, TransformListToken,
};

use super::chart::{EmbeddedChart, NS_CHART, NS_CHARTEX, build_chart_assets};
use super::{
    NS_DOC_RELS, NS_DRAWINGML, NS_PRESENTATIONML, SLIDE_HEIGHT_16_9_EMU, SLIDE_WIDTH_16_9_EMU,
};
use crate::svg::effect::{Effect, EffectKind, parse_filter};
use crate::svg::math::NS_MATH;
use crate::svg::stroke::{
    Dash, LineEnd, collect_line_ends, local_url_id, parse_dasharray, parse_miterlimit,
};

const NS_MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const NS_A14: &str = "http://schemas.microsoft.com/office/drawing/2010/main";

/// Image binary extracted from an SVG `<image>` element to embed under `ppt/media/`.
#[derive(Debug, Clone)]
pub struct EmbeddedImage {
    pub rel_id: String,
    pub media_name: String,
    pub extension: &'static str,
    pub content_type: &'static str,
    pub bytes: Vec<u8>,
}

/// External hyperlink extracted from an SVG `<a href="...">` element for `slideN.xml.rels`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalHyperlink {
    pub rel_id: String,
    pub target_url: String,
}

/// Output of converting a single SVG slide into PresentationML XML plus embedded media.
#[derive(Debug, Clone)]
pub struct ConvertedSlide {
    pub xml: Vec<u8>,
    pub images: Vec<EmbeddedImage>,
    pub hyperlinks: Vec<ExternalHyperlink>,
    pub charts: Vec<EmbeddedChart>,
}

#[derive(Debug, Clone)]
struct GradientStop {
    offset: f64,
    color: Rgba,
}

#[derive(Debug, Clone)]
enum GradientDef {
    Linear {
        angle_60000th_deg: i64,
        stops: Vec<GradientStop>,
    },
    Radial {
        stops: Vec<GradientStop>,
        /// Focal point in the bounding box (0..1), from `fx`/`fy` or `cx`/`cy`.
        focus: (f64, f64),
    },
}

/// `<pattern data-pptx-pattern="preset">`: a DrawingML preset pattern fill, or with
/// `data-pptx-text-image-fill` a picture fill for text.
#[derive(Debug, Clone)]
enum PatternDef {
    Preset { prst: String, fg: Rgba, bg: Rgba },
    TextImage { href: String, tile: bool },
}

#[derive(Debug, Clone, Copy)]
struct ViewBox {
    min_x: f64,
    min_y: f64,
    width: f64,
    height: f64,
}

impl ViewBox {
    fn default_16_9() -> Self {
        Self {
            min_x: 0.0,
            min_y: 0.0,
            width: 1280.0,
            height: 720.0,
        }
    }

    fn scale_x(self) -> f64 {
        SLIDE_WIDTH_16_9_EMU as f64 / self.width
    }

    fn scale_y(self) -> f64 {
        SLIDE_HEIGHT_16_9_EMU as f64 / self.height
    }

    fn to_emu_x(self, x: f64) -> i64 {
        ((x - self.min_x) * self.scale_x()).round() as i64
    }

    fn to_emu_y(self, y: f64) -> i64 {
        ((y - self.min_y) * self.scale_y()).round() as i64
    }

    fn to_emu_w(self, w: f64) -> i64 {
        (w * self.scale_x()).round().max(0.0) as i64
    }

    fn to_emu_h(self, h: f64) -> i64 {
        (h * self.scale_y()).round().max(0.0) as i64
    }
}

#[derive(Debug, Clone, Copy)]
struct Affine2D {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Affine2D {
    fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    fn multiply(self, rhs: Self) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            e: self.a * rhs.e + self.c * rhs.f + self.e,
            f: self.b * rhs.e + self.d * rhs.f + self.f,
        }
    }

    fn apply(self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    fn is_axis_aligned_positive_scale(self) -> bool {
        self.b.abs() < 1e-6 && self.c.abs() < 1e-6 && self.a > 0.0 && self.d > 0.0
    }

    fn avg_scale(self) -> f64 {
        let sx = (self.a * self.a + self.b * self.b).sqrt();
        let sy = (self.c * self.c + self.d * self.d).sqrt();
        (sx + sy) * 0.5
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rgba {
    r: u8,
    g: u8,
    b: u8,
    a: f64,
}

impl Rgba {
    fn black() -> Self {
        Self {
            r: 0,
            g: 0,
            b: 0,
            a: 1.0,
        }
    }

    fn hex_rgb(self) -> String {
        format!("{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Paint {
    None,
    Solid(Rgba),
    Gradient(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextAnchor {
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone)]
struct StyleState {
    fill: Paint,
    fill_opacity: f64,
    stroke: Paint,
    stroke_width: f64,
    stroke_opacity: f64,
    stroke_dasharray: Option<String>,
    stroke_linecap: Option<String>,
    stroke_linejoin: Option<String>,
    stroke_miterlimit: Option<String>,
    /// `marker-start` / `marker-end` ids; set only by the element's own attributes.
    marker_start: Option<String>,
    marker_end: Option<String>,
    /// Native shadow/glow from the element's own `filter` (not inherited).
    effect: Option<Effect>,
    opacity: f64,
    font_family: String,
    font_size: f64,
    bold: bool,
    italic: bool,
    text_anchor: TextAnchor,
    /// `letter-spacing` in SVG px.
    letter_spacing: f64,
    underline: bool,
    strike: bool,
    /// `baseline-shift` super/sub as DrawingML `baseline` (1/1000 %).
    baseline: i32,
    preserve_space: bool,
    /// Inline `<a href>` relationship id of a text run.
    link: Option<String>,
    /// `data-pptx-inline-formula` LaTeX of this run (not inherited).
    inline_formula: Option<String>,
}

impl Default for StyleState {
    fn default() -> Self {
        Self {
            fill: Paint::Solid(Rgba::black()),
            fill_opacity: 1.0,
            stroke: Paint::None,
            stroke_width: 1.0,
            stroke_opacity: 1.0,
            stroke_dasharray: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            stroke_miterlimit: None,
            marker_start: None,
            marker_end: None,
            effect: None,
            opacity: 1.0,
            font_family: "Calibri".to_string(),
            font_size: 16.0,
            bold: false,
            italic: false,
            text_anchor: TextAnchor::Start,
            letter_spacing: 0.0,
            underline: false,
            strike: false,
            baseline: 0,
            preserve_space: false,
            link: None,
            inline_formula: None,
        }
    }
}

/// A solid paint with its alpha scaled by both opacities; `None` for gradients, `none`, or fully transparent.
fn solid_with_opacity(paint: &Paint, paint_opacity: f64, opacity: f64) -> Option<Rgba> {
    let Paint::Solid(color) = paint else {
        return None;
    };
    let mut color = *color;
    color.a = (color.a * paint_opacity * opacity).clamp(0.0, 1.0);
    if color.a <= 0.0 { None } else { Some(color) }
}

impl StyleState {
    fn effective_fill(&self) -> Option<Rgba> {
        solid_with_opacity(&self.fill, self.fill_opacity, self.opacity)
    }

    fn effective_stroke(&self) -> Option<(Rgba, f64)> {
        if self.stroke_width <= 0.0 {
            return None;
        }
        solid_with_opacity(&self.stroke, self.stroke_opacity, self.opacity)
            .map(|color| (color, self.stroke_width))
    }

    fn apply_node(&self, node: Node<'_, '_>) -> Self {
        let mut next = self.clone();
        next.marker_start = None;
        next.marker_end = None;
        next.effect = None;
        next.inline_formula = node
            .attribute("data-pptx-inline-formula")
            .map(str::to_string);

        if let Some(style_attr) = node.attribute("style") {
            for decl in style_attr.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    next.apply_property(k.trim(), v.trim());
                }
            }
        }

        for attr in node.attributes() {
            if attr.name() != "style" {
                next.apply_property(attr.name(), attr.value().trim());
            }
        }

        next
    }

    fn apply_property(&mut self, key: &str, value: &str) {
        if value.is_empty() || value.eq_ignore_ascii_case("inherit") {
            return;
        }

        match key {
            "fill" => {
                if let Some(paint) = parse_paint(value) {
                    self.fill = paint;
                }
            }
            "fill-opacity" => {
                if let Ok(v) = value.parse::<f64>() {
                    self.fill_opacity = v.clamp(0.0, 1.0);
                }
            }
            "stroke" => {
                if let Some(paint) = parse_paint(value) {
                    self.stroke = paint;
                }
            }
            "stroke-width" => {
                if let Some(v) = parse_length(value) {
                    self.stroke_width = v.max(0.0);
                }
            }
            "stroke-opacity" => {
                if let Ok(v) = value.parse::<f64>() {
                    self.stroke_opacity = v.clamp(0.0, 1.0);
                }
            }
            "stroke-dasharray" => {
                if value.eq_ignore_ascii_case("none") {
                    self.stroke_dasharray = None;
                } else {
                    self.stroke_dasharray = Some(value.to_string());
                }
            }
            "stroke-linecap" => self.stroke_linecap = Some(value.to_string()),
            "stroke-linejoin" => self.stroke_linejoin = Some(value.to_string()),
            "stroke-miterlimit" => self.stroke_miterlimit = Some(value.to_string()),
            "marker-start" => self.marker_start = local_url_id(value).map(str::to_string),
            "marker-end" => self.marker_end = local_url_id(value).map(str::to_string),
            "opacity" => {
                if let Ok(v) = value.parse::<f64>() {
                    self.opacity = (self.opacity * v.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                }
            }
            "font-family" => {
                if let Some(primary) = value.split(',').next() {
                    let cleaned = primary.trim().trim_matches(|c| c == '\'' || c == '"');
                    if !cleaned.is_empty() {
                        self.font_family = cleaned.to_string();
                    }
                }
            }
            "font-size" => {
                if let Some(v) = parse_length(value)
                    && v > 0.0
                {
                    self.font_size = v;
                }
            }
            "font-weight" => {
                self.bold = value.eq_ignore_ascii_case("bold")
                    || value.eq_ignore_ascii_case("bolder")
                    || value.parse::<u32>().is_ok_and(|w| w >= 600);
            }
            "font-style" => {
                self.italic =
                    value.eq_ignore_ascii_case("italic") || value.eq_ignore_ascii_case("oblique");
            }
            "letter-spacing" => {
                let v = value.trim();
                let (num, unit) = v
                    .find(|c: char| c.is_ascii_alphabetic())
                    .map_or((v, ""), |i| v.split_at(i));
                if let Ok(n) = num.trim().parse::<f64>() {
                    self.letter_spacing = match unit {
                        "pt" => n / 0.75,
                        "em" => n * self.font_size,
                        _ => n,
                    };
                }
            }
            "text-decoration" => {
                self.underline = value.contains("underline");
                self.strike = value.contains("line-through");
            }
            "baseline-shift" => {
                self.baseline = match value {
                    "super" => 30_000,
                    "sub" => -25_000,
                    _ => 0,
                };
            }
            "xml:space" | "space" => self.preserve_space = value == "preserve",
            "text-anchor" => {
                self.text_anchor = match value {
                    "middle" => TextAnchor::Middle,
                    "end" => TextAnchor::End,
                    _ => TextAnchor::Start,
                };
            }
            _ => {}
        }
    }
}

/// Picture geometry: a preset (`rect` when unclipped) or a clip outline.
enum PicGeom {
    Preset(&'static str, Vec<(String, i64)>),
    Custom(Vec<PathCmd>),
}

/// How a clip outline maps to picture geometry (its bounds become the picture frame).
enum ClipKind {
    Preset(&'static str, Vec<(String, i64)>),
    RoundRect(f64),
    Rect,
    Other,
}

/// Cuts closed outlines to the rectangle `(x0, y0, x1, y1)` (Sutherland-Hodgman on flattened
/// curves), returning straight-edged polygons.
fn clip_to_rect(cmds: &[PathCmd], (x0, y0, x1, y1): (f64, f64, f64, f64)) -> Vec<PathCmd> {
    let mut polys: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut cur = (0.0, 0.0);
    for cmd in cmds {
        let poly = polys.last_mut();
        match *cmd {
            PathCmd::MoveTo(x, y) => {
                polys.push(vec![(x, y)]);
                cur = (x, y);
            }
            PathCmd::LineTo(x, y) => {
                if let Some(p) = poly {
                    p.push((x, y));
                }
                cur = (x, y);
            }
            PathCmd::QuadTo(qx, qy, x, y) => {
                if let Some(p) = poly {
                    for i in 1..=16 {
                        let t = f64::from(i) / 16.0;
                        let u = 1.0 - t;
                        p.push((
                            u * u * cur.0 + 2.0 * u * t * qx + t * t * x,
                            u * u * cur.1 + 2.0 * u * t * qy + t * t * y,
                        ));
                    }
                }
                cur = (x, y);
            }
            PathCmd::CubicTo(ax, ay, bx, by, x, y) => {
                if let Some(p) = poly {
                    for i in 1..=16 {
                        let t = f64::from(i) / 16.0;
                        let u = 1.0 - t;
                        let (k0, k1, k2, k3) =
                            (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                        p.push((
                            k0 * cur.0 + k1 * ax + k2 * bx + k3 * x,
                            k0 * cur.1 + k1 * ay + k2 * by + k3 * y,
                        ));
                    }
                }
                cur = (x, y);
            }
            PathCmd::Close => {}
        }
    }
    let edges: [&dyn Fn((f64, f64)) -> f64; 4] =
        [&|p| p.0 - x0, &|p| x1 - p.0, &|p| p.1 - y0, &|p| y1 - p.1];
    let mut out = Vec::new();
    for mut poly in polys {
        for inside in edges {
            let input = std::mem::take(&mut poly);
            for (i, &b) in input.iter().enumerate() {
                let a = input[(i + input.len() - 1) % input.len()];
                let (da, db) = (inside(a), inside(b));
                if (da >= 0.0) != (db >= 0.0) {
                    let t = da / (da - db);
                    poly.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
                }
                if db >= 0.0 {
                    poly.push(b);
                }
            }
        }
        if poly.len() >= 3 {
            out.push(PathCmd::MoveTo(poly[0].0, poly[0].1));
            out.extend(poly[1..].iter().map(|&(x, y)| PathCmd::LineTo(x, y)));
            out.push(PathCmd::Close);
        }
    }
    out
}

/// The single shape of a `<clipPath>` as an outline in slide coordinates, for the image box
/// `(x, y, w, h)` (used by `clipPathUnits="objectBoundingBox"`) under `transform`.
fn clip_outline(
    clip: Node<'_, '_>,
    (x, y, w, h): (f64, f64, f64, f64),
    transform: Affine2D,
) -> Result<(Vec<PathCmd>, ClipKind)> {
    let units = if clip.attribute("clipPathUnits") == Some("objectBoundingBox") {
        Affine2D {
            a: w,
            b: 0.0,
            c: 0.0,
            d: h,
            e: x,
            f: y,
        }
    } else {
        Affine2D::identity()
    };
    let m = transform.multiply(units);
    let aligned = m.is_axis_aligned_positive_scale();
    let num = |n: Node<'_, '_>, a: &str| attr_f64(n, a).unwrap_or(0.0);

    if let Some(prst) = crate::svg::preset::preset_name(clip) {
        let frame = crate::svg::preset::preset_frame(clip).map_err(|e| anyhow::anyhow!(e))?;
        let adj = crate::svg::preset::preset_adjustments(clip).map_err(|e| anyhow::anyhow!(e))?;
        let paths = crate::svg::preset::preview_paths(prst, &adj, frame)
            .ok_or_else(|| anyhow::anyhow!("unknown clip preset {prst:?}"))?;
        let d = paths.first().map(|p| p.d.as_str()).unwrap_or("");
        let static_name = crate::svg::preset::static_name(prst).unwrap_or("rect");
        let kind = if aligned {
            ClipKind::Preset(static_name, adj)
        } else {
            ClipKind::Other
        };
        return Ok((normalize_svg_path(d, m)?, kind));
    }

    let shape = clip
        .children()
        .find(|n| n.is_element())
        .ok_or_else(|| anyhow::anyhow!("<clipPath> has no shape"))?;
    let (d, kind) = match shape.tag_name().name() {
        "circle" | "ellipse" => {
            let (cx, cy) = (num(shape, "cx"), num(shape, "cy"));
            let (rx, ry) = match attr_f64(shape, "r") {
                Some(r) => (r, r),
                None => (num(shape, "rx"), num(shape, "ry")),
            };
            (
                format!(
                    "M {} {cy} A {rx} {ry} 0 1 0 {} {cy} A {rx} {ry} 0 1 0 {} {cy} Z",
                    cx - rx,
                    cx + rx,
                    cx - rx
                ),
                ClipKind::Preset("ellipse", Vec::new()),
            )
        }
        "rect" => {
            let (rx0, ry0, rw, rh) = (
                num(shape, "x"),
                num(shape, "y"),
                num(shape, "width"),
                num(shape, "height"),
            );
            let rx = attr_f64(shape, "rx")
                .or_else(|| attr_f64(shape, "ry"))
                .unwrap_or(0.0)
                .min(rw / 2.0);
            let ry = attr_f64(shape, "ry")
                .or_else(|| attr_f64(shape, "rx"))
                .unwrap_or(0.0)
                .min(rh / 2.0);
            if rx > 0.0 && ry > 0.0 {
                let (x1, y1) = (rx0 + rw, ry0 + rh);
                let d = format!(
                    "M {} {ry0} L {} {ry0} A {rx} {ry} 0 0 1 {x1} {} L {x1} {} A {rx} {ry} 0 0 1 {} {y1} \
                     L {} {y1} A {rx} {ry} 0 0 1 {rx0} {} L {rx0} {} A {rx} {ry} 0 0 1 {} {ry0} Z",
                    rx0 + rx,
                    x1 - rx,
                    ry0 + ry,
                    y1 - ry,
                    x1 - rx,
                    rx0 + rx,
                    y1 - ry,
                    ry0 + ry,
                    rx0 + rx
                );
                // Physical radii must match for an undistorted roundRect.
                let (prx, pry) = (rx * m.a, ry * m.d);
                let kind = if (prx - pry).abs() < 0.01 {
                    ClipKind::RoundRect(prx)
                } else {
                    ClipKind::Other
                };
                (d, kind)
            } else {
                (
                    format!(
                        "M {rx0} {ry0} L {} {ry0} L {} {} L {rx0} {} Z",
                        rx0 + rw,
                        rx0 + rw,
                        ry0 + rh,
                        ry0 + rh
                    ),
                    ClipKind::Rect,
                )
            }
        }
        "polygon" => {
            let pts: Vec<String> = PointsParser::from(shape.attribute("points").unwrap_or(""))
                .map(|(px, py)| format!("{px} {py}"))
                .collect();
            (format!("M {} Z", pts.join(" L ")), ClipKind::Other)
        }
        "path" => (
            shape.attribute("d").unwrap_or("").to_string(),
            ClipKind::Other,
        ),
        other => bail!("<clipPath> child <{other}> has no DrawingML picture geometry"),
    };
    let kind = if aligned { kind } else { ClipKind::Other };
    Ok((normalize_svg_path(&d, m)?, kind))
}

#[derive(Debug, Clone)]
enum PathCmd {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    CubicTo(f64, f64, f64, f64, f64, f64),
    QuadTo(f64, f64, f64, f64),
    Close,
}

struct SlideBuilder<'a, 'b, 'c> {
    writer: Writer<Cursor<Vec<u8>>>,
    view_box: ViewBox,
    next_shape_id: u32,
    slide_index: usize,
    gradients: HashMap<String, GradientDef>,
    patterns: HashMap<String, PatternDef>,
    line_ends: HashMap<String, LineEnd>,
    images: Vec<EmbeddedImage>,
    hyperlinks: Vec<ExternalHyperlink>,
    charts: Vec<EmbeddedChart>,
    native_charts: bool,
    next_chart_index: &'c mut usize,
    active_link_rid: Option<String>,
    id_map: HashMap<String, Node<'b, 'b>>,
    use_stack: Vec<String>,
    allowed_base_dir: Option<&'a Path>,
    /// Writing the math `mc:Choice` of a text box (else its plain-text fallback).
    math_choice: bool,
}

/// Converts a validated SVG slide document into PresentationML XML and embedded media assets.
/// Only `data:` URI images are allowed unless `allowed_base_dir` is set, in which case local
/// `<image>` files strictly inside it are embedded too. `native_charts` swaps chart marker groups
/// for native PowerPoint charts numbered from `next_chart_index`.
pub fn svg_to_slide(
    svg: &str,
    slide_index: usize,
    allowed_base_dir: Option<&Path>,
    native_charts: bool,
    next_chart_index: &mut usize,
) -> Result<ConvertedSlide> {
    let expanded_svg = crate::assets::icons::inject_referenced_icons(svg);
    let expanded_svg = crate::svg::preset::expand_presets(&expanded_svg);
    let doc = Document::parse(&expanded_svg).context("failed to parse SVG XML")?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" {
        bail!(
            "expected <svg> root element, found <{}>",
            root.tag_name().name()
        );
    }

    let view_box = parse_root_viewbox(root);
    let gradients = collect_gradients(root);
    let id_map = collect_nodes_by_id(root);
    let mut writer = super::new_xml_writer()?;

    let mut sld = BytesStart::new("p:sld");
    sld.push_attribute(("xmlns:a", NS_DRAWINGML));
    sld.push_attribute(("xmlns:r", NS_DOC_RELS));
    sld.push_attribute(("xmlns:p", NS_PRESENTATIONML));
    writer.write_event(Event::Start(sld))?;

    writer.write_event(Event::Start(BytesStart::new("p:cSld")))?;
    writer.write_event(Event::Start(BytesStart::new("p:spTree")))?;

    // Mandatory group shape properties (id=1)
    writer.write_event(Event::Start(BytesStart::new("p:nvGrpSpPr")))?;
    let mut c_nv_pr = BytesStart::new("p:cNvPr");
    c_nv_pr.push_attribute(("id", "1"));
    c_nv_pr.push_attribute(("name", ""));
    writer.write_event(Event::Empty(c_nv_pr))?;
    writer.write_event(Event::Empty(BytesStart::new("p:cNvGrpSpPr")))?;
    writer.write_event(Event::Empty(BytesStart::new("p:nvPr")))?;
    writer.write_event(Event::End(BytesEnd::new("p:nvGrpSpPr")))?;

    writer.write_event(Event::Start(BytesStart::new("p:grpSpPr")))?;
    writer.write_event(Event::Start(BytesStart::new("a:xfrm")))?;
    for (tag, k1, k2) in [
        ("a:off", "x", "y"),
        ("a:ext", "cx", "cy"),
        ("a:chOff", "x", "y"),
        ("a:chExt", "cx", "cy"),
    ] {
        let mut el = BytesStart::new(tag);
        el.push_attribute((k1, "0"));
        el.push_attribute((k2, "0"));
        writer.write_event(Event::Empty(el))?;
    }
    writer.write_event(Event::End(BytesEnd::new("a:xfrm")))?;
    writer.write_event(Event::End(BytesEnd::new("p:grpSpPr")))?;

    let mut builder = SlideBuilder {
        writer,
        view_box,
        next_shape_id: 2,
        slide_index,
        gradients,
        patterns: collect_patterns(root),
        line_ends: collect_line_ends(root),
        images: Vec::new(),
        hyperlinks: Vec::new(),
        charts: Vec::new(),
        native_charts,
        next_chart_index,
        active_link_rid: None,
        id_map,
        use_stack: Vec::new(),
        allowed_base_dir,
        math_choice: false,
    };

    let root_style = StyleState::default().apply_node(root);
    let root_transform = parse_transform_attr(root);
    for child in root.children().filter(|n| n.is_element()) {
        builder.emit_node(child, &root_style, root_transform)?;
    }

    let SlideBuilder {
        mut writer,
        images,
        hyperlinks,
        charts,
        ..
    } = builder;
    writer.write_event(Event::End(BytesEnd::new("p:spTree")))?;
    writer.write_event(Event::End(BytesEnd::new("p:cSld")))?;

    writer.write_event(Event::Start(BytesStart::new("p:clrMapOvr")))?;
    writer.write_event(Event::Empty(BytesStart::new("a:masterClrMapping")))?;
    writer.write_event(Event::End(BytesEnd::new("p:clrMapOvr")))?;

    writer.write_event(Event::End(BytesEnd::new("p:sld")))?;
    Ok(ConvertedSlide {
        xml: writer.into_inner().into_inner(),
        images,
        hyperlinks,
        charts,
    })
}

impl<'b> SlideBuilder<'_, 'b, '_> {
    fn alloc_id(&mut self) -> u32 {
        let id = self.next_shape_id;
        self.next_shape_id += 1;
        id
    }

    fn register_hyperlink(&mut self, url: &str) -> Option<String> {
        let trimmed = url.trim();
        let lower = trimmed.to_ascii_lowercase();
        let jump = trimmed
            .strip_prefix('#')
            .and_then(crate::svg::validator::slide_jump)
            .is_some();
        if !(jump
            || lower.starts_with("https://")
            || lower.starts_with("http://")
            || lower.starts_with("mailto:"))
        {
            return None;
        }
        if let Some(existing) = self.hyperlinks.iter().find(|h| h.target_url == trimmed) {
            return Some(existing.rel_id.clone());
        }
        let rel_id = format!("rId{}", 1000 + self.hyperlinks.len() + 1);
        self.hyperlinks.push(ExternalHyperlink {
            rel_id: rel_id.clone(),
            target_url: trimmed.to_string(),
        });
        Some(rel_id)
    }

    fn emit_node(
        &mut self,
        node: Node<'b, 'b>,
        parent_style: &StyleState,
        parent_transform: Affine2D,
    ) -> Result<()> {
        let tag = node.tag_name().name();
        if matches!(
            tag,
            "defs"
                | "title"
                | "desc"
                | "metadata"
                | "linearGradient"
                | "radialGradient"
                | "pattern"
                | "clipPath"
                | "marker"
        ) {
            return Ok(());
        }

        let mut style = parent_style.apply_node(node);
        style.effect = self.filter_effect(node);
        let transform = parent_transform.multiply(parse_transform_attr(node));

        match tag {
            "g" if self.native_charts && crate::svg::is_chart_marker_group(node) => {
                self.emit_native_chart(node)?;
            }
            "g" if crate::svg::is_table_marker_group(node) => {
                self.emit_native_table(node)?;
            }
            "g" if crate::svg::math::is_formula_marker_group(node) => {
                self.emit_native_formula(node, &style, transform)?;
            }
            "g" if crate::svg::preset::preset_name(node).is_some() => {
                self.emit_preset(node, &style, transform)?;
            }
            "g" | "svg" => {
                for child in node.children().filter(|n| n.is_element()) {
                    self.emit_node(child, &style, transform)?;
                }
            }
            "a" => {
                let href = find_href_attr(node);
                let prev_link = self.active_link_rid.clone();
                if let Some(url) = href
                    && let Some(rid) = self.register_hyperlink(url)
                {
                    self.active_link_rid = Some(rid);
                }
                let result: Result<()> = (|| {
                    for child in node.children().filter(|n| n.is_element()) {
                        self.emit_node(child, &style, transform)?;
                    }
                    Ok(())
                })();
                self.active_link_rid = prev_link;
                result?;
            }
            "use" => self.emit_use(node, &style, transform)?,
            "rect" => self.emit_rect(node, &style, transform)?,
            "circle" => self.emit_circle(node, &style, transform)?,
            "ellipse" => self.emit_ellipse(node, &style, transform)?,
            "line" => self.emit_line(node, &style, transform)?,
            "polygon" => self.emit_poly(node, &style, transform, true)?,
            "polyline" => self.emit_poly(node, &style, transform, false)?,
            "path" => self.emit_path(node, &style, transform)?,
            "text" => self.emit_text(node, &style, transform)?,
            "image" => self.emit_image(node, style.effect, transform)?,
            _ => {}
        }

        Ok(())
    }

    fn emit_native_table(&mut self, node: Node<'_, '_>) -> Result<()> {
        let spec = crate::svg::parse_and_validate_table_group(node)
            .map_err(|msg| anyhow::anyhow!("invalid native table marker: {msg}"))?;
        let shape_id = self.alloc_id().to_string();
        let name = node.attribute("id").unwrap_or("NativeTable");

        let x = self.view_box.to_emu_x(spec.bounds.x);
        let y = self.view_box.to_emu_y(spec.bounds.y);
        let cx = self.view_box.to_emu_w(spec.bounds.width).max(1);
        let cy = self.view_box.to_emu_h(spec.bounds.height).max(1);

        self.writer
            .write_event(Event::Start(BytesStart::new("p:graphicFrame")))?;

        self.writer
            .write_event(Event::Start(BytesStart::new("p:nvGraphicFramePr")))?;
        self.write_c_nv_pr(&shape_id, name)?;
        self.writer
            .write_event(Event::Start(BytesStart::new("p:cNvGraphicFramePr")))?;
        let mut locks = BytesStart::new("a:graphicFrameLocks");
        locks.push_attribute(("noGrp", "1"));
        self.writer.write_event(Event::Empty(locks))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:cNvGraphicFramePr")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("p:nvPr")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:nvGraphicFramePr")))?;

        self.write_xfrm_tag(BytesStart::new("p:xfrm"), x, y, cx, cy)?;

        self.writer
            .write_event(Event::Start(BytesStart::new("a:graphic")))?;
        let mut gdata = BytesStart::new("a:graphicData");
        gdata.push_attribute((
            "uri",
            "http://schemas.openxmlformats.org/drawingml/2006/table",
        ));
        self.writer.write_event(Event::Start(gdata))?;

        std::io::Write::write_all(
            self.writer.get_mut(),
            super::table::table_xml(&spec, cx, cy).as_bytes(),
        )?;
        self.writer
            .write_event(Event::End(BytesEnd::new("a:graphicData")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("a:graphic")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:graphicFrame")))?;
        Ok(())
    }

    fn emit_use(
        &mut self,
        node: Node<'b, 'b>,
        style: &StyleState,
        transform: Affine2D,
    ) -> Result<()> {
        const MAX_USE_DEPTH: usize = 8;
        let Some(href) = find_href_attr(node) else {
            return Ok(());
        };
        let Some(target_id) = href.strip_prefix('#').filter(|s| !s.is_empty()) else {
            return Ok(());
        };
        if self.use_stack.len() >= MAX_USE_DEPTH || self.use_stack.iter().any(|id| id == target_id)
        {
            return Ok(());
        }
        let Some(&target_node) = self.id_map.get(target_id) else {
            return Ok(());
        };

        let dx = attr_f64(node, "x").unwrap_or(0.0);
        let dy = attr_f64(node, "y").unwrap_or(0.0);
        let (sx, sy) = if target_id.starts_with(crate::assets::icons::ICON_PREFIX) {
            let w = attr_f64(node, "width");
            let h = attr_f64(node, "height");
            match (w, h) {
                (Some(w), Some(h)) if w > 0.0 && h > 0.0 => (w / 24.0, h / 24.0),
                (Some(w), None) if w > 0.0 => (w / 24.0, w / 24.0),
                (None, Some(h)) if h > 0.0 => (h / 24.0, h / 24.0),
                _ => (1.0, 1.0),
            }
        } else {
            (1.0, 1.0)
        };
        let offset = Affine2D {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            e: dx,
            f: dy,
        };
        let combined = transform.multiply(offset);

        self.use_stack.push(target_id.to_string());
        let res = self.emit_node(target_node, style, combined);
        self.use_stack.pop();
        res
    }

    /// A `data-pptx-preset` group becomes one `prstGeom` shape (or `p:cxnSp` for connectors);
    /// its child paths are only the SVG preview. Rotation and mirroring go into `a:xfrm`.
    fn emit_preset(
        &mut self,
        node: Node<'_, '_>,
        style: &StyleState,
        transform: Affine2D,
    ) -> Result<()> {
        use crate::svg::preset::{preset_adjustments, preset_frame, preset_name};
        let prst = preset_name(node).unwrap_or("rect");
        let (x, y, w, h) = preset_frame(node).map_err(|e| anyhow::anyhow!(e))?;
        let adj = preset_adjustments(node).map_err(|e| anyhow::anyhow!(e))?;

        // Decompose the transform into rotation, axis scales and mirroring about the center.
        let sx = transform.a.hypot(transform.b);
        let sy = transform.c.hypot(transform.d);
        let det = transform.a * transform.d - transform.b * transform.c;
        let flip_v = det < 0.0;
        let angle = transform.b.atan2(transform.a).to_degrees();
        let (cx, cy) = transform.apply(x + w / 2.0, y + h / 2.0);
        let (fw, fh) = (w * sx, h * sy);

        let mut xfrm = BytesStart::new("a:xfrm");
        let mut rot = ((angle.rem_euclid(360.0)) * 60000.0).round() as i64 % 21_600_000;
        // A horizontal mirror decomposes as flipV + 180°; write it as the flipH users expect.
        let flip_h = flip_v && rot == 10_800_000;
        if flip_h {
            rot = 0;
        }
        if rot != 0 {
            xfrm.push_attribute(("rot", rot.to_string().as_str()));
        }
        if flip_h {
            xfrm.push_attribute(("flipH", "1"));
        } else if flip_v {
            xfrm.push_attribute(("flipV", "1"));
        }

        // Line ends live on the open preview path after expansion.
        let mut style = style.clone();
        for child in node.children().filter(|c| c.is_element()) {
            style.marker_start = style.marker_start.take().or_else(|| {
                child
                    .attribute("marker-start")
                    .and_then(local_url_id)
                    .map(str::to_string)
            });
            style.marker_end = style.marker_end.take().or_else(|| {
                child
                    .attribute("marker-end")
                    .and_then(local_url_id)
                    .map(str::to_string)
            });
        }

        self.write_preset_shape(
            node.attribute("id").unwrap_or(prst),
            prst,
            &adj,
            (
                self.view_box.to_emu_x(cx - fw / 2.0),
                self.view_box.to_emu_y(cy - fh / 2.0),
                self.view_box.to_emu_w(fw),
                self.view_box.to_emu_h(fh),
            ),
            xfrm,
            &style,
            transform.avg_scale(),
        )
    }

    fn emit_rect(
        &mut self,
        node: Node<'_, '_>,
        style: &StyleState,
        transform: Affine2D,
    ) -> Result<()> {
        let x = attr_f64(node, "x").unwrap_or(0.0);
        let y = attr_f64(node, "y").unwrap_or(0.0);
        let w = attr_f64(node, "width").unwrap_or(0.0);
        let h = attr_f64(node, "height").unwrap_or(0.0);
        if w <= 0.0 || h <= 0.0 {
            return Ok(());
        }

        if !transform.is_axis_aligned_positive_scale() {
            let pts = [
                transform.apply(x, y),
                transform.apply(x + w, y),
                transform.apply(x + w, y + h),
                transform.apply(x, y + h),
            ];
            let cmds = vec![
                PathCmd::MoveTo(pts[0].0, pts[0].1),
                PathCmd::LineTo(pts[1].0, pts[1].1),
                PathCmd::LineTo(pts[2].0, pts[2].1),
                PathCmd::LineTo(pts[3].0, pts[3].1),
                PathCmd::Close,
            ];
            return self.write_custom_path_shape(
                node.attribute("id").unwrap_or("Rect"),
                &cmds,
                style,
                transform.avg_scale(),
            );
        }

        let (x0, y0) = transform.apply(x, y);
        let (x1, y1) = transform.apply(x + w, y + h);
        let rx = attr_f64(node, "rx")
            .or_else(|| attr_f64(node, "ry"))
            .unwrap_or(0.0)
            * transform.a;
        let ry = attr_f64(node, "ry")
            .or_else(|| attr_f64(node, "rx"))
            .unwrap_or(0.0)
            * transform.d;

        let width = (x1 - x0).abs();
        let height = (y1 - y0).abs();
        let radius = rx.max(ry);

        let (prst, adj) = if radius > 0.0 {
            let short_side = width.min(height);
            let ratio = ((radius / short_side) * 100_000.0)
                .round()
                .clamp(0.0, 50_000.0) as i64;
            ("roundRect", vec![("adj".to_string(), ratio)])
        } else {
            ("rect", Vec::new())
        };

        self.write_preset_shape(
            node.attribute("id").unwrap_or("Rect"),
            prst,
            &adj,
            (
                self.view_box.to_emu_x(x0),
                self.view_box.to_emu_y(y0),
                self.view_box.to_emu_w(width),
                self.view_box.to_emu_h(height),
            ),
            BytesStart::new("a:xfrm"),
            style,
            transform.avg_scale(),
        )
    }

    fn emit_circle(
        &mut self,
        node: Node<'_, '_>,
        style: &StyleState,
        transform: Affine2D,
    ) -> Result<()> {
        let cx = attr_f64(node, "cx").unwrap_or(0.0);
        let cy = attr_f64(node, "cy").unwrap_or(0.0);
        let r = attr_f64(node, "r").unwrap_or(0.0);
        if r <= 0.0 {
            return Ok(());
        }
        self.emit_ellipse_values(
            node.attribute("id").unwrap_or("Circle"),
            cx,
            cy,
            r,
            r,
            style,
            transform,
        )
    }

    fn emit_ellipse(
        &mut self,
        node: Node<'_, '_>,
        style: &StyleState,
        transform: Affine2D,
    ) -> Result<()> {
        let cx = attr_f64(node, "cx").unwrap_or(0.0);
        let cy = attr_f64(node, "cy").unwrap_or(0.0);
        let rx = attr_f64(node, "rx").unwrap_or(0.0);
        let ry = attr_f64(node, "ry").unwrap_or(0.0);
        if rx <= 0.0 || ry <= 0.0 {
            return Ok(());
        }
        self.emit_ellipse_values(
            node.attribute("id").unwrap_or("Ellipse"),
            cx,
            cy,
            rx,
            ry,
            style,
            transform,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_ellipse_values(
        &mut self,
        name: &str,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        style: &StyleState,
        transform: Affine2D,
    ) -> Result<()> {
        if !transform.is_axis_aligned_positive_scale() {
            // Exact 4-segment cubic Bezier approximation transformed by arbitrary affine matrix
            // (handles rotation, skew, non-uniform scale, and reflection without distortion).
            const KAPPA: f64 = 0.552_284_749_830_793_6;
            let kx = rx * KAPPA;
            let ky = ry * KAPPA;

            let p0 = transform.apply(cx + rx, cy);
            let c1 = transform.apply(cx + rx, cy + ky);
            let c2 = transform.apply(cx + kx, cy + ry);
            let p1 = transform.apply(cx, cy + ry);
            let c3 = transform.apply(cx - kx, cy + ry);
            let c4 = transform.apply(cx - rx, cy + ky);
            let p2 = transform.apply(cx - rx, cy);
            let c5 = transform.apply(cx - rx, cy - ky);
            let c6 = transform.apply(cx - kx, cy - ry);
            let p3 = transform.apply(cx, cy - ry);
            let c7 = transform.apply(cx + kx, cy - ry);
            let c8 = transform.apply(cx + rx, cy - ky);

            let cmds = vec![
                PathCmd::MoveTo(p0.0, p0.1),
                PathCmd::CubicTo(c1.0, c1.1, c2.0, c2.1, p1.0, p1.1),
                PathCmd::CubicTo(c3.0, c3.1, c4.0, c4.1, p2.0, p2.1),
                PathCmd::CubicTo(c5.0, c5.1, c6.0, c6.1, p3.0, p3.1),
                PathCmd::CubicTo(c7.0, c7.1, c8.0, c8.1, p0.0, p0.1),
                PathCmd::Close,
            ];
            return self.write_custom_path_shape(name, &cmds, style, transform.avg_scale());
        }

        let (x0, y0) = transform.apply(cx - rx, cy - ry);
        let (x1, y1) = transform.apply(cx + rx, cy + ry);
        let min_x = x0.min(x1);
        let min_y = y0.min(y1);
        let width = (x1 - x0).abs();
        let height = (y1 - y0).abs();

        self.write_preset_shape(
            name,
            "ellipse",
            &[],
            (
                self.view_box.to_emu_x(min_x),
                self.view_box.to_emu_y(min_y),
                self.view_box.to_emu_w(width),
                self.view_box.to_emu_h(height),
            ),
            BytesStart::new("a:xfrm"),
            style,
            transform.avg_scale(),
        )
    }

    fn emit_line(
        &mut self,
        node: Node<'_, '_>,
        style: &StyleState,
        transform: Affine2D,
    ) -> Result<()> {
        let x1 = attr_f64(node, "x1").unwrap_or(0.0);
        let y1 = attr_f64(node, "y1").unwrap_or(0.0);
        let x2 = attr_f64(node, "x2").unwrap_or(0.0);
        let y2 = attr_f64(node, "y2").unwrap_or(0.0);

        let p1 = transform.apply(x1, y1);
        let p2 = transform.apply(x2, y2);
        let cmds = vec![PathCmd::MoveTo(p1.0, p1.1), PathCmd::LineTo(p2.0, p2.1)];

        let mut line_style = style.clone();
        line_style.fill = Paint::None;
        self.write_custom_path_shape(
            node.attribute("id").unwrap_or("Line"),
            &cmds,
            &line_style,
            transform.avg_scale(),
        )
    }

    fn emit_poly(
        &mut self,
        node: Node<'_, '_>,
        style: &StyleState,
        transform: Affine2D,
        closed: bool,
    ) -> Result<()> {
        let Some(points_str) = node.attribute("points") else {
            return Ok(());
        };
        let mut cmds = Vec::new();
        for (idx, (px, py)) in PointsParser::from(points_str).enumerate() {
            let (tx, ty) = transform.apply(px, py);
            if idx == 0 {
                cmds.push(PathCmd::MoveTo(tx, ty));
            } else {
                cmds.push(PathCmd::LineTo(tx, ty));
            }
        }
        if cmds.is_empty() {
            return Ok(());
        }
        if closed {
            cmds.push(PathCmd::Close);
        }

        let name = node
            .attribute("id")
            .unwrap_or(if closed { "Polygon" } else { "Polyline" });
        self.write_custom_path_shape(name, &cmds, style, transform.avg_scale())
    }

    fn emit_path(
        &mut self,
        node: Node<'_, '_>,
        style: &StyleState,
        transform: Affine2D,
    ) -> Result<()> {
        let Some(d) = node.attribute("d") else {
            return Ok(());
        };
        let cmds = normalize_svg_path(d, transform)?;
        if cmds.is_empty() {
            return Ok(());
        }
        self.write_custom_path_shape(
            node.attribute("id").unwrap_or("Path"),
            &cmds,
            style,
            transform.avg_scale(),
        )
    }

    fn emit_text(
        &mut self,
        node: Node<'_, '_>,
        style: &StyleState,
        transform: Affine2D,
    ) -> Result<()> {
        let base_x = attr_f64(node, "x").unwrap_or(0.0);
        let base_y = attr_f64(node, "y").unwrap_or(0.0);
        let base_name = node.attribute("id").unwrap_or("TextBox");

        let mut paragraphs: Vec<Vec<(String, StyleState)>> = Vec::new();
        let mut current_para: Vec<(String, StyleState)> = Vec::new();
        let mut positioned_spans: Vec<(f64, f64, String, StyleState)> = Vec::new();

        // Inline `<a href>` children contribute their own runs, carrying the link.
        let mut children: Vec<(Node, Option<String>)> = Vec::new();
        for child in node.children() {
            if child.is_element() && child.tag_name().name() == "a" {
                let rid = find_href_attr(child).and_then(|h| self.register_hyperlink(h));
                children.extend(child.children().map(|c| (c, rid.clone())));
            } else {
                children.push((child, None));
            }
        }
        for (child, link) in children {
            let mut style = style.clone();
            if link.is_some() {
                style.link = link;
            }
            if child.is_text() {
                let text = svg_whitespace(child.text().unwrap_or(""), style.preserve_space);
                if !text.trim().is_empty() {
                    current_para.push((text, style.clone()));
                }
            } else if child.is_element() && child.tag_name().name() == "tspan" {
                let tspan_style = style.apply_node(child);
                let text: String = child
                    .descendants()
                    .filter(|n| n.is_text())
                    .filter_map(|n| n.text())
                    .collect();
                let text = svg_whitespace(&text, tspan_style.preserve_space);
                if text.is_empty() {
                    continue;
                }

                let explicit_x = attr_f64(child, "x");
                let explicit_y = attr_f64(child, "y");
                let has_distinct_x = explicit_x.is_some_and(|x| (x - base_x).abs() > 1e-3);
                if has_distinct_x {
                    let tx = explicit_x.unwrap_or(base_x);
                    let ty = explicit_y.unwrap_or(base_y);
                    positioned_spans.push((tx, ty, text, tspan_style));
                    continue;
                }

                let starts_new_line = !current_para.is_empty()
                    && (attr_f64(child, "dy").is_some_and(|dy| dy > 0.0)
                        || explicit_y.is_some_and(|y| (y - base_y).abs() > 1e-3));
                if starts_new_line {
                    paragraphs.push(std::mem::take(&mut current_para));
                }
                current_para.push((text, tspan_style));
            }
        }
        if !current_para.is_empty() {
            paragraphs.push(current_para);
        }
        // Default xml:space drops spaces at the start and end of each line.
        for para in &mut paragraphs {
            if let Some((t, st)) = para.first_mut()
                && !st.preserve_space
            {
                *t = t.trim_start().to_string();
            }
            if let Some((t, st)) = para.last_mut()
                && !st.preserve_space
            {
                *t = t.trim_end().to_string();
            }
            para.retain(|(t, _)| !t.is_empty());
        }
        paragraphs.retain(|p| !p.is_empty());

        let slot_bounds = parse_node_or_parent_bounds(node);
        let has_math = paragraphs
            .iter()
            .flatten()
            .any(|(_, s)| s.inline_formula.is_some());
        if has_math {
            // PowerPoint 2010+ reads the math box; other readers the preview text.
            self.write_raw(&format!(
                r#"<mc:AlternateContent xmlns:mc="{NS_MC}"><mc:Choice xmlns:a14="{NS_A14}" Requires="a14">"#
            ))?;
            self.math_choice = true;
            let result = self.write_text_box(
                base_name,
                base_x,
                base_y,
                style,
                &paragraphs,
                transform,
                slot_bounds,
            );
            self.math_choice = false;
            result?;
            self.write_raw("</mc:Choice><mc:Fallback>")?;
        }
        if !paragraphs.is_empty() {
            self.write_text_box(
                base_name,
                base_x,
                base_y,
                style,
                &paragraphs,
                transform,
                slot_bounds,
            )?;
        }
        if has_math {
            self.write_raw("</mc:Fallback></mc:AlternateContent>")?;
        }

        for (idx, (sx, sy, text, mut span_style)) in positioned_spans.into_iter().enumerate() {
            span_style.effect = style.effect;
            let span_name = format!("{base_name}_span{}", idx + 1);
            let single = vec![vec![(text, span_style.clone())]];
            self.write_text_box(&span_name, sx, sy, &span_style, &single, transform, None)?;
        }

        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn write_text_box(
        &mut self,
        name: &str,
        base_x: f64,
        base_y: f64,
        style: &StyleState,
        paragraphs: &[Vec<(String, StyleState)>],
        transform: Affine2D,
        slot_bounds: Option<(f64, f64, f64, f64)>,
    ) -> Result<()> {
        let (tx, ty) = transform.apply(base_x, base_y);
        let scale = transform.avg_scale();
        let font_px = style.font_size * scale;

        let max_line_w = paragraphs
            .iter()
            .map(|p| {
                p.iter()
                    .map(|(t, s)| estimate_text_width_px(t, s.font_size * scale))
                    .sum::<f64>()
            })
            .fold(0.0_f64, f64::max);
        let mut est_w = (max_line_w + font_px * 0.8).max(font_px * 2.0);
        let est_h = (paragraphs.len() as f64) * font_px * 1.35;

        // SVG text y is the baseline; shift upward by ~0.85 * font_px for top-left box origin.
        let top_y = ty - font_px * 0.85;
        let mut left_x = match style.text_anchor {
            TextAnchor::Start => tx,
            TextAnchor::Middle => tx - est_w * 0.5,
            TextAnchor::End => tx - est_w,
        };

        let mut wrap_mode = "none";
        if let Some((bx, _by, bw, _bh)) = slot_bounds {
            let (bx0, _) = transform.apply(bx, 0.0);
            let (bx1, _) = transform.apply(bx + bw, 0.0);
            let slot_left = bx0.min(bx1);
            let slot_right = bx0.max(bx1);
            let slot_w = (slot_right - slot_left).max(font_px * 2.0);
            match style.text_anchor {
                TextAnchor::Start => {
                    let avail = (slot_right - left_x).max(est_w);
                    est_w = avail.min(slot_w.max(est_w));
                }
                TextAnchor::Middle => {
                    left_x = slot_left;
                    est_w = slot_w.max(est_w);
                }
                TextAnchor::End => {
                    left_x = (slot_right - slot_w.max(est_w)).min(left_x);
                    est_w = slot_w.max(est_w);
                }
            }
            wrap_mode = "square";
        }

        let shape_id = self.alloc_id().to_string();

        self.writer
            .write_event(Event::Start(BytesStart::new("p:sp")))?;

        // p:nvSpPr
        self.writer
            .write_event(Event::Start(BytesStart::new("p:nvSpPr")))?;
        self.write_c_nv_pr(&shape_id, name)?;
        let mut c_nv_sp_pr = BytesStart::new("p:cNvSpPr");
        c_nv_sp_pr.push_attribute(("txBox", "1"));
        self.writer.write_event(Event::Empty(c_nv_sp_pr))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("p:nvPr")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:nvSpPr")))?;

        // p:spPr
        self.writer
            .write_event(Event::Start(BytesStart::new("p:spPr")))?;
        self.write_xfrm(
            self.view_box.to_emu_x(left_x),
            self.view_box.to_emu_y(top_y),
            self.view_box.to_emu_w(est_w),
            self.view_box.to_emu_h(est_h),
        )?;
        let mut prst = BytesStart::new("a:prstGeom");
        prst.push_attribute(("prst", "rect"));
        self.writer.write_event(Event::Start(prst))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("a:avLst")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("a:prstGeom")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("a:noFill")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:spPr")))?;

        // p:txBody
        self.writer
            .write_event(Event::Start(BytesStart::new("p:txBody")))?;
        let mut body_pr = BytesStart::new("a:bodyPr");
        body_pr.push_attribute(("wrap", wrap_mode));
        body_pr.push_attribute(("lIns", "0"));
        body_pr.push_attribute(("tIns", "0"));
        body_pr.push_attribute(("rIns", "0"));
        body_pr.push_attribute(("bIns", "0"));
        self.writer.write_event(Event::Empty(body_pr))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("a:lstStyle")))?;

        let align = match style.text_anchor {
            TextAnchor::Start => "l",
            TextAnchor::Middle => "ctr",
            TextAnchor::End => "r",
        };

        for para in paragraphs {
            self.writer
                .write_event(Event::Start(BytesStart::new("a:p")))?;
            let mut p_pr = BytesStart::new("a:pPr");
            p_pr.push_attribute(("algn", align));
            let mut para = para.clone();
            let bullet = para.first().and_then(|(t, st)| {
                let (glyph, body) = split_bullet(t)?;
                Some((glyph, body.to_string(), st.clone()))
            });
            if let Some((glyph, body, st)) = &bullet {
                // Hang the bullet so the text starts where the SVG put it after the glyph.
                // shortcut: "• " is about 0.6em in common fonts; measure glyphs if bullets drift.
                let hang = self.view_box.to_emu_w(st.font_size * scale * 0.6);
                p_pr.push_attribute(("marL", hang.to_string().as_str()));
                p_pr.push_attribute(("indent", (-hang).to_string().as_str()));
                self.writer.write_event(Event::Start(p_pr))?;
                if let Some(color) = st.effective_fill() {
                    self.writer
                        .write_event(Event::Start(BytesStart::new("a:buClr")))?;
                    self.write_srgb(color)?;
                    self.writer
                        .write_event(Event::End(BytesEnd::new("a:buClr")))?;
                }
                let mut bu = BytesStart::new("a:buChar");
                bu.push_attribute(("char", glyph.to_string().as_str()));
                self.writer.write_event(Event::Empty(bu))?;
                self.writer
                    .write_event(Event::End(BytesEnd::new("a:pPr")))?;
                para[0].0 = body.clone();
            } else {
                self.writer.write_event(Event::Empty(p_pr))?;
            }

            for (run_text, run_style) in &para {
                if let Some(latex) = run_style
                    .inline_formula
                    .as_ref()
                    .filter(|_| self.math_choice)
                {
                    let color = run_style
                        .effective_fill()
                        .map_or_else(|| "000000".to_string(), Rgba::hex_rgb);
                    let rpr = crate::svg::math::math_rpr(run_style.font_size * scale, &color);
                    let omml = crate::svg::math::latex_to_omml(latex, &rpr)
                        .map_err(|e| anyhow::anyhow!("inline formula: {e}"))?;
                    let omml =
                        omml.replacen("<m:oMath>", &format!(r#"<m:oMath xmlns:m="{NS_MATH}">"#), 1);
                    self.write_raw(&format!("<a14:m>{omml}</a14:m>"))?;
                    continue;
                }
                self.writer
                    .write_event(Event::Start(BytesStart::new("a:r")))?;

                // 1px = 0.75pt => hundredths of a point = px * 75
                let sz = ((run_style.font_size * scale) * 75.0).round().max(100.0) as u32;
                let sz_str = sz.to_string();
                let mut r_pr = BytesStart::new("a:rPr");
                r_pr.push_attribute(("lang", "ja-JP"));
                r_pr.push_attribute(("sz", sz_str.as_str()));
                if run_style.bold {
                    r_pr.push_attribute(("b", "1"));
                }
                if run_style.italic {
                    r_pr.push_attribute(("i", "1"));
                }
                if run_style.underline {
                    r_pr.push_attribute(("u", "sng"));
                }
                if run_style.strike {
                    r_pr.push_attribute(("strike", "sngStrike"));
                }
                if run_style.baseline != 0 {
                    r_pr.push_attribute(("baseline", run_style.baseline.to_string().as_str()));
                }
                if run_style.letter_spacing != 0.0 {
                    // Hundredths of a point; 1px = 0.75pt.
                    let spc = (run_style.letter_spacing * scale * 75.0).round() as i64;
                    r_pr.push_attribute(("spc", spc.clamp(-400_000, 400_000).to_string().as_str()));
                }
                self.writer.write_event(Event::Start(r_pr))?;

                if let Some((color, width)) = run_style.effective_stroke() {
                    let w = (width * scale * self.view_box.scale_x()).round().max(1.0) as i64;
                    let mut ln = BytesStart::new("a:ln");
                    ln.push_attribute(("w", w.to_string().as_str()));
                    self.writer.write_event(Event::Start(ln))?;
                    self.write_solid_fill(color)?;
                    self.writer.write_event(Event::End(BytesEnd::new("a:ln")))?;
                }
                if !self.write_paint(&run_style.fill, run_style.fill_opacity * run_style.opacity)?
                    && run_style.fill == Paint::None
                {
                    // Outline-only text.
                    self.writer
                        .write_event(Event::Empty(BytesStart::new("a:noFill")))?;
                }
                if let Some(effect) = style.effect {
                    self.write_effect(effect, scale)?;
                }

                let mut latin = BytesStart::new("a:latin");
                latin.push_attribute(("typeface", run_style.font_family.as_str()));
                self.writer.write_event(Event::Empty(latin))?;
                let mut ea = BytesStart::new("a:ea");
                ea.push_attribute(("typeface", run_style.font_family.as_str()));
                self.writer.write_event(Event::Empty(ea))?;
                if let Some(rid) = &run_style.link {
                    let hlink = self.hlink_click(rid);
                    self.writer.write_event(Event::Empty(hlink))?;
                }

                self.writer
                    .write_event(Event::End(BytesEnd::new("a:rPr")))?;

                self.writer
                    .write_event(Event::Start(BytesStart::new("a:t")))?;
                self.writer
                    .write_event(Event::Text(BytesText::new(run_text)))?;
                self.writer.write_event(Event::End(BytesEnd::new("a:t")))?;

                self.writer.write_event(Event::End(BytesEnd::new("a:r")))?;
            }

            self.writer.write_event(Event::End(BytesEnd::new("a:p")))?;
        }

        self.writer
            .write_event(Event::End(BytesEnd::new("p:txBody")))?;
        self.writer.write_event(Event::End(BytesEnd::new("p:sp")))?;
        Ok(())
    }

    /// Adds an image under `ppt/media/`; returns its relationship id and pixel size.
    fn embed_image(&mut self, href: &str) -> Result<(String, Option<(u32, u32)>)> {
        let (bytes, extension, content_type) = decode_image_source(href, self.allowed_base_dir)?;
        let img_dims = probe_image_dimensions(&bytes);
        let img_idx = self.images.len() + 1;
        let rel_id = format!("rId{}", 10 + img_idx);
        let media_name = format!("slide{}_img{img_idx}.{extension}", self.slide_index);
        self.images.push(EmbeddedImage {
            rel_id: rel_id.clone(),
            media_name,
            extension,
            content_type,
            bytes,
        });
        Ok((rel_id, img_dims))
    }

    fn emit_image(
        &mut self,
        node: Node<'_, '_>,
        effect: Option<Effect>,
        transform: Affine2D,
    ) -> Result<()> {
        let Some(href) = find_href_attr(node) else {
            return Ok(());
        };

        let x = attr_f64(node, "x").unwrap_or(0.0);
        let y = attr_f64(node, "y").unwrap_or(0.0);
        let w = attr_f64(node, "width").unwrap_or(0.0);
        let h = attr_f64(node, "height").unwrap_or(0.0);
        if w <= 0.0 || h <= 0.0 {
            return Ok(());
        }

        let (rel_id, img_dims) = self.embed_image(href)?;

        let (x0, y0) = transform.apply(x, y);
        let (x1, y1) = transform.apply(x + w, y + h);
        let mut min_x = x0.min(x1);
        let mut min_y = y0.min(y1);
        let mut width = (x1 - x0).abs();
        let mut height = (y1 - y0).abs();

        let par = parse_preserve_aspect_ratio(node.attribute("preserveAspectRatio"));
        let mut src_rect: Option<(i32, i32, i32, i32)> = None;
        if let Some((iw, ih)) = img_dims
            && iw > 0
            && ih > 0
            && width > 0.0
            && height > 0.0
            && !par.is_none
        {
            let img_ar = f64::from(iw) / f64::from(ih);
            let box_ar = width / height;
            if (img_ar - box_ar).abs() > 1e-4 {
                if par.slice {
                    // Crop overflowing axis via OOXML <a:srcRect> (100_000 = 100%).
                    if img_ar > box_ar {
                        let visible_frac = box_ar / img_ar;
                        let crop_total = ((1.0 - visible_frac) * 100_000.0).round() as i32;
                        let left = (f64::from(crop_total) * par.align_x).round() as i32;
                        let right = crop_total - left;
                        src_rect = Some((left, 0, right, 0));
                    } else {
                        let visible_frac = img_ar / box_ar;
                        let crop_total = ((1.0 - visible_frac) * 100_000.0).round() as i32;
                        let top = (f64::from(crop_total) * par.align_y).round() as i32;
                        let bottom = crop_total - top;
                        src_rect = Some((0, top, 0, bottom));
                    }
                } else {
                    // Meet: fit inside box preserving aspect ratio without distortion.
                    if img_ar > box_ar {
                        let new_h = width / img_ar;
                        min_y += (height - new_h) * par.align_y;
                        height = new_h;
                    } else {
                        let new_w = height * img_ar;
                        min_x += (width - new_w) * par.align_x;
                        width = new_w;
                    }
                }
            }
        }

        let mut geom = PicGeom::Preset("rect", Vec::new());
        if let Some(clip) = node
            .attribute("clip-path")
            .and_then(local_url_id)
            .and_then(|id| self.id_map.get(id).copied())
        {
            let (cmds, kind) = clip_outline(clip, (x, y, w, h), transform)?;
            let Some((cx0, cy0, cx1, cy1)) = path_bounds(&cmds) else {
                bail!("clip-path on <image> has an empty outline");
            };
            if cx1.min(min_x + width) <= cx0.max(min_x) || cy1.min(min_y + height) <= cy0.max(min_y)
            {
                bail!("clip-path does not intersect its <image>");
            }
            // Crop the picture to the clip's bounds, as PowerPoint's "crop to shape" does. A clip
            // overhanging the image is cut to it (negative srcRect is not portable).
            let overhangs = cx0 < min_x - 0.01
                || cy0 < min_y - 0.01
                || cx1 > min_x + width + 0.01
                || cy1 > min_y + height + 0.01;
            let (cmds, kind) = if overhangs {
                let window = (min_x, min_y, min_x + width, min_y + height);
                (clip_to_rect(&cmds, window), ClipKind::Other)
            } else {
                (cmds, kind)
            };
            let Some((nx0, ny0, nx1, ny1)) = path_bounds(&cmds) else {
                bail!("clip-path does not intersect its <image>");
            };
            let (l, t, r, b) = src_rect.unwrap_or((0, 0, 0, 0));
            let frac = |v: i32| f64::from(v) / 100_000.0;
            let (vis_w, vis_h) = (1.0 - frac(l) - frac(r), 1.0 - frac(t) - frac(b));
            let pct = |v: f64| (v * 100_000.0).round() as i32;
            src_rect = Some((
                pct(frac(l) + (nx0 - min_x) / width * vis_w),
                pct(frac(t) + (ny0 - min_y) / height * vis_h),
                pct(frac(r) + (min_x + width - nx1) / width * vis_w),
                pct(frac(b) + (min_y + height - ny1) / height * vis_h),
            ));
            (min_x, min_y, width, height) = (nx0, ny0, nx1 - nx0, ny1 - ny0);
            geom = match kind {
                ClipKind::Preset(prst, adj) => PicGeom::Preset(prst, adj),
                ClipKind::RoundRect(radius) => {
                    let ratio = (radius / width.min(height) * 100_000.0).round() as i64;
                    PicGeom::Preset("roundRect", vec![("adj".into(), ratio.clamp(0, 50_000))])
                }
                ClipKind::Rect => PicGeom::Preset("rect", Vec::new()),
                ClipKind::Other => PicGeom::Custom(cmds),
            };
        }

        let shape_id = self.alloc_id().to_string();
        let name = node.attribute("id").unwrap_or("Image");

        self.writer
            .write_event(Event::Start(BytesStart::new("p:pic")))?;

        // p:nvPicPr
        self.writer
            .write_event(Event::Start(BytesStart::new("p:nvPicPr")))?;
        self.write_c_nv_pr(&shape_id, name)?;
        self.writer
            .write_event(Event::Start(BytesStart::new("p:cNvPicPr")))?;
        let mut pic_locks = BytesStart::new("a:picLocks");
        pic_locks.push_attribute(("noChangeAspect", "1"));
        self.writer.write_event(Event::Empty(pic_locks))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:cNvPicPr")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("p:nvPr")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:nvPicPr")))?;

        // p:blipFill
        self.writer
            .write_event(Event::Start(BytesStart::new("p:blipFill")))?;
        let mut blip = BytesStart::new("a:blip");
        blip.push_attribute(("r:embed", rel_id.as_str()));
        self.writer.write_event(Event::Empty(blip))?;
        if let Some((l, t, r, b)) = src_rect {
            let mut sr = BytesStart::new("a:srcRect");
            if l > 0 {
                sr.push_attribute(("l", l.to_string().as_str()));
            }
            if t > 0 {
                sr.push_attribute(("t", t.to_string().as_str()));
            }
            if r > 0 {
                sr.push_attribute(("r", r.to_string().as_str()));
            }
            if b > 0 {
                sr.push_attribute(("b", b.to_string().as_str()));
            }
            self.writer.write_event(Event::Empty(sr))?;
        }
        self.writer
            .write_event(Event::Start(BytesStart::new("a:stretch")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("a:fillRect")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("a:stretch")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:blipFill")))?;

        // p:spPr
        self.writer
            .write_event(Event::Start(BytesStart::new("p:spPr")))?;
        self.write_xfrm(
            self.view_box.to_emu_x(min_x),
            self.view_box.to_emu_y(min_y),
            self.view_box.to_emu_w(width),
            self.view_box.to_emu_h(height),
        )?;
        match geom {
            PicGeom::Preset(prst, adj) => self.write_prst_geom(prst, &adj)?,
            PicGeom::Custom(cmds) => self.write_cust_geom(
                &cmds,
                (min_x, min_y),
                (
                    self.view_box.to_emu_w(width).max(1),
                    self.view_box.to_emu_h(height).max(1),
                ),
            )?,
        }
        if let Some(effect) = effect {
            self.write_effect(effect, transform.avg_scale())?;
        }
        self.writer
            .write_event(Event::End(BytesEnd::new("p:spPr")))?;

        self.writer
            .write_event(Event::End(BytesEnd::new("p:pic")))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn write_preset_shape(
        &mut self,
        name: &str,
        prst: &str,
        adj: &[(String, i64)],
        (x, y, cx, cy): (i64, i64, i64, i64),
        xfrm: BytesStart<'_>,
        style: &StyleState,
        stroke_scale: f64,
    ) -> Result<()> {
        let shape_id = self.alloc_id().to_string();
        let connector = crate::svg::preset::is_connector(prst);
        let (shape_tag, nv_tag) = if connector {
            ("p:cxnSp", "p:nvCxnSpPr")
        } else {
            ("p:sp", "p:nvSpPr")
        };

        self.writer
            .write_event(Event::Start(BytesStart::new(shape_tag)))?;
        self.writer
            .write_event(Event::Start(BytesStart::new(nv_tag)))?;
        self.write_c_nv_pr(&shape_id, name)?;
        let c_nv = if connector {
            "p:cNvCxnSpPr"
        } else {
            "p:cNvSpPr"
        };
        self.writer
            .write_event(Event::Empty(BytesStart::new(c_nv)))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("p:nvPr")))?;
        self.writer.write_event(Event::End(BytesEnd::new(nv_tag)))?;

        self.writer
            .write_event(Event::Start(BytesStart::new("p:spPr")))?;
        self.write_xfrm_tag(xfrm, x, y, cx, cy)?;

        self.write_prst_geom(prst, adj)?;

        self.write_fill_and_stroke(style, stroke_scale)?;

        self.writer
            .write_event(Event::End(BytesEnd::new("p:spPr")))?;
        if !connector {
            self.write_empty_tx_body()?;
        }
        self.writer
            .write_event(Event::End(BytesEnd::new(shape_tag)))?;
        Ok(())
    }

    fn write_custom_path_shape(
        &mut self,
        name: &str,
        cmds: &[PathCmd],
        style: &StyleState,
        stroke_scale: f64,
    ) -> Result<()> {
        let Some((min_x, min_y, max_x, max_y)) = path_bounds(cmds) else {
            return Ok(());
        };

        let emu_x = self.view_box.to_emu_x(min_x);
        let emu_y = self.view_box.to_emu_y(min_y);
        let emu_w = self.view_box.to_emu_w(max_x - min_x).max(1);
        let emu_h = self.view_box.to_emu_h(max_y - min_y).max(1);

        let shape_id = self.alloc_id().to_string();
        self.writer
            .write_event(Event::Start(BytesStart::new("p:sp")))?;
        self.write_nv_sp_pr(&shape_id, name)?;

        self.writer
            .write_event(Event::Start(BytesStart::new("p:spPr")))?;
        self.write_xfrm(emu_x, emu_y, emu_w, emu_h)?;

        self.write_cust_geom(cmds, (min_x, min_y), (emu_w, emu_h))?;

        self.write_fill_and_stroke(style, stroke_scale)?;

        self.writer
            .write_event(Event::End(BytesEnd::new("p:spPr")))?;
        self.write_empty_tx_body()?;
        self.writer.write_event(Event::End(BytesEnd::new("p:sp")))?;
        Ok(())
    }

    /// `<a:prstGeom>` with its adjust values.
    fn write_prst_geom(&mut self, prst: &str, adj: &[(String, i64)]) -> Result<()> {
        let mut prst_el = BytesStart::new("a:prstGeom");
        prst_el.push_attribute(("prst", prst));
        self.writer.write_event(Event::Start(prst_el))?;
        if !adj.is_empty() {
            self.writer
                .write_event(Event::Start(BytesStart::new("a:avLst")))?;
            for (guide, value) in adj {
                let fmla = format!("val {value}");
                let mut gd = BytesStart::new("a:gd");
                gd.push_attribute(("name", guide.as_str()));
                gd.push_attribute(("fmla", fmla.as_str()));
                self.writer.write_event(Event::Empty(gd))?;
            }
            self.writer
                .write_event(Event::End(BytesEnd::new("a:avLst")))?;
        } else {
            self.writer
                .write_event(Event::Empty(BytesStart::new("a:avLst")))?;
        }
        self.writer
            .write_event(Event::End(BytesEnd::new("a:prstGeom")))?;
        Ok(())
    }

    /// `<a:custGeom>` for `cmds`, with `origin` (SVG units) at the frame's top-left corner.
    fn write_cust_geom(
        &mut self,
        cmds: &[PathCmd],
        (min_x, min_y): (f64, f64),
        (emu_w, emu_h): (i64, i64),
    ) -> Result<()> {
        self.writer
            .write_event(Event::Start(BytesStart::new("a:custGeom")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("a:avLst")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("a:gdLst")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("a:ahLst")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("a:cxnLst")))?;
        let mut rect = BytesStart::new("a:rect");
        rect.push_attribute(("l", "l"));
        rect.push_attribute(("t", "t"));
        rect.push_attribute(("r", "r"));
        rect.push_attribute(("b", "b"));
        self.writer.write_event(Event::Empty(rect))?;

        self.writer
            .write_event(Event::Start(BytesStart::new("a:pathLst")))?;
        let w_str = emu_w.to_string();
        let h_str = emu_h.to_string();
        let mut path_el = BytesStart::new("a:path");
        path_el.push_attribute(("w", w_str.as_str()));
        path_el.push_attribute(("h", h_str.as_str()));
        self.writer.write_event(Event::Start(path_el))?;

        let view_box = self.view_box;
        let map_pt = |px: f64, py: f64| -> (i64, i64) {
            let rx = ((px - min_x) * view_box.scale_x()).round() as i64;
            let ry = ((py - min_y) * view_box.scale_y()).round() as i64;
            (rx.clamp(0, emu_w), ry.clamp(0, emu_h))
        };

        for cmd in cmds {
            match *cmd {
                PathCmd::MoveTo(x, y) => {
                    self.writer
                        .write_event(Event::Start(BytesStart::new("a:moveTo")))?;
                    self.write_pt(map_pt(x, y))?;
                    self.writer
                        .write_event(Event::End(BytesEnd::new("a:moveTo")))?;
                }
                PathCmd::LineTo(x, y) => {
                    self.writer
                        .write_event(Event::Start(BytesStart::new("a:lnTo")))?;
                    self.write_pt(map_pt(x, y))?;
                    self.writer
                        .write_event(Event::End(BytesEnd::new("a:lnTo")))?;
                }
                PathCmd::CubicTo(x1, y1, x2, y2, x, y) => {
                    self.writer
                        .write_event(Event::Start(BytesStart::new("a:cubicBezTo")))?;
                    self.write_pt(map_pt(x1, y1))?;
                    self.write_pt(map_pt(x2, y2))?;
                    self.write_pt(map_pt(x, y))?;
                    self.writer
                        .write_event(Event::End(BytesEnd::new("a:cubicBezTo")))?;
                }
                PathCmd::QuadTo(x1, y1, x, y) => {
                    self.writer
                        .write_event(Event::Start(BytesStart::new("a:quadBezTo")))?;
                    self.write_pt(map_pt(x1, y1))?;
                    self.write_pt(map_pt(x, y))?;
                    self.writer
                        .write_event(Event::End(BytesEnd::new("a:quadBezTo")))?;
                }
                PathCmd::Close => {
                    self.writer
                        .write_event(Event::Empty(BytesStart::new("a:close")))?;
                }
            }
        }

        self.writer
            .write_event(Event::End(BytesEnd::new("a:path")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("a:pathLst")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("a:custGeom")))?;
        Ok(())
    }

    fn emit_native_chart(&mut self, node: Node<'b, 'b>) -> Result<()> {
        let (spec, bounds) =
            crate::svg::parse_and_validate_chart_group(node).map_err(|msg| anyhow::anyhow!(msg))?;
        let chart_index = *self.next_chart_index;
        *self.next_chart_index += 1;
        let rel_id = format!("rId{}", 2000 + self.charts.len() + 1);
        let embedded = build_chart_assets(&spec, rel_id.clone(), chart_index)?;
        self.charts.push(embedded);

        let x = self.view_box.to_emu_x(bounds.x);
        let y = self.view_box.to_emu_y(bounds.y);
        let cx = self.view_box.to_emu_w(bounds.width).max(1);
        let cy = self.view_box.to_emu_h(bounds.height).max(1);

        let shape_id = self.alloc_id().to_string();
        let name = format!("Chart {chart_index}");

        self.writer
            .write_event(Event::Start(BytesStart::new("p:graphicFrame")))?;
        self.writer
            .write_event(Event::Start(BytesStart::new("p:nvGraphicFramePr")))?;
        self.write_c_nv_pr(&shape_id, &name)?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("p:cNvGraphicFramePr")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("p:nvPr")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:nvGraphicFramePr")))?;

        self.write_xfrm_tag(BytesStart::new("p:xfrm"), x, y, cx, cy)?;

        self.writer
            .write_event(Event::Start(BytesStart::new("a:graphic")))?;
        let (uri, tag, prefix) = if spec.chart_type.is_chartex() {
            (NS_CHARTEX, "cx:chart", "xmlns:cx")
        } else {
            (NS_CHART, "c:chart", "xmlns:c")
        };
        let mut gd = BytesStart::new("a:graphicData");
        gd.push_attribute(("uri", uri));
        self.writer.write_event(Event::Start(gd))?;
        let mut chart_el = BytesStart::new(tag);
        chart_el.push_attribute((prefix, uri));
        chart_el.push_attribute(("xmlns:r", NS_DOC_RELS));
        chart_el.push_attribute(("r:id", rel_id.as_str()));
        self.writer.write_event(Event::Empty(chart_el))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("a:graphicData")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("a:graphic")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:graphicFrame")))?;
        Ok(())
    }

    fn write_empty_tx_body(&mut self) -> Result<()> {
        self.writer
            .write_event(Event::Start(BytesStart::new("p:txBody")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("a:bodyPr")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("a:lstStyle")))?;
        self.writer
            .write_event(Event::Start(BytesStart::new("a:p")))?;
        let mut end_rpr = BytesStart::new("a:endParaRPr");
        end_rpr.push_attribute(("lang", "ja-JP"));
        end_rpr.push_attribute(("altLang", "en-US"));
        self.writer.write_event(Event::Empty(end_rpr))?;
        self.writer.write_event(Event::End(BytesEnd::new("a:p")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:txBody")))?;
        Ok(())
    }

    fn write_raw(&mut self, xml: &str) -> Result<()> {
        std::io::Write::write_all(self.writer.get_mut(), xml.as_bytes())?;
        Ok(())
    }

    /// A `data-pptx-replace-with="formula"` block: an Office Math text box, with the
    /// group's SVG preview as the fallback for readers without math.
    fn emit_native_formula(
        &mut self,
        node: Node<'b, 'b>,
        style: &StyleState,
        transform: Affine2D,
    ) -> Result<()> {
        let (spec, bounds) =
            crate::svg::math::parse_formula_group(node).map_err(|e| anyhow::anyhow!(e))?;
        let color = match &spec.color {
            Some(c) => c.clone(),
            None => style
                .effective_fill()
                .map_or_else(|| "000000".to_string(), Rgba::hex_rgb),
        };
        let omml = crate::svg::math::latex_to_omml(
            &spec.latex,
            &crate::svg::math::math_rpr(spec.font_size, &color),
        )
        .map_err(|e| anyhow::anyhow!(e))?;
        let (algn, jc) = match spec.align.as_deref() {
            Some("left") => ("l", "left"),
            Some("right") => ("r", "right"),
            _ => ("ctr", "center"),
        };
        let id = self.alloc_id();
        let name = quick_xml::escape::escape(
            spec.name
                .as_deref()
                .or(node.attribute("id"))
                .unwrap_or("Formula"),
        )
        .into_owned();
        self.write_raw(&format!(
            r#"<mc:AlternateContent xmlns:mc="{NS_MC}"><mc:Choice xmlns:a14="{NS_A14}" Requires="a14"><p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap="none" lIns="0" tIns="0" rIns="0" bIns="0" anchor="ctr"><a:noAutofit/></a:bodyPr><a:lstStyle/><a:p><a:pPr algn="{algn}"/><a14:m><m:oMathPara xmlns:m="{NS_MATH}"><m:oMathParaPr><m:jc m:val="{jc}"/></m:oMathParaPr>{omml}</m:oMathPara></a14:m></a:p></p:txBody></p:sp></mc:Choice><mc:Fallback>"#,
            self.view_box.to_emu_x(bounds.x),
            self.view_box.to_emu_y(bounds.y),
            self.view_box.to_emu_w(bounds.width).max(1),
            self.view_box.to_emu_h(bounds.height).max(1),
        ))?;
        for child in node.children().filter(|n| n.is_element()) {
            self.emit_node(child, style, transform)?;
        }
        self.write_raw("</mc:Fallback></mc:AlternateContent>")
    }

    /// `<a:hlinkClick>` for a registered link; slide jumps add the jump action.
    fn hlink_click(&self, rid: &str) -> BytesStart<'static> {
        let mut hlink = BytesStart::new("a:hlinkClick");
        hlink.push_attribute(("r:id", rid));
        if self
            .hyperlinks
            .iter()
            .any(|h| h.rel_id == rid && h.target_url.starts_with('#'))
        {
            hlink.push_attribute(("action", "ppaction://hlinksldjump"));
        }
        hlink
    }

    fn write_c_nv_pr(&mut self, id: &str, name: &str) -> Result<()> {
        let mut c_nv_pr = BytesStart::new("p:cNvPr");
        c_nv_pr.push_attribute(("id", id));
        c_nv_pr.push_attribute(("name", name));
        if let Some(ref rid) = self.active_link_rid {
            self.writer.write_event(Event::Start(c_nv_pr))?;
            let hlink = self.hlink_click(rid);
            self.writer.write_event(Event::Empty(hlink))?;
            self.writer
                .write_event(Event::End(BytesEnd::new("p:cNvPr")))?;
        } else {
            self.writer.write_event(Event::Empty(c_nv_pr))?;
        }
        Ok(())
    }

    fn write_nv_sp_pr(&mut self, id: &str, name: &str) -> Result<()> {
        self.writer
            .write_event(Event::Start(BytesStart::new("p:nvSpPr")))?;
        self.write_c_nv_pr(id, name)?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("p:cNvSpPr")))?;
        self.writer
            .write_event(Event::Empty(BytesStart::new("p:nvPr")))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("p:nvSpPr")))?;
        Ok(())
    }

    fn write_xfrm(&mut self, x: i64, y: i64, cx: i64, cy: i64) -> Result<()> {
        self.write_xfrm_tag(BytesStart::new("a:xfrm"), x, y, cx, cy)
    }

    /// Writes `<tag><a:off/><a:ext/></tag>`; `p:xfrm` for graphic frames, `a:xfrm` for shapes.
    fn write_xfrm_tag(
        &mut self,
        start: BytesStart<'_>,
        x: i64,
        y: i64,
        cx: i64,
        cy: i64,
    ) -> Result<()> {
        let tag = start.name().as_ref().to_string();
        let x_s = x.to_string();
        let y_s = y.to_string();
        let cx_s = cx.max(0).to_string();
        let cy_s = cy.max(0).to_string();

        self.writer.write_event(Event::Start(start))?;
        let mut off = BytesStart::new("a:off");
        off.push_attribute(("x", x_s.as_str()));
        off.push_attribute(("y", y_s.as_str()));
        self.writer.write_event(Event::Empty(off))?;
        let mut ext = BytesStart::new("a:ext");
        ext.push_attribute(("cx", cx_s.as_str()));
        ext.push_attribute(("cy", cy_s.as_str()));
        self.writer.write_event(Event::Empty(ext))?;
        self.writer.write_event(Event::End(BytesEnd::new(tag)))?;
        Ok(())
    }

    fn write_pt(&mut self, (x, y): (i64, i64)) -> Result<()> {
        let xs = x.to_string();
        let ys = y.to_string();
        let mut pt = BytesStart::new("a:pt");
        pt.push_attribute(("x", xs.as_str()));
        pt.push_attribute(("y", ys.as_str()));
        self.writer.write_event(Event::Empty(pt))?;
        Ok(())
    }

    /// Writes the fill for `paint` (solid, gradient, pattern or text picture); `false` if none.
    fn write_paint(&mut self, paint: &Paint, opacity: f64) -> Result<bool> {
        let Paint::Gradient(id) = paint else {
            return Ok(match solid_with_opacity(paint, opacity, 1.0) {
                Some(c) => {
                    self.write_solid_fill(c)?;
                    true
                }
                None => false,
            });
        };
        if let Some(grad) = self.gradients.get(id).cloned() {
            self.write_gradient_fill(&grad, opacity)?;
            return Ok(true);
        }
        match self.patterns.get(id).cloned() {
            Some(PatternDef::Preset { prst, fg, bg }) => {
                let mut patt = BytesStart::new("a:pattFill");
                patt.push_attribute(("prst", prst.as_str()));
                self.writer.write_event(Event::Start(patt))?;
                for (tag, c) in [("a:fgClr", fg), ("a:bgClr", bg)] {
                    self.writer
                        .write_event(Event::Start(BytesStart::new(tag)))?;
                    self.write_srgb(Rgba {
                        a: (c.a * opacity).clamp(0.0, 1.0),
                        ..c
                    })?;
                    self.writer.write_event(Event::End(BytesEnd::new(tag)))?;
                }
                self.writer
                    .write_event(Event::End(BytesEnd::new("a:pattFill")))?;
                Ok(true)
            }
            Some(PatternDef::TextImage { href, tile }) => {
                let (rel_id, _) = self.embed_image(&href)?;
                self.writer
                    .write_event(Event::Start(BytesStart::new("a:blipFill")))?;
                let mut blip = BytesStart::new("a:blip");
                blip.push_attribute(("r:embed", rel_id.as_str()));
                if opacity < 0.999 {
                    self.writer.write_event(Event::Start(blip))?;
                    let mut a = BytesStart::new("a:alphaModFix");
                    a.push_attribute((
                        "amt",
                        ((opacity * 100_000.0).round() as i64).to_string().as_str(),
                    ));
                    self.writer.write_event(Event::Empty(a))?;
                    self.writer
                        .write_event(Event::End(BytesEnd::new("a:blip")))?;
                } else {
                    self.writer.write_event(Event::Empty(blip))?;
                }
                if tile {
                    self.writer
                        .write_event(Event::Empty(BytesStart::new("a:tile")))?;
                } else {
                    self.writer
                        .write_event(Event::Start(BytesStart::new("a:stretch")))?;
                    self.writer
                        .write_event(Event::Empty(BytesStart::new("a:fillRect")))?;
                    self.writer
                        .write_event(Event::End(BytesEnd::new("a:stretch")))?;
                }
                self.writer
                    .write_event(Event::End(BytesEnd::new("a:blipFill")))?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn write_fill_and_stroke(&mut self, style: &StyleState, stroke_scale: f64) -> Result<()> {
        if !self.write_paint(&style.fill, style.fill_opacity * style.opacity)? {
            self.writer
                .write_event(Event::Empty(BytesStart::new("a:noFill")))?;
        }

        let gradient_stroke =
            matches!(style.stroke, Paint::Gradient(_)) && style.stroke_width > 0.0;
        if style.effective_stroke().is_some() || gradient_stroke {
            let emu_w = (style.stroke_width * stroke_scale * self.view_box.scale_x())
                .round()
                .max(1.0) as i64;
            let w_str = emu_w.to_string();
            let mut ln = BytesStart::new("a:ln");
            ln.push_attribute(("w", w_str.as_str()));
            if let Some(cap) = style.stroke_linecap.as_deref() {
                let cap_val = match cap {
                    "round" => "rnd",
                    "square" => "sq",
                    _ => "flat",
                };
                ln.push_attribute(("cap", cap_val));
            }
            self.writer.write_event(Event::Start(ln))?;
            self.write_paint(&style.stroke, style.stroke_opacity * style.opacity)?;

            match style
                .stroke_dasharray
                .as_deref()
                .and_then(|raw| parse_dasharray(raw, style.stroke_width).ok().flatten())
            {
                Some(Dash::Preset(val)) => {
                    let mut dash = BytesStart::new("a:prstDash");
                    dash.push_attribute(("val", val));
                    self.writer.write_event(Event::Empty(dash))?;
                }
                Some(Dash::Custom(pairs)) => {
                    self.writer
                        .write_event(Event::Start(BytesStart::new("a:custDash")))?;
                    for (d, sp) in pairs {
                        let mut ds = BytesStart::new("a:ds");
                        ds.push_attribute(("d", d.to_string().as_str()));
                        ds.push_attribute(("sp", sp.to_string().as_str()));
                        self.writer.write_event(Event::Empty(ds))?;
                    }
                    self.writer
                        .write_event(Event::End(BytesEnd::new("a:custDash")))?;
                }
                None => {}
            }
            let miter_lim = style
                .stroke_miterlimit
                .as_deref()
                .and_then(|raw| parse_miterlimit(raw).ok());
            match (style.stroke_linejoin.as_deref(), miter_lim) {
                (Some("round"), _) => self
                    .writer
                    .write_event(Event::Empty(BytesStart::new("a:round")))?,
                (Some("bevel"), _) => self
                    .writer
                    .write_event(Event::Empty(BytesStart::new("a:bevel")))?,
                (Some(_), lim) | (None, lim @ Some(_)) => {
                    let mut miter = BytesStart::new("a:miter");
                    miter.push_attribute(("lim", lim.unwrap_or(800_000).to_string().as_str()));
                    self.writer.write_event(Event::Empty(miter))?;
                }
                (None, None) => {}
            }
            for (tag, id) in [
                ("a:headEnd", style.marker_start.as_deref()),
                ("a:tailEnd", style.marker_end.as_deref()),
            ] {
                let Some(line_end) = id.and_then(|id| self.line_ends.get(id)) else {
                    continue;
                };
                let (w, len) = line_end.size_buckets(style.stroke_width);
                let mut el = BytesStart::new(tag);
                el.push_attribute(("type", line_end.kind));
                el.push_attribute(("w", w));
                el.push_attribute(("len", len));
                self.writer.write_event(Event::Empty(el))?;
            }

            self.writer.write_event(Event::End(BytesEnd::new("a:ln")))?;
        } else {
            self.writer
                .write_event(Event::Start(BytesStart::new("a:ln")))?;
            self.writer
                .write_event(Event::Empty(BytesStart::new("a:noFill")))?;
            self.writer.write_event(Event::End(BytesEnd::new("a:ln")))?;
        }
        if let Some(effect) = style.effect {
            self.write_effect(effect, stroke_scale)?;
        }

        Ok(())
    }

    /// The `filter` of `node`, or for an `<image>` that of a parent `<g>` holding only it.
    fn filter_effect(&self, node: Node<'_, '_>) -> Option<Effect> {
        let owner = if node.attribute("filter").is_none() && node.has_tag_name("image") {
            node.parent_element()
                .filter(|p| p.has_tag_name("g") && crate::svg::effect::is_filter_target(*p))?
        } else {
            node
        };
        let id = local_url_id(owner.attribute("filter")?)?;
        parse_filter(*self.id_map.get(id)?).ok()
    }

    /// `<a:effectLst>` with one outer shadow or glow; `scale` maps SVG units through transforms.
    fn write_effect(&mut self, effect: Effect, scale: f64) -> Result<()> {
        let emu = |v: f64| {
            ((v * scale * self.view_box.scale_x()).round() as i64)
                .max(0)
                .to_string()
        };
        self.writer
            .write_event(Event::Start(BytesStart::new("a:effectLst")))?;
        let tag = match effect.kind {
            EffectKind::Glow { rad } => {
                let mut glow = BytesStart::new("a:glow");
                glow.push_attribute(("rad", emu(rad).as_str()));
                self.writer.write_event(Event::Start(glow))?;
                "a:glow"
            }
            EffectKind::Shadow { blur, dist, dir } => {
                let mut shdw = BytesStart::new("a:outerShdw");
                // SVG stdDeviation is about half the visible blur extent.
                shdw.push_attribute(("blurRad", emu(blur * 2.0).as_str()));
                shdw.push_attribute(("dist", emu(dist).as_str()));
                let dir = ((dir * 60000.0).round() as i64 % 21_600_000).to_string();
                shdw.push_attribute(("dir", dir.as_str()));
                shdw.push_attribute(("algn", "ctr"));
                shdw.push_attribute(("rotWithShape", "0"));
                self.writer.write_event(Event::Start(shdw))?;
                "a:outerShdw"
            }
        };
        let (r, g, b) = effect.color;
        self.write_srgb(Rgba {
            r,
            g,
            b,
            a: effect.alpha.clamp(0.0, 1.0),
        })?;
        self.writer.write_event(Event::End(BytesEnd::new(tag)))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("a:effectLst")))?;
        Ok(())
    }

    fn write_solid_fill(&mut self, color: Rgba) -> Result<()> {
        self.writer
            .write_event(Event::Start(BytesStart::new("a:solidFill")))?;
        self.write_srgb(color)?;
        self.writer
            .write_event(Event::End(BytesEnd::new("a:solidFill")))?;
        Ok(())
    }

    /// `<a:srgbClr>` with an `<a:alpha>` child when the color is translucent.
    fn write_srgb(&mut self, color: Rgba) -> Result<()> {
        let hex = color.hex_rgb();
        let mut srgb = BytesStart::new("a:srgbClr");
        srgb.push_attribute(("val", hex.as_str()));
        if color.a >= 0.999 {
            self.writer.write_event(Event::Empty(srgb))?;
            return Ok(());
        }
        self.writer.write_event(Event::Start(srgb))?;
        let alpha_val = ((color.a * 100_000.0).round() as i64).clamp(0, 100_000);
        let alpha_str = alpha_val.to_string();
        let mut alpha = BytesStart::new("a:alpha");
        alpha.push_attribute(("val", alpha_str.as_str()));
        self.writer.write_event(Event::Empty(alpha))?;
        self.writer
            .write_event(Event::End(BytesEnd::new("a:srgbClr")))?;
        Ok(())
    }

    fn write_gradient_fill(&mut self, grad: &GradientDef, opacity_mul: f64) -> Result<()> {
        let stops = match grad {
            GradientDef::Linear { stops, .. } | GradientDef::Radial { stops, .. } => stops,
        };
        if stops.is_empty() {
            self.writer
                .write_event(Event::Empty(BytesStart::new("a:noFill")))?;
            return Ok(());
        }

        self.writer
            .write_event(Event::Start(BytesStart::new("a:gradFill")))?;
        self.writer
            .write_event(Event::Start(BytesStart::new("a:gsLst")))?;

        for stop in stops {
            let pos = (stop.offset.clamp(0.0, 1.0) * 100_000.0).round() as i64;
            let pos_str = pos.to_string();
            let mut gs = BytesStart::new("a:gs");
            gs.push_attribute(("pos", pos_str.as_str()));
            self.writer.write_event(Event::Start(gs))?;

            let mut color = stop.color;
            color.a = (color.a * opacity_mul).clamp(0.0, 1.0);
            self.write_srgb(color)?;

            self.writer.write_event(Event::End(BytesEnd::new("a:gs")))?;
        }

        self.writer
            .write_event(Event::End(BytesEnd::new("a:gsLst")))?;

        match grad {
            GradientDef::Linear {
                angle_60000th_deg, ..
            } => {
                let ang_str = angle_60000th_deg.to_string();
                let mut lin = BytesStart::new("a:lin");
                lin.push_attribute(("ang", ang_str.as_str()));
                lin.push_attribute(("scaled", "1"));
                self.writer.write_event(Event::Empty(lin))?;
            }
            GradientDef::Radial {
                focus: (fx, fy), ..
            } => {
                let mut path = BytesStart::new("a:path");
                path.push_attribute(("path", "circle"));
                self.writer.write_event(Event::Start(path))?;
                let pct = |v: f64| ((v.clamp(0.0, 1.0) * 100_000.0).round() as i64).to_string();
                let mut rect = BytesStart::new("a:fillToRect");
                rect.push_attribute(("l", pct(*fx).as_str()));
                rect.push_attribute(("t", pct(*fy).as_str()));
                rect.push_attribute(("r", pct(1.0 - fx).as_str()));
                rect.push_attribute(("b", pct(1.0 - fy).as_str()));
                self.writer.write_event(Event::Empty(rect))?;
                self.writer
                    .write_event(Event::End(BytesEnd::new("a:path")))?;
            }
        }

        self.writer
            .write_event(Event::End(BytesEnd::new("a:gradFill")))?;
        Ok(())
    }
}

fn parse_root_viewbox(root: Node<'_, '_>) -> ViewBox {
    if let Some(raw) = root.attribute("viewBox") {
        let nums: Vec<f64> = raw
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<f64>().ok())
            .collect();
        if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
            return ViewBox {
                min_x: nums[0],
                min_y: nums[1],
                width: nums[2],
                height: nums[3],
            };
        }
    }

    if let (Some(w), Some(h)) = (attr_f64(root, "width"), attr_f64(root, "height"))
        && w > 0.0
        && h > 0.0
    {
        return ViewBox {
            min_x: 0.0,
            min_y: 0.0,
            width: w,
            height: h,
        };
    }

    ViewBox::default_16_9()
}

fn attr_f64(node: Node<'_, '_>, name: &str) -> Option<f64> {
    node.attribute(name).and_then(parse_length)
}

fn parse_length(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    let num_str = trimmed
        .strip_suffix("px")
        .or_else(|| trimmed.strip_suffix("pt"))
        .unwrap_or(trimmed);
    let val = num_str.trim().parse::<f64>().ok()?;
    if trimmed.ends_with("pt") {
        Some(val * (4.0 / 3.0))
    } else {
        Some(val)
    }
}

fn parse_paint(raw: &str) -> Option<Paint> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("none") || trimmed.eq_ignore_ascii_case("transparent") {
        return Some(Paint::None);
    }
    if let Some(rest) = trimmed.strip_prefix("url(")
        && let Some(inner) = rest.strip_suffix(')')
    {
        let cleaned = inner.trim().trim_matches(|c| c == '\'' || c == '"');
        if let Some(id) = cleaned.strip_prefix('#')
            && !id.is_empty()
        {
            return Some(Paint::Gradient(id.to_string()));
        }
        return None;
    }
    let color = Color::from_str(trimmed).ok()?;
    Some(Paint::Solid(Rgba {
        r: color.red,
        g: color.green,
        b: color.blue,
        a: f64::from(color.alpha) / 255.0,
    }))
}

fn parse_transform_attr(node: Node<'_, '_>) -> Affine2D {
    let Some(raw) = node.attribute("transform") else {
        return Affine2D::identity();
    };

    let mut current = Affine2D::identity();
    for token in TransformListParser::from(raw).flatten() {
        let next = match token {
            TransformListToken::Matrix { a, b, c, d, e, f } => Affine2D { a, b, c, d, e, f },
            TransformListToken::Translate { tx, ty } => Affine2D {
                a: 1.0,
                b: 0.0,
                c: 0.0,
                d: 1.0,
                e: tx,
                f: ty,
            },
            TransformListToken::Scale { sx, sy } => Affine2D {
                a: sx,
                b: 0.0,
                c: 0.0,
                d: sy,
                e: 0.0,
                f: 0.0,
            },
            TransformListToken::Rotate { angle } => {
                let rad = angle.to_radians();
                let (sin, cos) = rad.sin_cos();
                Affine2D {
                    a: cos,
                    b: sin,
                    c: -sin,
                    d: cos,
                    e: 0.0,
                    f: 0.0,
                }
            }
            TransformListToken::SkewX { angle } => Affine2D {
                a: 1.0,
                b: 0.0,
                c: angle.to_radians().tan(),
                d: 1.0,
                e: 0.0,
                f: 0.0,
            },
            TransformListToken::SkewY { angle } => Affine2D {
                a: 1.0,
                b: angle.to_radians().tan(),
                c: 0.0,
                d: 1.0,
                e: 0.0,
                f: 0.0,
            },
        };
        current = current.multiply(next);
    }

    current
}

fn normalize_svg_path(d: &str, transform: Affine2D) -> Result<Vec<PathCmd>> {
    let mut cmds = Vec::new();
    let mut cx = 0.0;
    let mut cy = 0.0;
    let mut sx = 0.0;
    let mut sy = 0.0;
    let mut last_cubic_ctrl: Option<(f64, f64)> = None;
    let mut last_quad_ctrl: Option<(f64, f64)> = None;

    for segment in PathParser::from(d) {
        let segment = segment.context("failed to parse SVG path data")?;
        match segment {
            PathSegment::MoveTo { abs, x, y } => {
                let (nx, ny) = if abs { (x, y) } else { (cx + x, cy + y) };
                let (tx, ty) = transform.apply(nx, ny);
                cmds.push(PathCmd::MoveTo(tx, ty));
                cx = nx;
                cy = ny;
                sx = nx;
                sy = ny;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::LineTo { abs, x, y } => {
                let (nx, ny) = if abs { (x, y) } else { (cx + x, cy + y) };
                let (tx, ty) = transform.apply(nx, ny);
                cmds.push(PathCmd::LineTo(tx, ty));
                cx = nx;
                cy = ny;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::HorizontalLineTo { abs, x } => {
                let nx = if abs { x } else { cx + x };
                let (tx, ty) = transform.apply(nx, cy);
                cmds.push(PathCmd::LineTo(tx, ty));
                cx = nx;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::VerticalLineTo { abs, y } => {
                let ny = if abs { y } else { cy + y };
                let (tx, ty) = transform.apply(cx, ny);
                cmds.push(PathCmd::LineTo(tx, ty));
                cy = ny;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::CurveTo {
                abs,
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                let (ax1, ay1, ax2, ay2, ax, ay) = if abs {
                    (x1, y1, x2, y2, x, y)
                } else {
                    (cx + x1, cy + y1, cx + x2, cy + y2, cx + x, cy + y)
                };
                let (tx1, ty1) = transform.apply(ax1, ay1);
                let (tx2, ty2) = transform.apply(ax2, ay2);
                let (tx, ty) = transform.apply(ax, ay);
                cmds.push(PathCmd::CubicTo(tx1, ty1, tx2, ty2, tx, ty));
                last_cubic_ctrl = Some((ax2, ay2));
                last_quad_ctrl = None;
                cx = ax;
                cy = ay;
            }
            PathSegment::SmoothCurveTo { abs, x2, y2, x, y } => {
                let (ax1, ay1) = match last_cubic_ctrl {
                    Some((lx, ly)) => (2.0 * cx - lx, 2.0 * cy - ly),
                    None => (cx, cy),
                };
                let (ax2, ay2, ax, ay) = if abs {
                    (x2, y2, x, y)
                } else {
                    (cx + x2, cy + y2, cx + x, cy + y)
                };
                let (tx1, ty1) = transform.apply(ax1, ay1);
                let (tx2, ty2) = transform.apply(ax2, ay2);
                let (tx, ty) = transform.apply(ax, ay);
                cmds.push(PathCmd::CubicTo(tx1, ty1, tx2, ty2, tx, ty));
                last_cubic_ctrl = Some((ax2, ay2));
                last_quad_ctrl = None;
                cx = ax;
                cy = ay;
            }
            PathSegment::Quadratic { abs, x1, y1, x, y } => {
                let (ax1, ay1, ax, ay) = if abs {
                    (x1, y1, x, y)
                } else {
                    (cx + x1, cy + y1, cx + x, cy + y)
                };
                let (tx1, ty1) = transform.apply(ax1, ay1);
                let (tx, ty) = transform.apply(ax, ay);
                cmds.push(PathCmd::QuadTo(tx1, ty1, tx, ty));
                last_quad_ctrl = Some((ax1, ay1));
                last_cubic_ctrl = None;
                cx = ax;
                cy = ay;
            }
            PathSegment::SmoothQuadratic { abs, x, y } => {
                let (ax1, ay1) = match last_quad_ctrl {
                    Some((lx, ly)) => (2.0 * cx - lx, 2.0 * cy - ly),
                    None => (cx, cy),
                };
                let (ax, ay) = if abs { (x, y) } else { (cx + x, cy + y) };
                let (tx1, ty1) = transform.apply(ax1, ay1);
                let (tx, ty) = transform.apply(ax, ay);
                cmds.push(PathCmd::QuadTo(tx1, ty1, tx, ty));
                last_quad_ctrl = Some((ax1, ay1));
                last_cubic_ctrl = None;
                cx = ax;
                cy = ay;
            }
            PathSegment::EllipticalArc {
                abs,
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                x,
                y,
            } => {
                let (nx, ny) = if abs { (x, y) } else { (cx + x, cy + y) };
                for (c1, c2, end) in arc_to_cubics(
                    (cx, cy),
                    (nx, ny),
                    rx,
                    ry,
                    x_axis_rotation,
                    large_arc,
                    sweep,
                ) {
                    let (tx1, ty1) = transform.apply(c1.0, c1.1);
                    let (tx2, ty2) = transform.apply(c2.0, c2.1);
                    let (tx, ty) = transform.apply(end.0, end.1);
                    cmds.push(PathCmd::CubicTo(tx1, ty1, tx2, ty2, tx, ty));
                }
                cx = nx;
                cy = ny;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::ClosePath { .. } => {
                cmds.push(PathCmd::Close);
                cx = sx;
                cy = sy;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
        }
    }

    Ok(cmds)
}

#[allow(clippy::type_complexity)]
fn arc_to_cubics(
    start: (f64, f64),
    end: (f64, f64),
    mut rx: f64,
    mut ry: f64,
    x_axis_rotation_deg: f64,
    large_arc: bool,
    sweep: bool,
) -> Vec<((f64, f64), (f64, f64), (f64, f64))> {
    if (start.0 - end.0).abs() < 1e-9 && (start.1 - end.1).abs() < 1e-9 {
        return Vec::new();
    }
    rx = rx.abs();
    ry = ry.abs();
    if rx < 1e-9 || ry < 1e-9 {
        return vec![(start, end, end)];
    }

    let phi = x_axis_rotation_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();

    let dx2 = (start.0 - end.0) * 0.5;
    let dy2 = (start.1 - end.1) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = (rx2 * y1p2 + ry2 * x1p2).max(1e-12);
    let factor = (num / den).sqrt() * if large_arc == sweep { -1.0 } else { 1.0 };

    let cxp = factor * (rx * y1p / ry);
    let cyp = factor * (-ry * x1p / rx);

    let cx = cos_phi * cxp - sin_phi * cyp + (start.0 + end.0) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (start.1 + end.1) * 0.5;

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vec_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= 2.0 * PI;
    } else if sweep && dtheta < 0.0 {
        dtheta += 2.0 * PI;
    }

    let segments = (dtheta.abs() / (PI * 0.5)).ceil().max(1.0) as usize;
    let delta = dtheta / (segments as f64);
    let t = (4.0 / 3.0) * (delta * 0.25).tan();

    let mut out = Vec::with_capacity(segments);
    let mut angle = theta1;
    for _ in 0..segments {
        let next_angle = angle + delta;
        let (s1, c1) = angle.sin_cos();
        let (s2, c2) = next_angle.sin_cos();

        let p1 = (c1 - t * s1, s1 + t * c1);
        let p2 = (c2 + t * s2, s2 - t * c2);
        let p3 = (c2, s2);

        let to_world = |(px, py): (f64, f64)| -> (f64, f64) {
            let ex = rx * px;
            let ey = ry * py;
            (
                cos_phi * ex - sin_phi * ey + cx,
                sin_phi * ex + cos_phi * ey + cy,
            )
        };

        out.push((to_world(p1), to_world(p2), to_world(p3)));
        angle = next_angle;
    }

    out
}

fn vec_angle(ux: f64, uy: f64, vx: f64, vy: f64) -> f64 {
    let dot = ux * vx + uy * vy;
    let det = ux * vy - uy * vx;
    det.atan2(dot)
}

fn path_bounds(cmds: &[PathCmd]) -> Option<(f64, f64, f64, f64)> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    let mut include = |x: f64, y: f64| {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };

    for cmd in cmds {
        match *cmd {
            PathCmd::MoveTo(x, y) | PathCmd::LineTo(x, y) => include(x, y),
            PathCmd::QuadTo(x1, y1, x, y) => {
                include(x1, y1);
                include(x, y);
            }
            PathCmd::CubicTo(x1, y1, x2, y2, x, y) => {
                include(x1, y1);
                include(x2, y2);
                include(x, y);
            }
            PathCmd::Close => {}
        }
    }

    if min_x.is_finite() {
        Some((min_x, min_y, max_x, max_y))
    } else {
        None
    }
}

fn collect_gradients(root: Node<'_, '_>) -> HashMap<String, GradientDef> {
    let mut map = HashMap::new();

    for node in root.descendants().filter(|n| n.is_element()) {
        let tag = node.tag_name().name();
        if tag != "linearGradient" && tag != "radialGradient" {
            continue;
        }
        let Some(id) = node.attribute("id").filter(|s| !s.is_empty()) else {
            continue;
        };

        let stops = parse_gradient_stops(node);
        if stops.is_empty() {
            continue;
        }

        if tag == "linearGradient" {
            let x1 = parse_percent_or_unit(node.attribute("x1").unwrap_or("0%")).unwrap_or(0.0);
            let y1 = parse_percent_or_unit(node.attribute("y1").unwrap_or("0%")).unwrap_or(0.0);
            let x2 = parse_percent_or_unit(node.attribute("x2").unwrap_or("100%")).unwrap_or(1.0);
            let y2 = parse_percent_or_unit(node.attribute("y2").unwrap_or("0%")).unwrap_or(0.0);
            let mut deg = (y2 - y1).atan2(x2 - x1).to_degrees();
            if deg < 0.0 {
                deg += 360.0;
            }
            let angle_60000th_deg = ((deg * 60_000.0).round() as i64).rem_euclid(21_600_000);
            map.insert(
                id.to_string(),
                GradientDef::Linear {
                    angle_60000th_deg,
                    stops,
                },
            );
        } else {
            let unit = |a: &str, d: f64| {
                node.attribute(a)
                    .and_then(parse_percent_or_unit)
                    .unwrap_or(d)
            };
            let (cx, cy) = (unit("cx", 0.5), unit("cy", 0.5));
            let focus = (unit("fx", cx), unit("fy", cy));
            map.insert(id.to_string(), GradientDef::Radial { stops, focus });
        }
    }

    map
}

fn collect_patterns(root: Node<'_, '_>) -> HashMap<String, PatternDef> {
    root.descendants()
        .filter(|n| n.has_tag_name("pattern"))
        .filter_map(|n| {
            let id = n.attribute("id")?.to_string();
            if let Some(mode) = n.attribute("data-pptx-text-image-fill") {
                let img = n.children().find(|c| c.has_tag_name("image"))?;
                return Some((
                    id,
                    PatternDef::TextImage {
                        href: find_href_attr(img)?.to_string(),
                        tile: mode == "tile",
                    },
                ));
            }
            let color = |raw: Option<&str>| match raw.and_then(parse_paint) {
                Some(Paint::Solid(c)) => Some(c),
                _ => None,
            };
            let kids: Vec<_> = n.children().filter(|c| c.is_element()).collect();
            let bg_rect = kids.iter().find(|c| c.has_tag_name("rect"));
            let bg = color(n.attribute("data-pptx-bg"))
                .or_else(|| bg_rect.and_then(|r| color(r.attribute("fill"))))
                .unwrap_or(Rgba {
                    r: 255,
                    g: 255,
                    b: 255,
                    a: 1.0,
                });
            let fg = color(n.attribute("data-pptx-fg"))
                .or_else(|| {
                    kids.iter().filter(|c| Some(*c) != bg_rect).find_map(|c| {
                        color(c.attribute("stroke")).or_else(|| color(c.attribute("fill")))
                    })
                })
                .unwrap_or_else(Rgba::black);
            let prst = n
                .attribute("data-pptx-pattern")
                .unwrap_or("ltUpDiag")
                .to_string();
            Some((id, PatternDef::Preset { prst, fg, bg }))
        })
        .collect()
}

/// SVG text whitespace: line breaks and tabs become spaces; outside `xml:space="preserve"`,
/// runs of spaces collapse to one.
fn svg_whitespace(text: &str, preserve: bool) -> String {
    let spaced: String = text
        .chars()
        .map(|c| {
            if matches!(c, '\n' | '\r' | '\t') {
                ' '
            } else {
                c
            }
        })
        .collect();
    if preserve {
        return spaced;
    }
    let mut out = String::with_capacity(spaced.len());
    for c in spaced.chars() {
        if !(c == ' ' && out.ends_with(' ')) {
            out.push(c);
        }
    }
    out
}

/// A leading bullet glyph (`•`, `●`, `▪`, ...) and the text after it, for a native `a:buChar`.
fn split_bullet(text: &str) -> Option<(char, &str)> {
    let rest = text.trim_start();
    let mut chars = rest.chars();
    let c = chars.next()?;
    let glyph = match c {
        '·' | '•' => '•',
        '●' | '▪' | '■' | '◆' | '◇' | '◦' | '‣' => c,
        _ => return None,
    };
    let body = chars.as_str().trim_start();
    (!body.is_empty()).then_some((glyph, body))
}

fn parse_gradient_stops(grad_node: Node<'_, '_>) -> Vec<GradientStop> {
    let mut stops = Vec::new();
    for stop in grad_node
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "stop")
    {
        let offset = stop
            .attribute("offset")
            .and_then(parse_percent_or_unit)
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);

        let mut stop_color_raw = stop.attribute("stop-color").map(str::to_string);
        let mut stop_opacity = stop
            .attribute("stop-opacity")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(1.0);

        if let Some(style_attr) = stop.attribute("style") {
            for decl in style_attr.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    match k.trim() {
                        "stop-color" => stop_color_raw = Some(v.trim().to_string()),
                        "stop-opacity" => {
                            if let Ok(op) = v.trim().parse::<f64>() {
                                stop_opacity = op;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        let Some(color_str) = stop_color_raw else {
            continue;
        };
        let Ok(parsed) = Color::from_str(color_str.trim()) else {
            continue;
        };
        let color = Rgba {
            r: parsed.red,
            g: parsed.green,
            b: parsed.blue,
            a: (f64::from(parsed.alpha) / 255.0 * stop_opacity).clamp(0.0, 1.0),
        };
        stops.push(GradientStop { offset, color });
    }
    stops
}

fn parse_percent_or_unit(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if let Some(pct) = trimmed.strip_suffix('%') {
        pct.trim().parse::<f64>().ok().map(|v| v / 100.0)
    } else {
        trimmed.parse::<f64>().ok()
    }
}

fn parse_node_or_parent_bounds(node: Node<'_, '_>) -> Option<(f64, f64, f64, f64)> {
    [Some(node), node.parent_element()]
        .into_iter()
        .flatten()
        .find_map(crate::svg::pptx_bounds)
}

struct PreserveAspectRatio {
    is_none: bool,
    slice: bool,
    align_x: f64,
    align_y: f64,
}

fn parse_preserve_aspect_ratio(raw: Option<&str>) -> PreserveAspectRatio {
    let mut par = PreserveAspectRatio {
        is_none: false,
        slice: false,
        align_x: 0.5,
        align_y: 0.5,
    };
    let Some(s) = raw else {
        return par;
    };
    for token in s.split_whitespace() {
        if token == "none" {
            par.is_none = true;
        } else if token == "slice" {
            par.slice = true;
        } else if token == "meet" {
            par.slice = false;
        } else if token.starts_with('x') && token.len() == 8 {
            par.align_x = match &token[0..4] {
                "xMin" => 0.0,
                "xMax" => 1.0,
                _ => 0.5,
            };
            par.align_y = match &token[4..8] {
                "YMin" => 0.0,
                "YMax" => 1.0,
                _ => 0.5,
            };
        }
    }
    par
}

/// Probes pixel dimensions `(width, height)` from PNG, JPEG, or GIF headers without external crates.
fn probe_image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    // PNG: 8-byte signature + IHDR chunk (width at 16..20, height at 20..24)
    if bytes.len() >= 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
        return (w > 0 && h > 0).then_some((w, h));
    }
    // GIF: "GIF87a" / "GIF89a" + little-endian u16 width/height at 6..10
    if bytes.len() >= 10 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        let w = u32::from(u16::from_le_bytes(bytes[6..8].try_into().ok()?));
        let h = u32::from(u16::from_le_bytes(bytes[8..10].try_into().ok()?));
        return (w > 0 && h > 0).then_some((w, h));
    }
    // JPEG: scan SOF0..SOF3 markers (0xFF 0xC0..0xC3)
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            i += 2;
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if matches!(marker, 0x01 | 0xD0..=0xD8) {
                continue;
            }
            if i + 2 > bytes.len() {
                break;
            }
            let seg_len = usize::from(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
            if seg_len < 2 || i + seg_len > bytes.len() {
                break;
            }
            if matches!(marker, 0xC0..=0xC3) && seg_len >= 7 {
                let h = u32::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
                let w = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
                return (w > 0 && h > 0).then_some((w, h));
            }
            i += seg_len;
        }
    }
    None
}

fn decode_image_source(
    href: &str,
    allowed_base_dir: Option<&Path>,
) -> Result<(Vec<u8>, &'static str, &'static str)> {
    if let Some(rest) = href.strip_prefix("data:") {
        let Some((meta, payload)) = rest.split_once(',') else {
            bail!("invalid data URI in <image>");
        };
        let meta_lower = meta.to_ascii_lowercase();
        if !meta_lower.contains(";base64") {
            bail!("only base64-encoded data URIs are supported in <image>");
        }
        let (ext, mime) = if meta_lower.starts_with("image/png") {
            ("png", "image/png")
        } else if meta_lower.starts_with("image/jpeg") || meta_lower.starts_with("image/jpg") {
            ("jpeg", "image/jpeg")
        } else if meta_lower.starts_with("image/gif") {
            ("gif", "image/gif")
        } else {
            bail!("unsupported image MIME type in data URI: {meta}");
        };

        let cleaned: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes = BASE64_STANDARD
            .decode(cleaned)
            .context("failed to decode base64 image data")?;
        return Ok((bytes, ext, mime));
    }

    let Some(base_dir) = allowed_base_dir else {
        bail!("local image file references are disabled without a project_dir boundary: {href}");
    };
    let canonical_base = base_dir
        .canonicalize()
        .with_context(|| format!("failed to resolve project_dir: {}", base_dir.display()))?;

    let path_str = href.strip_prefix("file://").unwrap_or(href);
    let candidate = Path::new(path_str);
    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        canonical_base.join(candidate)
    };
    let canonical_target = resolved
        .canonicalize()
        .with_context(|| format!("failed to resolve image file: {}", resolved.display()))?;
    if !canonical_target.starts_with(&canonical_base) {
        bail!(
            "image path escapes allowed project_dir boundary: {}",
            canonical_target.display()
        );
    }

    let bytes = std::fs::read(&canonical_target)
        .with_context(|| format!("failed to read image file: {}", canonical_target.display()))?;
    let ext_lower = canonical_target
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    let (ext, mime) = match ext_lower.as_deref() {
        Some("png") => ("png", "image/png"),
        Some("jpg") | Some("jpeg") => ("jpeg", "image/jpeg"),
        Some("gif") => ("gif", "image/gif"),
        other => bail!("unsupported image file extension: {other:?}"),
    };
    Ok((bytes, ext, mime))
}

fn collect_nodes_by_id<'b>(root: Node<'b, 'b>) -> HashMap<String, Node<'b, 'b>> {
    let mut map = HashMap::new();
    for node in root.descendants().filter(|n| n.is_element()) {
        if let Some(id) = node.attribute("id").filter(|s| !s.is_empty()) {
            map.insert(id.to_string(), node);
        }
    }
    map
}

fn find_href_attr<'b>(node: Node<'b, 'b>) -> Option<&'b str> {
    node.attributes()
        .find(|a| a.name() == "href")
        .map(|a| a.value().trim())
        .filter(|v| !v.is_empty())
}

fn estimate_text_width_px(text: &str, font_px: f64) -> f64 {
    text.chars()
        .map(|ch| {
            if ch.is_ascii() {
                font_px * 0.62
            } else {
                font_px * 1.02
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_gradients_and_embedded_data_uri_image() {
        // 1x1 red PNG
        const TINY_PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";
        let svg = format!(
            r##"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <defs>
                <linearGradient id="bgGrad" x1="0%" y1="0%" x2="100%" y2="100%">
                  <stop offset="0%" stop-color="#1E3A8A"/>
                  <stop offset="100%" stop-color="#38BDF8" stop-opacity="0.75"/>
                </linearGradient>
                <radialGradient id="glow">
                  <stop offset="0%" stop-color="#FDE047"/>
                  <stop offset="100%" stop-color="#F97316"/>
                </radialGradient>
              </defs>
              <rect x="0" y="0" width="1280" height="720" fill="url(#bgGrad)"/>
              <circle cx="960" cy="360" r="140" fill="url(#glow)"/>
              <image id="logo" x="100" y="100" width="200" height="200" href="data:image/png;base64,{TINY_PNG_B64}"/>
            </svg>
            "##
        );

        let converted = svg_to_slide(&svg, 1, None, false, &mut 1).expect("convert slide");
        let xml = String::from_utf8(converted.xml).expect("utf-8 xml");

        assert!(xml.contains("<a:gradFill>"));
        assert!(xml.contains(r#"<a:lin ang="2700000" scaled="1"/>"#));
        assert!(xml.contains(r#"<a:path path="circle">"#));
        assert!(xml.contains(r#"val="1E3A8A""#));
        assert!(xml.contains(r#"val="75000""#));
        assert!(xml.contains("<p:pic>"));
        assert!(xml.contains(r#"r:embed="rId11""#));

        assert_eq!(converted.images.len(), 1);
        assert_eq!(converted.images[0].rel_id, "rId11");
        assert_eq!(converted.images[0].media_name, "slide1_img1.png");
        assert!(converted.images[0].bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn converts_basic_shapes_path_and_text_to_drawingml() {
        let svg = r##"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <rect id="bg" x="0" y="0" width="1280" height="720" fill="#0F172A"/>
              <rect id="card" x="80" y="120" width="500" height="240" rx="16" fill="#1E293B" stroke="#38BDF8" stroke-width="3"/>
              <circle id="dot" cx="900" cy="240" r="80" fill="#F97316" fill-opacity="0.8"/>
              <ellipse id="oval" cx="900" cy="500" rx="120" ry="60" fill="#22C55E"/>
              <line id="divider" x1="80" y1="420" x2="580" y2="420" stroke="#94A3B8" stroke-width="2" stroke-dasharray="6,4"/>
              <polygon id="tri" points="100,500 180,620 20,620" fill="#EAB308"/>
              <path id="curve" d="M 240 520 C 300 460, 420 460, 480 520 Z" fill="#A855F7"/>
              <g transform="translate(80, 40)">
                <text id="title" x="0" y="40" font-size="36" font-weight="bold" fill="#FFFFFF">
                  <tspan>rust-pptx Demo</tspan>
                </text>
              </g>
            </svg>
        "##;

        let xml_bytes = svg_to_slide(svg, 1, None, false, &mut 1)
            .expect("convert svg to slide xml")
            .xml;
        let xml = String::from_utf8(xml_bytes).expect("utf-8 xml");

        assert!(xml.contains(r#"prst="rect""#));
        assert!(xml.contains(r#"prst="roundRect""#));
        assert!(xml.contains(r#"prst="ellipse""#));
        assert!(xml.contains("<a:custGeom>"));
        assert!(xml.contains("<a:cubicBezTo>"));
        assert!(xml.contains(r#"txBox="1""#));
        assert!(xml.contains("rust-pptx Demo"));
        assert!(xml.contains(r#"val="0F172A""#));
        assert!(xml.contains(r#"val="38BDF8""#));
        assert!(xml.contains(r#"val="80000""#));
        // 6,4 is not a preset pattern: it becomes a custom dash relative to the 2px width.
        assert!(xml.contains(r#"<a:custDash><a:ds d="300000" sp="200000"/></a:custDash>"#));
    }

    #[test]
    fn converts_preset_shapes_with_adjustments_rotation_mirror_and_connectors() {
        let svg = r##"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <defs><marker id="tri" orient="auto" markerWidth="4" markerHeight="4"><polygon points="0,0 10,5 0,10" fill="#1E3A8A"/></marker></defs>
              <rect id="c1" data-pptx-preset="chevron" x="100" y="100" width="240" height="120" fill="#2563EB" data-pptx-adj="adj=40%"/>
              <rect id="c2" data-pptx-preset="chevron" x="420" y="100" width="240" height="120" fill="#2563EB" transform="rotate(30 540 160)"/>
              <g transform="translate(1060 100) scale(-1 1)"><rect id="m" data-pptx-preset="rightArrow" x="0" y="0" width="240" height="120" fill="#F97316"/></g>
              <rect id="k" data-pptx-preset="bentConnector3" x="420" y="340" width="300" height="200" fill="none" stroke="#1E3A8A" stroke-width="3" marker-end="url(#tri)"/>
            </svg>
        "##;
        assert!(crate::svg::validate_svg(svg).valid);
        let xml =
            String::from_utf8(svg_to_slide(svg, 1, None, false, &mut 1).unwrap().xml).unwrap();

        assert!(xml.contains(r#"<a:prstGeom prst="chevron"><a:avLst><a:gd name="adj" fmla="val 40000"/></a:avLst></a:prstGeom>"#));
        assert!(xml.contains(r#"<a:xfrm rot="1800000"><a:off x="4000500" y="952500"/><a:ext cx="2286000" cy="1143000"/>"#));
        assert!(xml.contains(r#"<a:xfrm flipH="1"><a:off x="7810500" y="952500"/>"#));
        assert!(xml.contains(r#"<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="5" name="k"/><p:cNvCxnSpPr/>"#));
        assert!(
            xml.contains(
                r#"<a:tailEnd type="triangle" w="lg" len="lg"/></a:ln></p:spPr></p:cxnSp>"#
            )
        );
        // The preview paths are not exported as extra shapes.
        assert!(!xml.contains("<a:custGeom>"));
    }

    #[test]
    fn converts_image_clip_paths_to_picture_geometry() {
        // 2x1 PNG, so the 100x100 slice image crops 25% on each side.
        const PNG_2X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAEElEQVR4nGP4z8DAwMDAAAAOAQEArcYnBQAAAABJRU5ErkJggg==";
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <defs>
                <clipPath id="circle"><circle cx="50" cy="50" r="50"/></clipPath>
                <clipPath id="hex" data-pptx-preset="hexagon" data-pptx-frame="200 0 100 100"/>
                <clipPath id="over"><ellipse cx="400" cy="50" rx="80" ry="40"/></clipPath>
              </defs>
              <image href="data:image/png;base64,{PNG_2X1}" x="0" y="0" width="100" height="100" preserveAspectRatio="xMidYMid slice" clip-path="url(#circle)"/>
              <image href="data:image/png;base64,{PNG_2X1}" x="200" y="0" width="100" height="100" preserveAspectRatio="none" clip-path="url(#hex)"/>
              <image href="data:image/png;base64,{PNG_2X1}" x="350" y="0" width="100" height="100" preserveAspectRatio="none" clip-path="url(#over)"/>
            </svg>"##
        );
        assert!(crate::svg::validate_svg(&svg).valid);
        let xml =
            String::from_utf8(svg_to_slide(&svg, 1, None, false, &mut 1).unwrap().xml).unwrap();
        assert!(xml.contains(r#"<a:srcRect l="25000" r="25000"/>"#));
        assert!(xml.contains(r#"<a:prstGeom prst="ellipse">"#));
        assert!(xml.contains(r#"<a:prstGeom prst="hexagon"><a:avLst/></a:prstGeom>"#));
        // The overhanging ellipse is cut to the image: frame x = 350, custom outline.
        assert!(xml.contains(r#"<a:off x="3333750" y="95250"/>"#));
        assert_eq!(xml.matches("<a:custGeom>").count(), 1);
    }

    #[test]
    fn converts_text_decoration_spacing_bullets_and_pattern_fills() {
        let svg = r##"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <defs>
                <linearGradient id="tg"><stop offset="0" stop-color="#2563EB"/><stop offset="1" stop-color="#DB2777"/></linearGradient>
                <radialGradient id="focal" fx="0.25" fy="0.3"><stop offset="0" stop-color="#FFFFFF"/><stop offset="1" stop-color="#1E3A8A"/></radialGradient>
                <pattern id="hatch" data-pptx-pattern="wdUpDiag" width="8" height="8"><rect width="8" height="8" fill="#FEF3C7"/><path d="M0 8 L8 0" stroke="#B45309"/></pattern>
              </defs>
              <text x="60" y="90" font-size="40" fill="url(#tg)" letter-spacing="8">Title</text>
              <text x="60" y="220" font-size="32">mc<tspan baseline-shift="super">2</tspan> <tspan text-decoration="underline line-through">x</tspan></text>
              <text x="60" y="350" font-size="44" fill="none" stroke="#1E3A8A" stroke-width="2">OUT</text>
              <text x="60" y="420" font-size="20">  •  Bullet
                 text</text>
              <text x="60" y="500" font-size="20" xml:space="preserve">A    B</text>
              <circle cx="900" cy="200" r="140" fill="url(#focal)"/>
              <rect x="760" y="400" width="280" height="200" fill="url(#hatch)" stroke="url(#tg)" stroke-width="8"/>
            </svg>
        "##;
        assert!(crate::svg::validate_svg(svg).valid);
        let xml =
            String::from_utf8(svg_to_slide(svg, 1, None, false, &mut 1).unwrap().xml).unwrap();
        assert!(xml.contains(r#"sz="3000" spc="600"><a:gradFill>"#));
        assert!(xml.contains(r#"baseline="30000""#));
        assert!(xml.contains(r#"u="sng" strike="sngStrike""#));
        assert!(xml.contains(r#"<a:ln w="19050"><a:solidFill><a:srgbClr val="1E3A8A"/></a:solidFill></a:ln><a:noFill/>"#));
        assert!(xml.contains(r#"<a:pPr algn="l" marL="114300" indent="-114300"><a:buClr><a:srgbClr val="000000"/></a:buClr><a:buChar char="•"/></a:pPr>"#));
        assert!(xml.contains("<a:t>Bullet text</a:t>"));
        assert!(xml.contains("<a:t>A    B</a:t>"));
        assert!(xml.contains(r#"<a:fillToRect l="25000" t="30000" r="75000" b="70000"/>"#));
        assert!(xml.contains(r#"<a:pattFill prst="wdUpDiag"><a:fgClr><a:srgbClr val="B45309"/></a:fgClr><a:bgClr><a:srgbClr val="FEF3C7"/></a:bgClr></a:pattFill>"#));
        assert!(xml.contains(r#"<a:ln w="76200"><a:gradFill>"#));

        let bad = svg.replace("wdUpDiag", "stripes");
        assert!(!crate::svg::validate_svg(&bad).valid);
    }

    #[test]
    fn converts_line_end_markers_dash_presets_and_miter_limit() {
        let svg = r##"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <defs>
                <marker id="tri" orient="auto-start-reverse" markerWidth="4" markerHeight="4"><polygon points="0,0 10,5 0,10" fill="#334155"/></marker>
                <marker id="open" orient="auto" markerWidth="3" markerHeight="3"><path d="M0 0 L10 5 L0 10" fill="none" stroke="#334155"/></marker>
                <marker id="dot" orient="auto" markerWidth="2" markerHeight="2"><circle cx="5" cy="5" r="5" fill="#334155"/></marker>
                <marker id="dia" orient="auto" markerWidth="4" markerHeight="2"><polygon points="0,5 5,0 10,5 5,10" fill="#334155"/></marker>
                <marker id="stl" orient="auto"><polygon points="0,0 10,5 0,10 3,5" fill="#334155"/></marker>
              </defs>
              <g stroke="#334155" stroke-width="2" fill="none">
                <line id="a" x1="100" y1="100" x2="400" y2="100" marker-start="url(#tri)" marker-end="url(#open)"/>
                <path id="b" d="M100 200 L400 260" marker-end="url(#dot)" stroke-dasharray="16 6 2 6" stroke-linejoin="miter" stroke-miterlimit="4"/>
                <polyline id="c" points="100,300 200,350 300,300" marker-start="url(#dia)" marker-end="url(#stl)" stroke-dasharray="2,2,6,2"/>
                <line id="plain" x1="100" y1="400" x2="400" y2="400"/>
              </g>
            </svg>
        "##;
        assert!(crate::svg::validate_svg(svg).valid);
        let xml =
            String::from_utf8(svg_to_slide(svg, 1, None, false, &mut 1).unwrap().xml).unwrap();

        assert!(xml.contains(r#"<a:headEnd type="triangle" w="lg" len="lg"/><a:tailEnd type="arrow" w="med" len="med"/>"#));
        assert!(xml.contains(r#"<a:prstDash val="lgDashDot"/><a:miter lim="400000"/><a:tailEnd type="oval" w="sm" len="sm"/>"#));
        assert!(xml.contains(r#"<a:custDash><a:ds d="100000" sp="100000"/><a:ds d="300000" sp="100000"/></a:custDash><a:headEnd type="diamond" w="sm" len="lg"/><a:tailEnd type="stealth" w="med" len="med"/>"#));
        // Markers are not inherited: only the three marked shapes get line ends.
        assert_eq!(xml.matches("<a:headEnd").count(), 2);
        assert_eq!(xml.matches("<a:tailEnd").count(), 3);
    }

    #[test]
    fn converts_use_hyperlinks_rotated_ellipse_cjk_width_and_positioned_tspan() {
        let svg = r##"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <defs>
                <rect id="badge" width="120" height="40" rx="8" fill="#FF6422"/>
                <g id="loopA"><use href="#loopB"/></g>
                <g id="loopB"><use href="#loopA"/></g>
              </defs>
              <use href="#badge" x="100" y="50"/>
              <use href="#loopA"/>
              <a href="https://example.com/docs">
                <rect id="linkBtn" x="260" y="50" width="180" height="44" fill="#1E293B"/>
              </a>
              <ellipse id="rotOval" cx="640" cy="360" rx="120" ry="50" transform="rotate(30 640 360)" fill="#38BDF8"/>
              <text id="jpTitle" x="80" y="200" font-size="32" fill="#FFFFFF">日本語タイトル設計確認</text>
              <text id="multiCol" x="80" y="300" font-size="20" fill="#FFFFFF">
                <tspan x="80" y="300">Col A</tspan>
                <tspan x="420" y="300">Col B</tspan>
              </text>
            </svg>
        "##;

        let converted = svg_to_slide(svg, 1, None, false, &mut 1).expect("convert slide");
        let xml = String::from_utf8(converted.xml).expect("utf-8 xml");

        // <use> expanded badge at x=100 -> 952500 EMU
        assert!(xml.contains(r#"name="badge""#));
        assert!(xml.contains(r#"x="952500""#));

        // <a href> emitted hlinkClick and external hyperlink record
        assert_eq!(converted.hyperlinks.len(), 1);
        assert_eq!(
            converted.hyperlinks[0].target_url,
            "https://example.com/docs"
        );
        assert!(xml.contains(&format!(
            r#"<a:hlinkClick r:id="{}"/>"#,
            converted.hyperlinks[0].rel_id
        )));

        // Rotated ellipse emitted as cubic Bezier custom geometry instead of axis-aligned preset
        assert!(xml.contains(r#"name="rotOval""#));
        assert!(xml.contains("<a:cubicBezTo>"));

        // CJK text width estimation > ASCII equivalent (10 chars * 32px * 1.02 + pad > 320px)
        let jp_w = estimate_text_width_px("日本語タイトル設計確認", 32.0);
        let en_w = estimate_text_width_px("ABCDEFGHIJ", 32.0);
        assert!(jp_w > en_w * 1.5);

        // Positioned <tspan x="420"> emitted as independent text box
        assert!(xml.contains(r#"name="multiCol_span1""#));
        assert!(xml.contains("Col A"));
        assert!(xml.contains("Col B"));
    }

    #[test]
    fn converts_image_slice_crop_bounds_frame_bundled_icon_and_native_table() {
        const TINY_PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <image id="heroPhoto" x="64" y="48" width="400" height="100" preserveAspectRatio="xMidYMid slice" href="data:image/png;base64,{TINY_PNG}"/>
              <g data-pptx-placeholder="title" data-pptx-bounds="64 180 900 80">
                <text id="boundTitle" x="64" y="232" font-size="36" fill="#18181B">Bounded Slot Title</text>
              </g>
              <use href="#icon-shield" x="1020" y="180" width="48" height="48" stroke="#18181B" stroke-width="2"/>
              <g id="cmpTable" data-pptx-replace-with="table" data-x="64" data-y="300" data-width="1152" data-height="320">
                <metadata type="application/json">
                  {{"headers":["Metric","Before","After"],"rows":[["Build","120s","8s"],["Repair","Yes","Zero"]]}}
                </metadata>
                <rect x="64" y="300" width="1152" height="320" fill="#F4F4F5"/>
              </g>
            </svg>"##
        );

        let report = crate::svg::validate_svg(&svg);
        assert!(report.valid, "unexpected errors: {:?}", report.errors);

        let converted = svg_to_slide(&svg, 1, None, false, &mut 1).expect("convert phase12 svg");
        let xml = String::from_utf8(converted.xml).expect("utf8 xml");

        // 1. 1x1 PNG in 400x100 slice box produces vertical <a:srcRect t=... b=...>
        assert!(xml.contains("<a:srcRect "), "expected srcRect in: {xml}");
        // 2. data-pptx-bounds sets wrap="square" on bounded text box
        assert!(xml.contains(r#"wrap="square""#));
        // 3. Bundled #icon-shield expanded into DrawingML custom geometry
        assert!(xml.contains("<a:custGeom>"));
        // 4. Native PowerPoint table emitted
        assert!(xml.contains("http://schemas.openxmlformats.org/drawingml/2006/table"));
        assert!(xml.contains("<a:tbl>"));
        assert!(xml.contains("Before"));
        assert!(xml.contains("Zero"));

        // Full PPTX package + postflight verification passes cleanly
        let pptx = crate::pptx::build_pptx_from_svgs(
            &[crate::pptx::SlideInput {
                svg,
                speaker_notes: None,
            }],
            None,
            false,
        )
        .expect("build pptx with phase12 features");
        assert!(pptx.starts_with(b"PK\x03\x04"));

        // Bounds overflow warning triggers when text exceeds data-pptx-bounds
        let overflow_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
          <g data-pptx-bounds="64 64 120 40">
            <text x="64" y="96" font-size="24" fill="#18181B">This text is way too long for a 120px bounds box</text>
          </g>
        </svg>"##;
        let overflow_report = crate::svg::validate_svg(overflow_svg);
        assert!(overflow_report.valid);
        assert!(
            overflow_report
                .warnings
                .iter()
                .any(|w| w.code == "bounds_overflow"),
            "expected bounds_overflow warning, got: {:?}",
            overflow_report.warnings
        );
    }
}
