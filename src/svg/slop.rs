//! Static Anti-Slop Linter (non-blocking warnings) covering 3 axes:
//! 1. Visual: `card_overload`, `flat_hierarchy`, `text_wall`, `color_noise`, `emoji_clutter`
//! 2. Language (`yomiyasu` slide principles): `ai_copy_fragment`, `ai_buzzword`, `slide_pause_comma`
//! 3. Typography: `generic_font_only`

use std::collections::BTreeSet;
use std::str::FromStr;

use roxmltree::{Document, Node};
use svgtypes::Color;

use super::validator::{ValidationError, ViewBox};

const AI_BUZZWORDS: &[&str] = &[
    "シームレス",
    "シナジー",
    "価値を最大化",
    "次のレベルへ",
    "圧倒的",
    "革命的",
    "爆速",
    "解像度を高め",
    "解像度を上げ",
    "腹落ち",
    "本質的",
    "を実現することができます",
    "と言っても過言ではありません",
    "と言えるでしょう",
    "いかがでしたでしょうか",
];

/// Runs all 9 Anti-Slop heuristics on a parsed SVG document and appends non-blocking warnings.
pub(crate) fn collect_slop_warnings(
    doc: &Document<'_>,
    vb: ViewBox,
    warnings: &mut Vec<ValidationError>,
) {
    let mut rounded_cards = 0usize;
    let mut card_dims: Vec<(f64, f64)> = Vec::new();
    let mut font_sizes: Vec<f64> = Vec::new();
    let mut text_count = 0usize;
    let mut specific_font_count = 0usize;
    let mut weighted_chars = 0.0_f64;
    let mut chromatic_colors: BTreeSet<(u8, u8, u8)> = BTreeSet::new();
    let mut gradient_count = 0usize;
    let mut found_emoji = false;
    let mut found_buzzwords: BTreeSet<&'static str> = BTreeSet::new();
    let mut reported_copy_fragment = false;
    let mut reported_pause_comma = false;

    for node in doc.descendants().filter(|n| n.is_element()) {
        if inside_metadata_or_marker(node) {
            continue;
        }
        let tag = node.tag_name().name();

        if matches!(tag, "linearGradient" | "radialGradient") {
            gradient_count += 1;
        }

        // Collect chromatic (non-neutral) colors
        for attr in ["fill", "stroke", "stop-color"] {
            if let Some(rgb) = node.attribute(attr).and_then(parse_rgb)
                && is_chromatic(rgb)
            {
                chromatic_colors.insert(rgb);
            }
        }

        match tag {
            "rect" => {
                let w = attr_num(node, "width").unwrap_or(0.0);
                let h = attr_num(node, "height").unwrap_or(0.0);
                let is_bg = w >= vb.width * 0.9 && h >= vb.height * 0.9;
                let is_card_size = !is_bg && w >= 120.0 && h >= 80.0;
                if is_card_size {
                    let rx = attr_num(node, "rx").unwrap_or(0.0);
                    let ry = attr_num(node, "ry").unwrap_or(0.0);
                    if rx > 0.0 || ry > 0.0 {
                        rounded_cards += 1;
                    }
                    card_dims.push((w, h));
                }
            }
            "text" => {
                text_count += 1;
                let fs = attr_num(node, "font-size").unwrap_or(16.0);
                if fs > 0.0 {
                    font_sizes.push(fs);
                }
                if let Some(ff) = inherited_font_family(node) {
                    let norm = ff.trim().to_ascii_lowercase();
                    if !norm.is_empty() && norm != "sans-serif" && norm != "serif" {
                        specific_font_count += 1;
                    }
                }

                let text = collect_element_text(node);
                if text.is_empty() {
                    continue;
                }

                for ch in text.chars() {
                    if ch.is_whitespace() {
                        continue;
                    }
                    weighted_chars += if ch.is_ascii() { 0.5 } else { 1.0 };
                    if is_emoji(ch) {
                        found_emoji = true;
                    }
                }

                for &bw in AI_BUZZWORDS {
                    if text.contains(bw) {
                        found_buzzwords.insert(bw);
                    }
                }

                let y = attr_num(node, "y").unwrap_or(0.0);
                let is_heading = y > 0.0 && y < 150.0 && fs >= 24.0;

                if !reported_copy_fragment && is_ai_copy_fragment(&text, is_heading) {
                    reported_copy_fragment = true;
                    warnings.push(ValidationError {
                        code: "ai_copy_fragment".to_string(),
                        message: format!(
                            "copywriting-style slogan/fragment detected ('{}'); state the concrete subject and fact instead",
                            text.chars().take(28).collect::<String>()
                        ),
                        element: Some("text".to_string()),
                    });
                }

                if !reported_pause_comma && is_heading && has_slide_pause_comma(&text) {
                    reported_pause_comma = true;
                    warnings.push(ValidationError {
                        code: "slide_pause_comma".to_string(),
                        message: format!(
                            "unnecessary pause comma '、' in slide heading ('{}'); remove filler commas for single-glance readability",
                            text.chars().take(28).collect::<String>()
                        ),
                        element: Some("text".to_string()),
                    });
                }
            }
            _ => {}
        }
    }

    // 1. card_overload
    let max_same_size_cards = max_matching_rect_group(&card_dims);
    if rounded_cards >= 4 || max_same_size_cards >= 3 {
        warnings.push(ValidationError {
            code: "card_overload".to_string(),
            message: format!(
                "card grid overload detected (rounded_cards={rounded_cards}, identical_size_cards={max_same_size_cards}); prefer whitespace, alignment, and hairline dividers over boxed cards"
            ),
            element: Some("rect".to_string()),
        });
    }

    // 2. flat_hierarchy
    if font_sizes.len() >= 4 {
        font_sizes.sort_by(|a, b| a.total_cmp(b));
        let max_fs = *font_sizes.last().unwrap_or(&16.0);
        let median_fs = font_sizes[font_sizes.len() / 2];
        if median_fs > 0.0 && (max_fs / median_fs) < 1.6 {
            warnings.push(ValidationError {
                code: "flat_hierarchy".to_string(),
                message: format!(
                    "weak typographic hierarchy (max {max_fs:.0}px vs median {median_fs:.0}px, ratio {:.2}x < 1.6x); establish a clear focal point, e.g. raise the main heading to >= {:.0}px or shrink body text",
                    max_fs / median_fs,
                    (median_fs * 1.6).ceil()
                ),
                element: Some("text".to_string()),
            });
        }
    }

    // 3. text_wall
    if weighted_chars > 220.0 {
        warnings.push(ValidationError {
            code: "text_wall".to_string(),
            message: format!(
                "high slide text density (~{:.0} CJK-equivalent chars > 220); trim slide copy and move detail into speaker_notes",
                weighted_chars
            ),
            element: Some("text".to_string()),
        });
    }

    // 4. color_noise
    if chromatic_colors.len() >= 4 || gradient_count >= 2 {
        warnings.push(ValidationError {
            code: "color_noise".to_string(),
            message: format!(
                "excessive color/gradient decoration ({} chromatic colors, {} gradients); keep 90% neutral and limit accents to 1-2 colors",
                chromatic_colors.len(),
                gradient_count
            ),
            element: None,
        });
    }

    // 5. emoji_clutter
    if found_emoji {
        warnings.push(ValidationError {
            code: "emoji_clutter".to_string(),
            message: "emoji detected in slide text; use bundled vector icons (<use href=\"#icon-...\"/>) instead".to_string(),
            element: Some("text".to_string()),
        });
    }

    // 6. ai_buzzword
    if !found_buzzwords.is_empty() {
        let joined: Vec<&str> = found_buzzwords.into_iter().collect();
        warnings.push(ValidationError {
            code: "ai_buzzword".to_string(),
            message: format!(
                "AI cliché / vague buzzword detected ({}); replace with concrete facts or plain wording",
                joined.join(", ")
            ),
            element: Some("text".to_string()),
        });
    }

    // 7. generic_font_only
    if text_count >= 3 && specific_font_count == 0 {
        warnings.push(ValidationError {
            code: "generic_font_only".to_string(),
            message: "all <text> elements rely on unspecified or generic 'sans-serif' font; specify intentional font pairing (e.g. Noto Sans JP / Helvetica Neue / JetBrains Mono)".to_string(),
            element: Some("text".to_string()),
        });
    }
}

