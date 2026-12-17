//! Static Anti-Slop Linter (non-blocking warnings) covering 3 axes:
//! 1. Visual: `card_overload`, `flat_hierarchy`, `text_wall`, `color_noise`, `emoji_clutter`
//! 2. Language (`yomiyasu` slide principles): `ai_copy_fragment`, `ai_buzzword`, `slide_pause_comma`
//! 3. Typography: `generic_font_only`

use std::collections::BTreeSet;

use roxmltree::{Document, Node};

use super::validator::{ValidationError, ViewBox};
use super::{attr_num, parse_rgb};
use crate::store::PageRhythm;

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

/// Runs the Anti-Slop heuristics on a parsed SVG document and appends non-blocking warnings.
/// `rhythm` (the page's text-density level) scales the density checks.
pub(crate) fn collect_slop_warnings(
    doc: &Document<'_>,
    vb: ViewBox,
    rhythm: PageRhythm,
    warnings: &mut Vec<ValidationError>,
) {
    let limits = rhythm.limits();
    let level = rhythm.level();
    let mut cards: Vec<CardRect> = Vec::new();
    let mut connectors: Vec<Segment> = Vec::new();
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
                    cards.push(CardRect {
                        x: attr_num(node, "x").unwrap_or(0.0),
                        y: attr_num(node, "y").unwrap_or(0.0),
                        w,
                        h,
                        rounded: rx > 0.0 || ry > 0.0,
                        declared_diagram: inside_declared_diagram(node),
                    });
                }
            }
            "line" => {
                let p = |a: &str, b: &str| {
                    (
                        attr_num(node, a).unwrap_or(0.0),
                        attr_num(node, b).unwrap_or(0.0),
                    )
                };
                connectors.push((p("x1", "y1"), p("x2", "y2")));
            }
            "polyline" => {
                if let Some(ends) = node.attribute("points").and_then(polyline_endpoints) {
                    connectors.push(ends);
                }
            }
            "path" => {
                if let Some(ends) = node.attribute("d").and_then(open_path_endpoints) {
                    connectors.push(ends);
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
                    warnings.push(ValidationError::new("ai_copy_fragment", format!(
                            "copywriting-style slogan/fragment detected ('{}'); state the concrete subject and fact instead",
                            text.chars().take(28).collect::<String>()
                        ), Some("text")));
                }

                if !reported_pause_comma && is_heading && has_slide_pause_comma(&text) {
                    reported_pause_comma = true;
                    warnings.push(ValidationError::new("slide_pause_comma", format!(
                            "unnecessary pause comma '、' in slide heading ('{}'); remove filler commas for single-glance readability",
                            text.chars().take(28).collect::<String>()
                        ), Some("text")));
                }
            }
            _ => {}
        }
    }

    // 1. card_overload (scaled by page rhythm level). Boxes that are diagram nodes
    // (joined to another box by a line/arrow, or inside a declared diagram group) are
    // not cards and are left out of the count.
    let diagram_nodes = linked_card_indices(&cards, &connectors);
    let plain_cards: Vec<&CardRect> = cards
        .iter()
        .enumerate()
        .filter(|(i, c)| !c.declared_diagram && !diagram_nodes.contains(i))
        .map(|(_, c)| c)
        .collect();
    let rounded_cards = plain_cards.iter().filter(|c| c.rounded).count();
    let card_dims: Vec<(f64, f64)> = plain_cards.iter().map(|c| (c.w, c.h)).collect();
    let max_same_size_cards = max_matching_rect_group(&card_dims);
    let too_many_rounded = limits
        .max_rounded_cards
        .is_some_and(|max| rounded_cards >= max);
    let too_many_identical = limits
        .max_identical_cards
        .is_some_and(|max| max_same_size_cards >= max);
    if too_many_rounded || too_many_identical {
        warnings.push(ValidationError::new("card_overload", format!(
                "card grid overload for page_rhythm {level} (rounded_cards={rounded_cards}, identical_size_cards={max_same_size_cards}; level {level} allows fewer than {} rounded / {} same-size cards); prefer whitespace, alignment, and hairline dividers over boxed cards, or raise page_rhythm if this page is meant to be dense (boxes joined by lines/arrows count as a diagram, not cards)",
                limits.max_rounded_cards.map_or("any".to_string(), |n| n.to_string()),
                limits.max_identical_cards.map_or("any".to_string(), |n| n.to_string()),
            ), Some("rect")));
    }

    // 2. flat_hierarchy
    if font_sizes.len() >= 4 {
        font_sizes.sort_by(|a, b| a.total_cmp(b));
        let max_fs = *font_sizes.last().unwrap_or(&16.0);
        let median_fs = font_sizes[font_sizes.len() / 2];
        if median_fs > 0.0 && (max_fs / median_fs) < 1.6 {
            warnings.push(ValidationError::new("flat_hierarchy", format!(
                    "weak typographic hierarchy (max {max_fs:.0}px vs median {median_fs:.0}px, ratio {:.2}x < 1.6x); establish a clear focal point, e.g. raise the main heading to >= {:.0}px or shrink body text",
                    max_fs / median_fs,
                    (median_fs * 1.6).ceil()
                ), Some("text")));
        }
    }

    // 3. text_wall / rhythm_underfilled (scaled by page rhythm level)
    if let Some(max) = limits.max_weighted_chars
        && weighted_chars > max
    {
        let next = PageRhythm::from_level(i64::from(level) + 1)
            .map(|r| {
                format!(
                    ", or raise page_rhythm to {} if this page is meant to carry detail",
                    r.level()
                )
            })
            .unwrap_or_default();
        warnings.push(ValidationError::new("text_wall", format!(
                "slide text density (~{weighted_chars:.0} CJK-equivalent chars) exceeds the page_rhythm {level} limit of {max:.0}; trim slide copy and move detail into speaker_notes{next}"
            ), Some("text")));
    }
    if let Some(min) = limits.min_weighted_chars
        && weighted_chars < min
    {
        warnings.push(ValidationError::new("rhythm_underfilled", format!(
                "page_rhythm {level} declares an information-dense page but it holds only ~{weighted_chars:.0} CJK-equivalent chars (< {min:.0}); add the supporting facts, numbers and annotations, or lower page_rhythm"
            ), Some("text")));
    }

    // 4. color_noise
    if chromatic_colors.len() >= 4 || gradient_count >= 2 {
        warnings.push(ValidationError::new("color_noise", format!(
                "excessive color/gradient decoration ({} chromatic colors, {} gradients); keep 90% neutral and limit accents to 1-2 colors",
                chromatic_colors.len(),
                gradient_count
            ), None));
    }

    // 5. emoji_clutter
    if found_emoji {
        warnings.push(ValidationError::new("emoji_clutter", "emoji detected in slide text; use bundled vector icons (<use href=\"#icon-...\"/>) instead", Some("text")));
    }

    // 6. ai_buzzword
    if !found_buzzwords.is_empty() {
        let joined: Vec<&str> = found_buzzwords.into_iter().collect();
        warnings.push(ValidationError::new("ai_buzzword", format!(
                "AI cliché / vague buzzword detected ({}); replace with concrete facts or plain wording",
                joined.join(", ")
            ), Some("text")));
    }

    // 7. generic_font_only
    if text_count >= 3 && specific_font_count == 0 {
        warnings.push(ValidationError::new("generic_font_only", "all <text> elements rely on unspecified or generic 'sans-serif' font; specify intentional font pairing (e.g. Noto Sans JP / Helvetica Neue / JetBrains Mono)", Some("text")));
    }
}

