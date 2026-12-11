pub mod chart;
pub mod preview;
pub mod validator;

use anyhow::Result;
use resvg::usvg::{FontResolver, FontdbResolver, ImageHrefResolver, Options, Resolvers, Tree};

pub use chart::{
    ChartBounds, ChartSeries, ChartSpec, ChartType, is_chart_marker_group, normalize_hex_color,
    parse_and_validate_chart_group,
};
pub use preview::{
    RenderOptions, RenderedPng, load_system_fontdb, render_svg_to_png,
    render_svg_to_png_with_fontdb,
};
pub use validator::{ALLOWED_ELEMENTS, ValidationError, ValidationReport, ViewBox, validate_svg};

/// Builds `usvg::Resolvers` that disables arbitrary local/remote file loading in `<image href>`.
/// Only inline `data:` URIs are resolved.
pub fn safe_usvg_resolvers<'a>(font: &'a dyn FontResolver) -> Resolvers<'a> {
    Resolvers {
        image_href: ImageHrefResolver {
            resolve_data: ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _, _| None),
        },
        font,
    }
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
