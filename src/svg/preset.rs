//! The 187 DrawingML preset shapes (`a:prstGeom`): a guide-formula evaluator over the vendored
//! ECMA definitions (via Apache POI, see `assets/presets/NOTICE.md`), used to validate
//! `data-pptx-preset` shapes and to draw their SVG preview paths.
//!
//! Authoring forms (both expand in place to the canonical group):
//! - shorthand `<rect data-pptx-preset="chevron" x y width height data-pptx-adj="adj=30000" .../>`
//! - canonical `<g data-pptx-preset="chevron" data-pptx-frame="x y w h" ...><path .../></g>`,
//!   whose child paths are regenerated from the metadata on every expansion.
//!
//! ppt-master's expanded `<g data-pptx-authoring="preset" data-pptx-prst ... data-pptx-av-*>` form
//! is read as is (its children are already a preview).

use std::collections::HashMap;
use std::f64::consts::PI;
use std::fmt::Write as _;
use std::sync::OnceLock;

use roxmltree::{Document, Node};

const DEFINITIONS_XML: &str = include_str!("../../assets/presets/presetShapeDefinitions.xml");

/// One `a:path` of a preset.
#[derive(Debug, Clone)]
struct PathDef {
    w: Option<f64>,
    h: Option<f64>,
    fill: FillMode,
    stroke: bool,
    cmds: Vec<CmdDef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillMode {
    None,
    Norm,
    Lighten,
    LightenLess,
    Darken,
    DarkenLess,
}

#[derive(Debug, Clone)]
enum CmdDef {
    MoveTo(String, String),
    LnTo(String, String),
    ArcTo {
        wr: String,
        hr: String,
        st: String,
        sw: String,
    },
    QuadBezTo([(String, String); 2]),
    CubicBezTo([(String, String); 3]),
    Close,
}

#[derive(Debug, Clone)]
struct ShapeDef {
    /// Adjust guides with their default formulas, in order.
    av: Vec<(String, String)>,
    gd: Vec<(String, String)>,
    paths: Vec<PathDef>,
}

fn definitions() -> &'static HashMap<String, ShapeDef> {
    static DEFS: OnceLock<HashMap<String, ShapeDef>> = OnceLock::new();
    DEFS.get_or_init(|| {
        let doc = Document::parse(DEFINITIONS_XML).expect("vendored preset definitions parse");
        doc.root_element()
            .children()
            .filter(Node::is_element)
            .map(|shape| (shape.tag_name().name().to_string(), parse_shape(shape)))
            .collect()
    })
}

fn guides(parent: Option<Node<'_, '_>>) -> Vec<(String, String)> {
    parent
        .into_iter()
        .flat_map(|p| p.children().filter(|n| n.has_tag_name("gd")))
        .filter_map(|gd| Some((gd.attribute("name")?.into(), gd.attribute("fmla")?.into())))
        .collect()
}

fn pts<const N: usize>(node: Node<'_, '_>) -> [(String, String); N] {
    let all: Vec<(String, String)> = node
        .children()
        .filter(|n| n.has_tag_name("pt"))
        .map(|p| {
            (
                p.attribute("x").unwrap_or("0").into(),
                p.attribute("y").unwrap_or("0").into(),
            )
        })
        .collect();
    std::array::from_fn(|i| all.get(i).cloned().unwrap_or(("0".into(), "0".into())))
}