fn inside_metadata_or_marker(node: Node<'_, '_>) -> bool {
    node.ancestors().any(|a| {
        a.is_element()
            && (a.tag_name().name() == "metadata"
                || super::chart::is_chart_marker_group(a)
                || super::table::is_table_marker_group(a))
    })
}

fn attr_num(node: Node<'_, '_>, name: &str) -> Option<f64> {
    let raw = node.attribute(name)?.trim();
    raw.strip_suffix("px").unwrap_or(raw).parse::<f64>().ok()
}

fn inherited_font_family<'a>(node: Node<'a, 'a>) -> Option<&'a str> {
    node.ancestors()
        .find_map(|a| a.attribute("font-family").filter(|v| !v.trim().is_empty()))
}

fn collect_element_text(node: Node<'_, '_>) -> String {
    node.descendants()
        .filter(|n| n.is_text())
        .filter_map(|n| n.text())
        .collect::<String>()
        .trim()
        .to_string()
}

fn parse_rgb(raw: &str) -> Option<(u8, u8, u8)> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("none") || trimmed.starts_with("url(") {
        return None;
    }
    Color::from_str(trimmed)
        .ok()
        .map(|c| (c.red, c.green, c.blue))
}

fn is_chromatic((r, g, b): (u8, u8, u8)) -> bool {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    max.saturating_sub(min) >= 28
}

