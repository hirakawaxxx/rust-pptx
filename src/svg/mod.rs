pub mod preview;
pub mod validator;

use anyhow::Result;
use resvg::usvg::{Options, Tree};

pub use preview::{
    RenderOptions, RenderedPng, load_system_fontdb, render_svg_to_png,
    render_svg_to_png_with_fontdb,
};
pub use validator::{ALLOWED_ELEMENTS, ValidationError, ValidationReport, ViewBox, validate_svg};

/// Parses an SVG document using `resvg::usvg` to verify basic SVG support.
pub fn parse_svg(svg: &str) -> Result<Tree> {
    let options = Options::default();
    let tree = Tree::from_str(svg, &options)?;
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