fn parse_shape(shape: Node<'_, '_>) -> ShapeDef {
    let child = |name: &str| shape.children().find(|n| n.has_tag_name(name));
    let paths = child("pathLst")
        .into_iter()
        .flat_map(|l| l.children().filter(|n| n.has_tag_name("path")))
        .map(|p| PathDef {
            w: p.attribute("w").and_then(|v| v.parse().ok()),
            h: p.attribute("h").and_then(|v| v.parse().ok()),
            fill: match p.attribute("fill").unwrap_or("norm") {
                "none" => FillMode::None,
                "lighten" => FillMode::Lighten,
                "lightenLess" => FillMode::LightenLess,
                "darken" => FillMode::Darken,
                "darkenLess" => FillMode::DarkenLess,
                _ => FillMode::Norm,
            },
            stroke: !matches!(p.attribute("stroke"), Some("0" | "false")),
            cmds: p
                .children()
                .filter(Node::is_element)
                .filter_map(|c| {
                    Some(match c.tag_name().name() {
                        "moveTo" => {
                            let [(x, y)] = pts(c);
                            CmdDef::MoveTo(x, y)
                        }
                        "lnTo" => {
                            let [(x, y)] = pts(c);
                            CmdDef::LnTo(x, y)
                        }
                        "arcTo" => CmdDef::ArcTo {
                            wr: c.attribute("wR")?.into(),
                            hr: c.attribute("hR")?.into(),
                            st: c.attribute("stAng")?.into(),
                            sw: c.attribute("swAng")?.into(),
                        },
                        "quadBezTo" => CmdDef::QuadBezTo(pts(c)),
                        "cubicBezTo" => CmdDef::CubicBezTo(pts(c)),
                        "close" => CmdDef::Close,
                        _ => return None,
                    })
                })
                .collect(),
        })
        .collect();
    ShapeDef {
        av: guides(child("avLst")),
        gd: guides(child("gdLst")),
        paths,
    }
}

/// The registry's own `'static` spelling of a preset name.
pub fn static_name(name: &str) -> Option<&'static str> {
    definitions().get_key_value(name).map(|(k, _)| k.as_str())
}

/// Whether `name` is one of the 187 registered `ST_ShapeType` values.
pub fn is_preset(name: &str) -> bool {
    definitions().contains_key(name)
}

/// Connector-family presets, written as `p:cxnSp` rather than `p:sp`.
pub fn is_connector(name: &str) -> bool {
    name == "straightConnector1"
        || name.starts_with("bentConnector")
        || name.starts_with("curvedConnector")
}

/// Parses `data-pptx-adj="adj1=50000; adj2=25%; adj3=45deg"` into validated `(guide, value)`
/// pairs: raw integers or `val N` are DrawingML units, `%` is ×1000, `deg` ×60000.
pub fn parse_adjustments(preset: &str, raw: Option<&str>) -> Result<Vec<(String, i64)>, String> {
    let known: Vec<&str> = definitions()
        .get(preset)
        .ok_or_else(|| format!("unknown preset {preset:?}"))?
        .av
        .iter()
        .map(|(n, _)| n.as_str())
        .collect();
    let mut out = Vec::new();
    for item in raw
        .unwrap_or("")
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let (name, value) = item
            .split_once('=')
            .ok_or_else(|| format!("adjustment {item:?} must be NAME=VALUE"))?;
        let name = name.trim();
        if !known.contains(&name) {
            return Err(format!(
                "preset {preset:?} has no adjustment {name:?} (accepted: {})",
                if known.is_empty() {
                    "none".to_string()
                } else {
                    known.join(", ")
                }
            ));
        }
        let value = value.trim();
        let value = value.strip_prefix("val ").unwrap_or(value).trim();
        let parsed = if let Some(pct) = value.strip_suffix('%') {
            pct.trim().parse::<f64>().map(|v| v * 1000.0)
        } else if let Some(deg) = value.strip_suffix("deg") {
            deg.trim().parse::<f64>().map(|v| v * 60000.0)
        } else {
            value.parse::<f64>()
        };
        match parsed {
            Ok(v) if v.is_finite() && v.abs() < 2_147_483_647.0 => {
                out.retain(|(n, _): &(String, i64)| n != name);
                out.push((name.to_string(), v.round() as i64));
            }
            _ => {
                return Err(format!(
                    "adjustment {name}={value:?} is not a finite number"
                ));
            }
        }
    }
    Ok(out)
}

