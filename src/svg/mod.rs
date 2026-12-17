pub mod chart;
pub mod preview;
mod slop;
pub mod table;
pub mod validator;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use resvg::usvg::{
    FontResolver, FontdbResolver, ImageHrefResolver, ImageKind, Options, Resolvers, Tree,
};

pub use chart::{
    ChartBounds, ChartSeries, ChartSpec, ChartType, is_chart_marker_group, normalize_hex_color,
    parse_and_validate_chart_group,
};
pub use preview::{
    RenderOptions, RenderedPng, load_system_fontdb, render_svg_to_png,
    render_svg_to_png_with_fontdb, render_svg_to_png_with_fontdb_and_base,
};
pub use table::{TableSpec, is_table_marker_group, parse_and_validate_table_group};
pub use validator::{ALLOWED_ELEMENTS, ValidationError, ValidationReport, ViewBox, validate_svg};

/// Builds `usvg::Resolvers` that disables arbitrary local/remote file loading in `<image href>`.
/// Only inline `data:` URIs are resolved unless `allowed_base_dir` is provided.
pub fn safe_usvg_resolvers<'a>(font: &'a dyn FontResolver) -> Resolvers<'a> {
    safe_usvg_resolvers_with_base(font, None)
}

/// Builds `usvg::Resolvers` that resolves `data:` URIs and, when `allowed_base_dir` is set,
/// local PNG/JPEG/GIF/WebP files strictly inside `allowed_base_dir` (canonicalized).
pub fn safe_usvg_resolvers_with_base<'a>(
    font: &'a dyn FontResolver,
    allowed_base_dir: Option<&Path>,
) -> Resolvers<'a> {
    let base_canon: Option<PathBuf> = allowed_base_dir.and_then(|d| d.canonicalize().ok());
    Resolvers {
        image_href: ImageHrefResolver {
            resolve_data: ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(move |href, _, _| {
                let base = base_canon.as_ref()?;
                let trimmed = href.trim();
                if trimmed.contains("://") || trimmed.starts_with("data:") {
                    return None;
                }
                let candidate = if Path::new(trimmed).is_absolute() {
                    PathBuf::from(trimmed)
                } else {
                    base.join(trimmed)
                };
                let canon = candidate.canonicalize().ok()?;
                if !canon.starts_with(base) || !canon.is_file() {
                    return None;
                }
                let bytes = Arc::new(std::fs::read(&canon).ok()?);
                let ext = canon
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())?;
                match ext.as_str() {
                    "png" => Some(ImageKind::PNG(bytes)),
                    "jpg" | "jpeg" => Some(ImageKind::JPEG(bytes)),
                    "gif" => Some(ImageKind::GIF(bytes)),
                    "webp" => Some(ImageKind::WEBP(bytes)),
                    _ => None,
                }
            }),
        },
        font,
    }
}

/// Reads a node's `data-pptx-bounds="x y w h"`; `None` unless all four are finite and w, h > 0.
pub fn pptx_bounds(node: roxmltree::Node<'_, '_>) -> Option<(f64, f64, f64, f64)> {
    let nums: Vec<f64> = node
        .attribute("data-pptx-bounds")?
        .split_whitespace()
        .filter_map(|s| s.parse::<f64>().ok())
        .collect();
    (nums.len() == 4 && nums.iter().all(|v| v.is_finite()) && nums[2] > 0.0 && nums[3] > 0.0)
        .then(|| (nums[0], nums[1], nums[2], nums[3]))
}

/// Numeric attribute with an optional `px` suffix.
pub(crate) fn attr_num(node: roxmltree::Node<'_, '_>, name: &str) -> Option<f64> {
    let raw = node.attribute(name)?.trim();
    raw.strip_suffix("px").unwrap_or(raw).parse::<f64>().ok()
}

/// Parses a hex or CSS color to RGB; `none` and `url(...)` paints yield `None`.
pub(crate) fn parse_rgb(raw: &str) -> Option<(u8, u8, u8)> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("none") || trimmed.starts_with("url(") {
        return None;
    }
    trimmed
        .parse::<svgtypes::Color>()
        .ok()
        .map(|c| (c.red, c.green, c.blue))
}

/// Parses an SVG document using `resvg::usvg` with safe href resolution.
pub fn parse_svg(svg: &str) -> Result<Tree> {
    let options = Options::default();
    let empty_fonts = FontdbResolver::default();
    let resolvers = safe_usvg_resolvers(&empty_fonts);
    let tree = Tree::from_str(svg, &options, &resolvers)?;
    Ok(tree)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_svg() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="720"><rect width="100" height="50" fill="red"/></svg>"#;
        let tree = parse_svg(svg).expect("parse minimal svg");
        assert_eq!(tree.size().width() as u32, 1280);
        assert_eq!(tree.size().height() as u32, 720);
    }
}
