use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{FontdbResolver, Options, Tree, fontdb};

/// Rendered PNG image bytes and pixel dimensions.
#[derive(Debug, Clone)]
pub struct RenderedPng {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Builds a shared `fontdb::Database` populated with system fonts.
pub fn load_system_fontdb() -> Arc<fontdb::Database> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    Arc::new(db)
}

/// Renders an SVG string into PNG bytes with `resvg` using the shared `fontdb`, resolving local
/// `<image href>` only strictly inside `allowed_base_dir`.
pub fn render_svg_to_png(
    svg: &str,
    scale: f32,
    fontdb: Arc<fontdb::Database>,
    allowed_base_dir: Option<&std::path::Path>,
) -> Result<RenderedPng> {
    if !scale.is_finite() || scale <= 0.0 {
        bail!("render scale must be a finite positive number, got {scale}");
    }

    let expanded_svg = crate::assets::icons::inject_referenced_icons(svg);
    let expanded_svg = super::preset::expand_presets(&expanded_svg);
    let usvg_options = Options::default();
    let font_resolver = FontdbResolver::new(move || fontdb);
    let resolvers = super::safe_usvg_resolvers(&font_resolver, allowed_base_dir);

    let tree = Tree::from_str(&expanded_svg, &usvg_options, &resolvers)
        .context("failed to parse SVG for rendering")?;
    let size = tree.size();
    let width = (size.width() * scale).round().max(1.0) as u32;
    let height = (size.height() * scale).round().max(1.0) as u32;

    let mut pixmap = Pixmap::new(width, height)
        .ok_or_else(|| anyhow!("failed to allocate pixmap of size {width}x{height}"))?;

    let transform = Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let bytes = pixmap
        .encode_png()
        .context("failed to encode rendered pixmap as PNG")?;

    Ok(RenderedPng {
        bytes,
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

    fn png_dimensions(bytes: &[u8]) -> (u32, u32) {
        assert!(bytes.len() >= 24, "PNG too short");
        assert_eq!(&bytes[..8], PNG_SIGNATURE);
        assert_eq!(&bytes[12..16], b"IHDR");
        let width = u32::from_be_bytes(bytes[16..20].try_into().expect("width bytes"));
        let height = u32::from_be_bytes(bytes[20..24].try_into().expect("height bytes"));
        (width, height)
    }

    #[test]
    fn renders_svg_to_valid_png_at_native_and_scaled_sizes() {
        let svg = r##"
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
              <rect x="0" y="0" width="1280" height="720" fill="#1E293B"/>
              <circle cx="640" cy="360" r="120" fill="#38BDF8"/>
            </svg>
        "##;

        let native = render_svg_to_png(svg, 1.0, Arc::new(fontdb::Database::new()), None)
            .expect("render native png");
        assert_eq!((native.width, native.height), (1280, 720));
        assert_eq!(png_dimensions(&native.bytes), (1280, 720));

        let half = render_svg_to_png(svg, 0.5, Arc::new(fontdb::Database::new()), None)
            .expect("render half-scale png");
        assert_eq!((half.width, half.height), (640, 360));
        assert_eq!(png_dimensions(&half.bytes), (640, 360));
    }

    #[test]
    fn rejects_invalid_scale_and_malformed_svg() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"/>"#;

        assert!(render_svg_to_png(svg, 0.0, Arc::new(fontdb::Database::new()), None).is_err());
        assert!(render_svg_to_png(svg, -1.0, Arc::new(fontdb::Database::new()), None).is_err());
        assert!(
            render_svg_to_png(
                "<svg><unclosed>",
                1.0,
                Arc::new(fontdb::Database::new()),
                None
            )
            .is_err()
        );
    }
}