/// One evaluated preview path in frame coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewPath {
    pub d: String,
    pub fill: FillMode,
    pub stroke: bool,
    /// Whether the path is open (no `close`), so line ends apply.
    pub open: bool,
}

struct Eval {
    vars: HashMap<String, f64>,
}

impl Eval {
    fn new(w: f64, h: f64) -> Self {
        let ss = w.min(h);
        let mut vars = HashMap::new();
        for (k, v) in [
            ("w", w),
            ("h", h),
            ("l", 0.0),
            ("t", 0.0),
            ("r", w),
            ("b", h),
            ("hc", w / 2.0),
            ("vc", h / 2.0),
            ("ss", ss),
            ("ls", w.max(h)),
            ("cd2", 10_800_000.0),
            ("cd4", 5_400_000.0),
            ("cd8", 2_700_000.0),
            ("3cd4", 16_200_000.0),
            ("3cd8", 8_100_000.0),
            ("5cd8", 13_500_000.0),
            ("7cd8", 18_900_000.0),
        ] {
            vars.insert(k.to_string(), v);
        }
        for n in [2, 3, 4, 5, 6, 8, 10, 12, 16, 32] {
            vars.insert(format!("wd{n}"), w / n as f64);
            vars.insert(format!("hd{n}"), h / n as f64);
            vars.insert(format!("ssd{n}"), ss / n as f64);
        }
        Self { vars }
    }

    fn arg(&self, token: &str) -> f64 {
        self.vars
            .get(token)
            .copied()
            .or_else(|| token.parse::<f64>().ok())
            .unwrap_or(0.0)
    }

    fn formula(&self, fmla: &str) -> f64 {
        let mut parts = fmla.split_whitespace();
        let op = parts.next().unwrap_or("val");
        let a: Vec<f64> = parts.map(|t| self.arg(t)).collect();
        let x = |i: usize| a.get(i).copied().unwrap_or(0.0);
        let rad = |v: f64| v / 60000.0 * PI / 180.0;
        let deg = |r: f64| r * 180.0 / PI * 60000.0;
        match op {
            "*/" => {
                if x(2) == 0.0 {
                    0.0
                } else {
                    x(0) * x(1) / x(2)
                }
            }
            "+-" => x(0) + x(1) - x(2),
            "+/" => {
                if x(2) == 0.0 {
                    0.0
                } else {
                    (x(0) + x(1)) / x(2)
                }
            }
            "?:" => {
                if x(0) > 0.0 {
                    x(1)
                } else {
                    x(2)
                }
            }
            "abs" => x(0).abs(),
            "at2" => deg(x(1).atan2(x(0))),
            "cat2" => x(0) * x(2).atan2(x(1)).cos(),
            "sat2" => x(0) * x(2).atan2(x(1)).sin(),
            "cos" => x(0) * rad(x(1)).cos(),
            "sin" => x(0) * rad(x(1)).sin(),
            "tan" => x(0) * rad(x(1)).tan(),
            "max" => x(0).max(x(1)),
            "min" => x(0).min(x(1)),
            "mod" => (x(0) * x(0) + x(1) * x(1) + x(2) * x(2)).sqrt(),
            "pin" => {
                if x(1) < x(0) {
                    x(0)
                } else if x(1) > x(2) {
                    x(2)
                } else {
                    x(1)
                }
            }
            "sqrt" => x(0).max(0.0).sqrt(),
            _ => x(0),
        }
    }
}

fn fmt_num(out: &mut String, v: f64) {
    let r = (v * 100.0).round() / 100.0;
    let r = if r == 0.0 { 0.0 } else { r };
    let _ = write!(out, "{r}");
}