/// Start and end point of a connector (line, polyline or open path).
type Segment = ((f64, f64), (f64, f64));

/// A card-sized `<rect>` found while scanning the slide.
struct CardRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rounded: bool,
    declared_diagram: bool,
}

/// Max distance (px) between a connector end and a box edge for the two to count as joined.
const CONNECTOR_SNAP_PX: f64 = 24.0;

fn distance_to_rect((px, py): (f64, f64), c: &CardRect) -> f64 {
    let dx = (c.x - px).max(0.0).max(px - (c.x + c.w));
    let dy = (c.y - py).max(0.0).max(py - (c.y + c.h));
    (dx * dx + dy * dy).sqrt()
}

/// Indices of cards joined to a *different* card by at least one connector.
fn linked_card_indices(cards: &[CardRect], connectors: &[Segment]) -> BTreeSet<usize> {
    let near = |p: (f64, f64)| -> Vec<usize> {
        cards
            .iter()
            .enumerate()
            .filter(|(_, c)| distance_to_rect(p, c) <= CONNECTOR_SNAP_PX)
            .map(|(i, _)| i)
            .collect()
    };
    let mut linked = BTreeSet::new();
    for &(start, end) in connectors {
        let (a, b) = (near(start), near(end));
        for &i in &a {
            for &j in &b {
                if i != j {
                    linked.insert(i);
                    linked.insert(j);
                }
            }
        }
    }
    linked
}

/// True inside `<g data-diagram="...">` that also draws at least one line, path or polyline
/// (axes, connectors), so a bare card grid cannot opt out just by declaring itself a diagram.
fn inside_declared_diagram(node: Node<'_, '_>) -> bool {
    node.ancestors()
        .filter(|a| a.is_element() && a.attribute("data-diagram").is_some())
        .any(|g| {
            g.descendants().any(|d| {
                d.is_element() && matches!(d.tag_name().name(), "line" | "path" | "polyline")
            })
        })
}

