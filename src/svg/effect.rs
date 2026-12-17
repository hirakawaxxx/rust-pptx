//! SVG `<filter>` definitions that map to one DrawingML effect: an offset drop shadow becomes
//! `a:outerShdw`, a zero-offset one `a:glow` (svg-contract.md §5.4).

use roxmltree::Node;

/// Filter primitives with a native mapping; any other child of `<filter>` is rejected.
const PRIMITIVES: &[&str] = &[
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EffectKind {
    /// Blur radius, distance (SVG units) and direction (degrees, clockwise from +x).
    Shadow { blur: f64, dist: f64, dir: f64 },
    /// Glow radius (SVG units).
    Glow { rad: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Effect {
    pub kind: EffectKind,
    pub color: (u8, u8, u8),
    pub alpha: f64,
}

fn num(node: Node<'_, '_>, name: &str) -> Result<Option<f64>, String> {
    node.attribute(name)
        .map(|raw| {
            raw.trim()
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| {
                    format!(
                        "<{}> {name}={raw:?} is not a finite number",
                        node.tag_name().name()
                    )
                })
        })
        .transpose()
}

/// Reads one `<filter>` as a native shadow or glow.
pub fn parse_filter(filter: Node<'_, '_>) -> Result<Effect, String> {
    let mut blur = None;
    let mut offset = (0.0, 0.0);
    let mut color = (0, 0, 0);
    let mut alpha = 1.0;
    for n in filter.descendants().skip(1).filter(|n| n.is_element()) {
        let tag = n.tag_name().name();
        if !PRIMITIVES.contains(&tag) {
            return Err(format!(
                "<filter> primitive <{tag}> has no DrawingML effect; use feDropShadow or feGaussianBlur + feOffset + feFlood"
            ));
        }
        if matches!(tag, "feDropShadow" | "feGaussianBlur") {
            let sd = num(n, "stdDeviation")?.unwrap_or(0.0);
            if sd < 0.0 {
                return Err("stdDeviation must be non-negative".into());
            }
            if blur.replace(sd).is_some() {
                return Err("a <filter> maps to one effect: use a single blur".into());
            }
        }
        if matches!(tag, "feDropShadow" | "feOffset") {
            offset = (num(n, "dx")?.unwrap_or(0.0), num(n, "dy")?.unwrap_or(0.0));
        }
        if matches!(tag, "feDropShadow" | "feFlood") {
            if let Some(raw) = n.attribute("flood-color") {
                let c = raw
                    .trim()
                    .parse::<svgtypes::Color>()
                    .map_err(|_| format!("invalid flood-color {raw:?}"))?;
                color = (c.red, c.green, c.blue);
                alpha *= f64::from(c.alpha) / 255.0;
            }
            alpha *= num(n, "flood-opacity")?.unwrap_or(1.0).clamp(0.0, 1.0);
        }
        if tag == "feFuncA" {
            if n.attribute("type") != Some("linear") || n.attribute("intercept").is_some() {
                return Err("<feFuncA> must be type=\"linear\" with a slope only".into());
            }
            alpha *= num(n, "slope")?.unwrap_or(1.0).clamp(0.0, 1.0);
        }
    }
    let Some(blur) = blur else {
        return Err("<filter> needs an feDropShadow or feGaussianBlur".into());
    };
    let (dx, dy) = offset;
    let dist = dx.hypot(dy);
    let kind = if dist > 0.01 {
        EffectKind::Shadow {
            blur,
            dist,
            dir: dy.atan2(dx).to_degrees().rem_euclid(360.0),
        }
    } else {
        EffectKind::Glow { rad: blur }
    };
    Ok(Effect { kind, color, alpha })
}

/// Elements that may carry `filter`: shapes, images and text, a preset group, or a group whose
/// only child is an image (the form for a clipped picture with a shadow).
pub fn is_filter_target(node: Node<'_, '_>) -> bool {
    match node.tag_name().name() {
        "rect" | "circle" | "ellipse" | "polygon" | "polyline" | "path" | "line" | "image"
        | "text" => true,
        "g" => {
            super::preset::preset_name(node).is_some() || {
                let mut kids = node.children().filter(|c| c.is_element());
                matches!((kids.next(), kids.next()), (Some(k), None) if k.has_tag_name("image"))
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(body: &str) -> Result<Effect, String> {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><filter id="f">{body}</filter></svg>"#
        );
        let doc = roxmltree::Document::parse(&svg).unwrap();
        parse_filter(
            doc.descendants()
                .find(|n| n.has_tag_name("filter"))
                .unwrap(),
        )
    }

    #[test]
    fn classifies_shadow_and_glow() {
        let s = parse(r##"<feDropShadow dx="0" dy="4" stdDeviation="6" flood-color="#0F172A" flood-opacity="0.3"/>"##).unwrap();
        assert_eq!(
            s.kind,
            EffectKind::Shadow {
                blur: 6.0,
                dist: 4.0,
                dir: 90.0
            }
        );
        assert_eq!(s.color, (15, 23, 42));
        assert!((s.alpha - 0.3).abs() < 1e-9);

        let g = parse(r##"<feGaussianBlur in="SourceAlpha" stdDeviation="8"/><feFlood flood-color="#38BDF8" flood-opacity="0.8"/><feComposite operator="in" in2="SourceAlpha"/><feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge>"##).unwrap();
        assert_eq!(g.kind, EffectKind::Glow { rad: 8.0 });

        let slope = parse(r#"<feGaussianBlur stdDeviation="3"/><feOffset dx="2" dy="2"/><feComponentTransfer><feFuncA type="linear" slope="0.5"/></feComponentTransfer>"#).unwrap();
        assert!((slope.alpha - 0.5).abs() < 1e-9);

        assert!(parse(r#"<feTurbulence/>"#).is_err());
        assert!(parse(r#"<feOffset dx="2"/>"#).is_err());
        assert!(
            parse(r#"<feGaussianBlur stdDeviation="2"/><feDropShadow stdDeviation="2"/>"#).is_err()
        );
    }
}