/// Evaluates a preset's paths inside the frame `(x, y, w, h)` (SVG user units).
pub fn preview_paths(
    preset: &str,
    adjustments: &[(String, i64)],
    frame: (f64, f64, f64, f64),
) -> Option<Vec<PreviewPath>> {
    let def = definitions().get(preset)?;
    let (fx, fy, fw, fh) = frame;
    let mut ev = Eval::new(fw, fh);
    for (name, fmla) in &def.av {
        let value = adjustments
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| *v as f64)
            .unwrap_or_else(|| ev.formula(fmla));
        ev.vars.insert(name.clone(), value);
    }
    for (name, fmla) in &def.gd {
        let v = ev.formula(fmla);
        ev.vars.insert(name.clone(), v);
    }

    let mut out = Vec::new();
    for path in &def.paths {
        let sx = path.w.filter(|w| *w > 0.0).map_or(1.0, |pw| fw / pw);
        let sy = path.h.filter(|h| *h > 0.0).map_or(1.0, |ph| fh / ph);
        let map = |(x, y): &(String, String)| (ev.arg(x) * sx, ev.arg(y) * sy);
        let mut d = String::new();
        let mut cur = (0.0, 0.0);
        let mut start = (0.0, 0.0);
        let mut closed = false;
        let push = |d: &mut String, cmd: char, pts: &[(f64, f64)]| {
            if !d.is_empty() {
                d.push(' ');
            }
            d.push(cmd);
            for (x, y) in pts {
                d.push(' ');
                fmt_num(d, fx + x);
                d.push(' ');
                fmt_num(d, fy + y);
            }
        };
        for cmd in &path.cmds {
            match cmd {
                CmdDef::MoveTo(x, y) => {
                    cur = map(&(x.clone(), y.clone()));
                    start = cur;
                    push(&mut d, 'M', &[cur]);
                }
                CmdDef::LnTo(x, y) => {
                    cur = map(&(x.clone(), y.clone()));
                    push(&mut d, 'L', &[cur]);
                }
                CmdDef::QuadBezTo(p) => {
                    let (a, b) = (map(&p[0]), map(&p[1]));
                    push(&mut d, 'Q', &[a, b]);
                    cur = b;
                }
                CmdDef::CubicBezTo(p) => {
                    let (a, b, c) = (map(&p[0]), map(&p[1]), map(&p[2]));
                    push(&mut d, 'C', &[a, b, c]);
                    cur = c;
                }
                CmdDef::ArcTo { wr, hr, st, sw } => {
                    let rx = ev.arg(wr) * sx;
                    let ry = ev.arg(hr) * sy;
                    let st = ev.arg(st) / 60000.0 * PI / 180.0;
                    let sw = ev.arg(sw) / 60000.0 * PI / 180.0;
                    // Angles are visual: convert to the ellipse's parametric angles (as POI).
                    let param = |a: f64| (rx * a.sin()).atan2(ry * a.cos());
                    let t0 = param(st);
                    let mut t1 = param(st + sw);
                    if sw.abs() >= 2.0 * PI - 1e-9 {
                        t1 = t0 + 2.0 * PI * sw.signum();
                    } else {
                        while sw > 0.0 && t1 < t0 {
                            t1 += 2.0 * PI;
                        }
                        while sw < 0.0 && t1 > t0 {
                            t1 -= 2.0 * PI;
                        }
                    }
                    let (cx, cy) = (cur.0 - rx * t0.cos(), cur.1 - ry * t0.sin());
                    let segments = ((t1 - t0).abs() / (PI / 2.0)).ceil().max(1.0) as usize;
                    let step = (t1 - t0) / segments as f64;
                    for i in 0..segments {
                        let a0 = t0 + step * i as f64;
                        let a1 = a0 + step;
                        let k = 4.0 / 3.0 * (step / 4.0).tan();
                        let p1 = (
                            cx + rx * (a0.cos() - k * a0.sin()),
                            cy + ry * (a0.sin() + k * a0.cos()),
                        );
                        let p2 = (
                            cx + rx * (a1.cos() + k * a1.sin()),
                            cy + ry * (a1.sin() - k * a1.cos()),
                        );
                        let p3 = (cx + rx * a1.cos(), cy + ry * a1.sin());
                        push(&mut d, 'C', &[p1, p2, p3]);
                        cur = p3;
                    }
                }
                CmdDef::Close => {
                    d.push_str(" Z");
                    cur = start;
                    closed = true;
                }
            }
        }
        if !d.is_empty() {
            out.push(PreviewPath {
                d,
                fill: path.fill,
                stroke: path.stroke,
                open: !closed,
            });
        }
    }
    // PowerPoint strokes outline-only paths over the filled ones (e.g. the X of `chartX`).
    out.sort_by_key(|p| p.fill == FillMode::None);
    Some(out)
}