fn parse_numbers(raw: &str) -> Vec<f64> {
    raw.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|t| !t.is_empty())
        .filter_map(|t| t.parse().ok())
        .collect()
}

fn polyline_endpoints(points: &str) -> Option<Segment> {
    let nums = parse_numbers(points);
    if nums.len() < 4 {
        return None;
    }
    let n = nums.len() & !1;
    Some(((nums[0], nums[1]), (nums[n - 2], nums[n - 1])))
}

/// Start and end points of an open path built from M/L/H/V/C/S/Q/T commands
/// (absolute or relative). Closed (`Z`) or arc paths are shapes, not connectors.
fn open_path_endpoints(d: &str) -> Option<Segment> {
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() && ch != 'e' && ch != 'E' {
            if !cur.trim().is_empty() {
                tokens.push(cur.clone());
            }
            cur.clear();
            tokens.push(ch.to_string());
        } else if ch == '-' && !cur.trim().is_empty() && !cur.ends_with(['e', 'E', ' ', ',']) {
            tokens.push(cur.clone());
            cur = "-".to_string();
        } else {
            cur.push(ch);
        }
    }
    if !cur.trim().is_empty() {
        tokens.push(cur);
    }

    let mut pos = (0.0_f64, 0.0_f64);
    let mut start: Option<(f64, f64)> = None;
    let mut i = 0;
    while i < tokens.len() {
        let cmd = tokens[i].chars().next()?;
        let nums = tokens
            .get(i + 1)
            .map(|t| parse_numbers(t))
            .unwrap_or_default();
        let rel = cmd.is_ascii_lowercase();
        let stride = match cmd.to_ascii_uppercase() {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'S' | 'Q' => 4,
            'C' => 6,
            _ => return None, // Z, A or unknown: not a simple connector
        };
        if nums.is_empty() || !nums.len().is_multiple_of(stride) {
            return None;
        }
        for seg in nums.chunks(stride) {
            let next = match cmd.to_ascii_uppercase() {
                'H' => (if rel { pos.0 + seg[0] } else { seg[0] }, pos.1),
                'V' => (pos.0, if rel { pos.1 + seg[0] } else { seg[0] }),
                _ => {
                    let (x, y) = (seg[stride - 2], seg[stride - 1]);
                    if rel { (pos.0 + x, pos.1 + y) } else { (x, y) }
                }
            };
            pos = next;
            start.get_or_insert(pos);
        }
        i += 2;
    }
    Some((start?, pos))
}