fn max_matching_rect_group(dims: &[(f64, f64)]) -> usize {
    let mut best = 0usize;
    for &(w1, h1) in dims {
        let count = dims
            .iter()
            .filter(|&&(w2, h2)| (w1 - w2).abs() <= 8.0 && (h1 - h2).abs() <= 8.0)
            .count();
        best = best.max(count);
    }
    best
}

fn is_emoji(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x1F300..=0x1FAFF | 0x2600..=0x26FF | 0x2700..=0x27BF | 0xFE0F
    )
}

fn is_ai_copy_fragment(text: &str, is_heading: bool) -> bool {
    // Pattern 1: "速い。軽い。安い。" (3+ short period-terminated fragments)
    let parts: Vec<&str> = text
        .split('。')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() >= 3 && parts.iter().all(|p| p.chars().count() <= 10) {
        return true;
    }
    // Pattern 2: Heading slogan "〇〇は、△△。" / "〇〇を、△△。"
    if is_heading
        && text.ends_with('。')
        && text.chars().count() <= 20
        && (text.contains("は、") || text.contains("を、"))
    {
        return true;
    }
    false
}

fn has_slide_pause_comma(heading: &str) -> bool {
    if !heading.contains('、') {
        return false;
    }
    // Allow grammatical commas for condition/concession/reason clauses.
    let allowed = [
        "が、",
        "けど、",
        "けれど、",
        "ため、",
        "ので、",
        "なら、",
        "たら、",
        "とき、",
        "場合、",
    ];
    !allowed.iter().any(|p| heading.contains(p))
}

#[cfg(test)]
mod tests {
    use crate::svg::validate_svg;

    #[test]
    fn detects_visual_language_and_typography_slop() {
        let sloppy_svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
          <defs>
            <linearGradient id="g1"><stop offset="0%" stop-color="#2563EB"/><stop offset="100%" stop-color="#9333EA"/></linearGradient>
            <linearGradient id="g2"><stop offset="0%" stop-color="#10B981"/><stop offset="100%" stop-color="#F59E0B"/></linearGradient>
          </defs>
          <rect x="0" y="0" width="1280" height="720" fill="url(#g1)"/>
          <text x="64" y="80" font-size="26" fill="#FFFFFF">新しい手順では、シームレスな体験を。</text>
          <rect x="64" y="160" width="340" height="320" rx="12" fill="#FFFFFF"/>
          <rect x="440" y="160" width="340" height="320" rx="12" fill="#FFFFFF"/>
          <rect x="816" y="160" width="340" height="320" rx="12" fill="#FFFFFF"/>
          <text x="80" y="220" font-size="20" fill="#111111">🚀 速い。軽い。安い。</text>
          <text x="456" y="220" font-size="20" fill="#111111">圧倒的なシナジーで価値を最大化</text>
          <text x="832" y="220" font-size="20" fill="#111111">解像度を上げて腹落ちを実現することができます</text>
        </svg>"##;

        let report = validate_svg(sloppy_svg);
        assert!(report.valid);
        let codes: Vec<&str> = report.warnings.iter().map(|w| w.code.as_str()).collect();
        for expected in [
            "card_overload",
            "flat_hierarchy",
            "color_noise",
            "emoji_clutter",
            "ai_copy_fragment",
            "ai_buzzword",
            "slide_pause_comma",
            "generic_font_only",
        ] {
            assert!(
                codes.contains(&expected),
                "missing expected slop warning '{expected}', got: {codes:?}"
            );
        }
    }

    #[test]
    fn text_wall_warns_only_over_the_density_threshold() {
        let japanese = "あ".repeat(200);
        let english = "word ".repeat(10);
        for (suffix, should_warn) in [("", false), ("文", true)] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
                    <text x="80" y="160">{japanese}<tspan>{english}{suffix}</tspan></text>
                </svg>"#
            );
            let report = validate_svg(&svg);
            assert!(report.valid);
            assert_eq!(
                report.warnings.iter().any(|w| w.code == "text_wall"),
                should_warn
            );
        }
    }
}