/// Preset name of a canonical or ppt-master-expanded preset group, or a shorthand `<rect>`.
pub fn preset_name<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.attribute("data-pptx-preset").or_else(|| {
        (node.tag_name().name() == "g")
            .then(|| node.attribute("data-pptx-prst"))
            .flatten()
    })
}

/// Frame `(x, y, w, h)` of a preset element: `data-pptx-frame`, or a shorthand rect's geometry.
pub fn preset_frame(node: Node<'_, '_>) -> Result<(f64, f64, f64, f64), String> {
    let nums: Vec<f64> = if let Some(raw) = node.attribute("data-pptx-frame") {
        raw.split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.parse::<f64>()
                    .map_err(|_| format!("invalid data-pptx-frame {raw:?}"))
            })
            .collect::<Result<_, _>>()?
    } else if node.tag_name().name() == "rect" {
        ["x", "y", "width", "height"]
            .iter()
            .map(|a| super::attr_num(node, a).unwrap_or(0.0))
            .collect()
    } else {
        return Err("preset group needs data-pptx-frame=\"x y width height\"".into());
    };
    match nums.as_slice() {
        [x, y, w, h] if [x, y, w, h].iter().all(|v| v.is_finite()) && *w >= 0.0 && *h >= 0.0 => {
            if *w == 0.0 && *h == 0.0 {
                Err("preset frame needs a positive width or height".into())
            } else {
                Ok((*x, *y, *w, *h))
            }
        }
        _ => Err("preset frame must be 4 finite numbers with non-negative size".into()),
    }
}

/// Adjustments of a preset element: `data-pptx-adj`, or ppt-master's `data-pptx-av-<guide>`.
pub fn preset_adjustments(node: Node<'_, '_>) -> Result<Vec<(String, i64)>, String> {
    let name = preset_name(node).ok_or("not a preset element")?;
    let mut raw: Vec<String> = node
        .attribute("data-pptx-adj")
        .map(|s| vec![s.to_string()])
        .unwrap_or_default();
    for attr in node.attributes() {
        if let Some(guide) = attr.name().strip_prefix("data-pptx-av-") {
            raw.push(format!("{guide}={}", attr.value()));
        }
    }
    parse_adjustments(name, Some(&raw.join(";")))
}

/// Validates one preset element (name, frame, adjustments).
pub fn validate_preset_element(node: Node<'_, '_>) -> Result<(), String> {
    let name = preset_name(node).unwrap_or("");
    if !is_preset(name) {
        return Err(format!(
            "unknown DrawingML preset {name:?}; use one of the 187 ST_ShapeType names"
        ));
    }
    match node.tag_name().name() {
        "rect" | "g" | "clipPath" => {}
        other => {
            return Err(format!(
                "data-pptx-preset is allowed on <rect>, <g> or <clipPath>, not <{other}>"
            ));
        }
    }
    preset_frame(node)?;
    preset_adjustments(node)?;
    if is_connector(name) && node.attribute("fill").is_some_and(|f| f.trim() != "none") {
        return Err(format!("connector preset {name:?} requires fill=\"none\""));
    }
    Ok(())
}