fn inside_metadata_or_marker(node: Node<'_, '_>) -> bool {
    node.ancestors().any(|a| {
        a.is_element()
            && (a.tag_name().name() == "metadata"
                || super::chart::is_chart_marker_group(a)
                || super::table::is_table_marker_group(a))
    })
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
    use crate::store::PageRhythm;
    use crate::svg::{validate_svg, validate_svg_with_rhythm};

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

    fn codes_for(svg: &str, rhythm: Option<PageRhythm>) -> Vec<String> {
        let report = validate_svg_with_rhythm(svg, rhythm);
        assert!(report.valid, "{:?}", report.errors);
        report.warnings.into_iter().map(|w| w.code).collect()
    }

    fn text_svg(weighted: usize) -> String {
        // `weighted` CJK chars plus 10 ASCII words (= 20 weighted chars) in a tspan.
        let japanese = "あ".repeat(weighted - 20);
        let english = "word ".repeat(10);
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">
                <text x="80" y="160">{japanese}<tspan>{english}</tspan></text>
            </svg>"#
        )
    }

    #[test]
    fn text_wall_threshold_follows_page_rhythm_level() {
        for (rhythm, limit) in [
            (PageRhythm::Statement, 80),
            (PageRhythm::Focus, 160),
            (PageRhythm::Standard, 300),
            (PageRhythm::Dense, 550),
        ] {
            let at = codes_for(&text_svg(limit), Some(rhythm));
            assert!(
                !at.iter().any(|c| c == "text_wall"),
                "{rhythm:?} at limit: {at:?}"
            );
            let over = codes_for(&text_svg(limit + 1), Some(rhythm));
            assert!(
                over.iter().any(|c| c == "text_wall"),
                "{rhythm:?} over limit: {over:?}"
            );
        }
        let free = codes_for(&text_svg(2000), Some(PageRhythm::Free));
        assert!(!free.iter().any(|c| c == "text_wall"));
        // No rhythm = level 3.
        assert!(
            !codes_for(&text_svg(300), None)
                .iter()
                .any(|c| c == "text_wall")
        );
        assert!(
            codes_for(&text_svg(301), None)
                .iter()
                .any(|c| c == "text_wall")
        );
    }

    #[test]
    fn root_data_page_rhythm_attribute_sets_level_unless_overridden() {
        let svg = text_svg(120).replacen("<svg ", r#"<svg data-page-rhythm="1" "#, 1);
        assert!(codes_for(&svg, None).iter().any(|c| c == "text_wall"));
        assert!(
            !codes_for(&svg, Some(PageRhythm::Standard))
                .iter()
                .any(|c| c == "text_wall")
        );
        let bad = text_svg(120).replacen("<svg ", r#"<svg data-page-rhythm="9" "#, 1);
        assert!(
            codes_for(&bad, None)
                .iter()
                .any(|c| c == "invalid_page_rhythm")
        );
    }

    fn boxes(extra: &str, wrap_group: Option<&str>) -> String {
        let rects: String = (0..3)
            .map(|i| {
                format!(
                    r##"<rect x="{}" y="260" width="240" height="160" fill="#F3F4F6" stroke="#9CA3AF"/>"##,
                    80 + i * 400
                )
            })
            .collect();
        let body = match wrap_group {
            Some(attr) => format!("<g {attr}>{rects}{extra}</g>"),
            None => format!("{rects}{extra}"),
        };
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">{body}</svg>"#)
    }

    #[test]
    fn boxes_joined_by_connectors_are_a_diagram_not_cards() {
        let overload = |svg: &str| {
            codes_for(svg, Some(PageRhythm::Standard))
                .iter()
                .any(|c| c == "card_overload")
        };
        // Three same-size boxes alone: a card grid.
        assert!(overload(&boxes("", None)));
        // Joined by arrows (line + arrowhead, and a relative path): a process flow.
        let arrows = r##"<line x1="320" y1="340" x2="470" y2="340" stroke="#6B7280"/>
            <polygon points="470,332 480,340 470,348" fill="#6B7280"/>
            <path d="M720 340 h150 l0 0" stroke="#6B7280" fill="none"/>"##;
        assert!(!overload(&boxes(arrows, None)));
        // A line touching only one box does not make a diagram.
        let dangling = r##"<line x1="320" y1="340" x2="380" y2="600" stroke="#6B7280"/>"##;
        assert!(overload(&boxes(dangling, None)));
        // Declared diagram groups need to draw lines (axes/connectors) to opt out.
        let axes = r##"<line x1="640" y1="200" x2="640" y2="560" stroke="#9CA3AF"/>"##;
        assert!(!overload(&boxes(axes, Some(r#"data-diagram="matrix""#))));
        assert!(overload(&boxes("", Some(r#"data-diagram="matrix""#))));
    }

    #[test]
    fn open_path_endpoints_follow_absolute_and_relative_commands() {
        use super::open_path_endpoints;
        assert_eq!(
            open_path_endpoints("M10 20 L30 40 H50"),
            Some(((10.0, 20.0), (50.0, 40.0)))
        );
        assert_eq!(
            open_path_endpoints("m10,20 c5,0 10,5 10,10 v-5"),
            Some(((10.0, 20.0), (20.0, 25.0)))
        );
        assert_eq!(open_path_endpoints("M0 0 L10 0 L10 10 Z"), None);
        assert_eq!(open_path_endpoints("M0 0 A5 5 0 0 1 10 10"), None);
    }

    #[test]
    fn dense_levels_warn_when_underfilled() {
        let sparse = text_svg(120);
        for (rhythm, expect) in [
            (PageRhythm::Statement, false),
            (PageRhythm::Focus, false),
            (PageRhythm::Standard, false),
            (PageRhythm::Dense, true),
            (PageRhythm::Free, true),
        ] {
            let codes = codes_for(&sparse, Some(rhythm));
            assert_eq!(
                codes.iter().any(|c| c == "rhythm_underfilled"),
                expect,
                "{rhythm:?}: {codes:?}"
            );
        }
        assert!(
            !codes_for(&text_svg(320), Some(PageRhythm::Free))
                .iter()
                .any(|c| c == "rhythm_underfilled")
        );
    }

    #[test]
    fn card_overload_threshold_follows_page_rhythm_level() {
        let cards = |n: usize| {
            let rects: String = (0..n)
                .map(|i| {
                    format!(
                        r##"<rect x="{}" y="200" width="200" height="200" rx="8" fill="#FFFFFF"/>"##,
                        40 + i * 240
                    )
                })
                .collect();
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720">{rects}</svg>"#
            )
        };
        let has = |n, r| {
            codes_for(&cards(n), Some(r))
                .iter()
                .any(|c| c == "card_overload")
        };
        assert!(has(2, PageRhythm::Statement));
        assert!(!has(2, PageRhythm::Focus));
        assert!(has(3, PageRhythm::Standard));
        assert!(!has(4, PageRhythm::Dense));
        assert!(has(5, PageRhythm::Dense));
        assert!(!has(5, PageRhythm::Free));
    }
}