/// Attributes carried from the authored element onto the canonical group.
const DROPPED_ON_EXPAND: &[&str] = &[
    "x",
    "y",
    "width",
    "height",
    "rx",
    "ry",
    "data-pptx-frame",
    "marker-start",
    "marker-end",
];

fn escape_attr(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

fn shade(hex: (u8, u8, u8), mode: FillMode) -> Option<String> {
    let (r, g, b) = hex;
    let f = |c: u8, k: f64, toward_white: bool| -> u8 {
        let c = f64::from(c);
        (if toward_white {
            c + (255.0 - c) * k
        } else {
            c * (1.0 - k)
        })
        .round()
        .clamp(0.0, 255.0) as u8
    };
    let (k, white) = match mode {
        FillMode::Lighten => (0.4, true),
        FillMode::LightenLess => (0.2, true),
        FillMode::Darken => (0.4, false),
        FillMode::DarkenLess => (0.2, false),
        _ => return None,
    };
    Some(format!(
        "#{:02X}{:02X}{:02X}",
        f(r, k, white),
        f(g, k, white),
        f(b, k, white)
    ))
}

/// The canonical expanded markup for one preset element.
fn expand_element(node: Node<'_, '_>) -> Option<String> {
    let name = preset_name(node)?;
    validate_preset_element(node).ok()?;
    let frame = preset_frame(node).ok()?;
    let adjustments = preset_adjustments(node).ok()?;
    let mut paths = preview_paths(name, &adjustments, frame)?;
    // A clip keeps the preset's main contour only (paint layers mean nothing there).
    let tag = if node.tag_name().name() == "clipPath" {
        paths.truncate(1);
        "clipPath"
    } else {
        "g"
    };

    let mut out = format!("<{tag}");
    let _ = write!(out, " data-pptx-preset=\"{}\"", escape_attr(name));
    let _ = write!(
        out,
        " data-pptx-frame=\"{} {} {} {}\"",
        frame.0, frame.1, frame.2, frame.3
    );
    for attr in node.attributes() {
        let key = attr.name();
        if key == "data-pptx-preset"
            || key == "data-pptx-prst"
            || key == "data-pptx-adj"
            || key.starts_with("data-pptx-av-")
            || DROPPED_ON_EXPAND.contains(&key)
        {
            continue;
        }
        let _ = write!(out, " {key}=\"{}\"", escape_attr(attr.value()));
    }
    if !adjustments.is_empty() {
        let joined: Vec<String> = adjustments
            .iter()
            .map(|(n, v)| format!("{n}={v}"))
            .collect();
        let _ = write!(out, " data-pptx-adj=\"{}\"", joined.join("; "));
    }
    out.push('>');

    let base_fill = node.attribute("fill").and_then(super::parse_rgb);
    let marker_start = node
        .attribute("marker-start")
        .or_else(|| node.children().find_map(|c| c.attribute("marker-start")));
    let marker_end = node
        .attribute("marker-end")
        .or_else(|| node.children().find_map(|c| c.attribute("marker-end")));
    let mut markers_placed = false;
    for p in &paths {
        let _ = write!(out, "<path d=\"{}\"", p.d);
        match p.fill {
            FillMode::None => out.push_str(" fill=\"none\""),
            FillMode::Norm => {}
            mode => {
                if let Some(c) = base_fill.and_then(|rgb| shade(rgb, mode)) {
                    let _ = write!(out, " fill=\"{c}\"");
                }
            }
        }
        if !p.stroke {
            out.push_str(" stroke=\"none\"");
        } else if p.open && !markers_placed && (marker_start.is_some() || marker_end.is_some()) {
            markers_placed = true;
            if let Some(m) = marker_start {
                let _ = write!(out, " marker-start=\"{}\"", escape_attr(m));
            }
            if let Some(m) = marker_end {
                let _ = write!(out, " marker-end=\"{}\"", escape_attr(m));
            }
        }
        out.push_str("/>");
    }
    let _ = write!(out, "</{tag}>");
    Some(out)
}

/// Expands every `data-pptx-preset` shorthand `<rect>` and regenerates every canonical preset
/// group's preview paths. Returns the input unchanged when there is nothing to expand or the SVG
/// does not parse; invalid preset elements are left for the validator to report.
pub fn expand_presets(svg: &str) -> std::borrow::Cow<'_, str> {
    if !svg.contains("data-pptx-preset") {
        return std::borrow::Cow::Borrowed(svg);
    }
    let Ok(doc) = Document::parse(svg) else {
        return std::borrow::Cow::Borrowed(svg);
    };
    let mut edits: Vec<(std::ops::Range<usize>, String)> = doc
        .descendants()
        .filter(|n| n.is_element() && n.attribute("data-pptx-preset").is_some())
        .filter(|n| {
            !n.ancestors()
                .skip(1)
                .any(|a| a.attribute("data-pptx-preset").is_some())
        })
        .filter_map(|n| Some((n.range(), expand_element(n)?)))
        .collect();
    if edits.is_empty() {
        return std::borrow::Cow::Borrowed(svg);
    }
    edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    let mut out = svg.to_string();
    for (range, text) in edits {
        out.replace_range(range, &text);
    }
    std::borrow::Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_has_all_187_presets() {
        assert_eq!(definitions().len(), 187);
        assert!(is_preset("chevron") && is_preset("curvedConnector3") && !is_preset("blob"));
        assert!(is_connector("bentConnector3") && !is_connector("line"));
    }

    #[test]
    fn every_preset_evaluates_to_finite_paths() {
        for name in definitions().keys() {
            let paths = preview_paths(name, &[], (10.0, 20.0, 200.0, 120.0)).unwrap();
            assert!(!paths.is_empty(), "{name} has no paths");
            for p in &paths {
                assert!(
                    !p.d.contains("NaN") && !p.d.contains("inf"),
                    "{name}: {}",
                    p.d
                );
            }
        }
    }

    #[test]
    fn evaluates_chevron_with_adjustment() {
        let adj = parse_adjustments("chevron", Some("adj=25%")).unwrap();
        assert_eq!(adj, vec![("adj".to_string(), 25_000)]);
        let paths = preview_paths("chevron", &adj, (0.0, 0.0, 200.0, 100.0)).unwrap();
        // Chevron point depth = ss * adj = 100 * 0.25 = 25.
        assert_eq!(
            paths[0].d,
            "M 0 0 L 175 0 L 200 50 L 175 100 L 0 100 L 25 50 Z"
        );
        assert!(parse_adjustments("chevron", Some("adj9=1")).is_err());
        assert!(parse_adjustments("chevron", Some("adj=abc")).is_err());
        assert_eq!(
            parse_adjustments("blockArc", Some("adj1=90deg")).unwrap(),
            vec![("adj1".to_string(), 5_400_000)]
        );
    }

    #[test]
    fn full_ellipse_arc_closes_on_itself() {
        let paths = preview_paths("donut", &[], (0.0, 0.0, 100.0, 100.0)).unwrap();
        assert!(paths[0].d.starts_with("M 0 50 C"));
        assert!(paths[0].d.contains("0 50 Z"));
    }

    #[test]
    fn expands_shorthand_and_regenerates_canonical_group() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><rect id="c1" data-pptx-preset="chevron" x="10" y="20" width="200" height="100" fill="#2563EB" data-pptx-adj="adj=25%"/></svg>"##;
        let once = expand_presets(svg).into_owned();
        assert!(once.contains(r##"<g data-pptx-preset="chevron" data-pptx-frame="10 20 200 100" id="c1" fill="#2563EB" data-pptx-adj="adj=25000"><path d="M 10 20 L 185 20"##));
        assert_eq!(expand_presets(&once), once, "expansion is idempotent");
    }
}
