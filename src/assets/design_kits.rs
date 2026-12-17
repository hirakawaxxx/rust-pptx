//! Built-in read-only Design Kit, Brand, and Layout presets embedded in the binary.

use crate::store::models::{
    Brand, BrandColors, BrandSpacing, BrandTokens, BrandTypography, Kit, KitSourceKind, Layout,
    LayoutPageType, PageRhythm,
};

pub const BUILTIN_PREFIX: &str = "builtin:";
const BUILTIN_CREATED_AT: &str = "builtin";
pub const BUILTIN_CORE_KIT_ID: &str = "builtin:presentation-core";

pub fn is_builtin_id(id: &str) -> bool {
    id.starts_with(BUILTIN_PREFIX)
}

pub fn builtin_kits() -> Vec<Kit> {
    vec![Kit {
        id: BUILTIN_CORE_KIT_ID.to_string(),
        name: "Presentation Core".to_string(),
        description: Some(
            "Built-in anti-slop wireframe layout catalog (11 page structures) and 3 starter brands."
                .to_string(),
        ),
        source_kind: KitSourceKind::Builtin,
        source_ref: Some("bundled".to_string()),
        is_builtin: true,
        created_at: BUILTIN_CREATED_AT.to_string(),
    }]
}

pub fn builtin_brands() -> Vec<Brand> {
    vec![
        Brand {
            id: "builtin:editorial-light".to_string(),
            kit_id: Some(BUILTIN_CORE_KIT_ID.to_string()),
            name: "Editorial Light".to_string(),
            tokens: BrandTokens {
                colors: BrandColors {
                    bg: "#F7F6F2".to_string(),
                    surface: "#FFFFFF".to_string(),
                    primary: "#18181B".to_string(),
                    accent: "#B45309".to_string(),
                    text: "#18181B".to_string(),
                    muted: "#52525B".to_string(),
                    border: "#E4E4E7".to_string(),
                    dark_bg: Some("#18181B".to_string()),
                    dark_text: Some("#F7F6F2".to_string()),
                },
                typography: BrandTypography {
                    heading_font: "Noto Sans JP".to_string(),
                    body_font: "Noto Sans JP".to_string(),
                    mono_font: Some("JetBrains Mono".to_string()),
                    title_size: 48,
                    heading_size: 28,
                    body_size: 16,
                    caption_size: 12,
                },
                spacing: BrandSpacing {
                    margin_x: 64,
                    margin_y: 48,
                    gutter: 24,
                    radius: 0,
                },
            },
            guidelines: Some(
                "Paper-like off-white canvas, hairline dividers, generous whitespace, no rounded cards, one accent color only. Use dark_bg/dark_text for section dividers or closing slides."
                    .to_string(),
            ),
            is_builtin: true,
            created_at: BUILTIN_CREATED_AT.to_string(),
        },
        Brand {
            id: "builtin:corporate-clean".to_string(),
            kit_id: Some(BUILTIN_CORE_KIT_ID.to_string()),
            name: "Corporate Clean".to_string(),
            tokens: BrandTokens {
                colors: BrandColors {
                    bg: "#FFFFFF".to_string(),
                    surface: "#F4F6F9".to_string(),
                    primary: "#0F2942".to_string(),
                    accent: "#1D6FA5".to_string(),
                    text: "#111827".to_string(),
                    muted: "#4B5563".to_string(),
                    border: "#D1D9E6".to_string(),
                    dark_bg: Some("#0F2942".to_string()),
                    dark_text: Some("#FFFFFF".to_string()),
                },
                typography: BrandTypography {
                    heading_font: "Noto Sans JP".to_string(),
                    body_font: "Noto Sans JP".to_string(),
                    mono_font: Some("JetBrains Mono".to_string()),
                    title_size: 44,
                    heading_size: 26,
                    body_size: 15,
                    caption_size: 12,
                },
                spacing: BrandSpacing {
                    margin_x: 64,
                    margin_y: 48,
                    gutter: 24,
                    radius: 2,
                },
            },
            guidelines: Some(
                "Crisp white canvas with deep navy authority for IR, executive proposals, and strategy decks. Prefer action headlines, hairline tables, and restrained accents."
                    .to_string(),
            ),
            is_builtin: true,
            created_at: BUILTIN_CREATED_AT.to_string(),
        },
        Brand {
            id: "builtin:technical-dark".to_string(),
            kit_id: Some(BUILTIN_CORE_KIT_ID.to_string()),
            name: "Technical Dark".to_string(),
            tokens: BrandTokens {
                colors: BrandColors {
                    bg: "#0F172A".to_string(),
                    surface: "#1E293B".to_string(),
                    primary: "#F8FAFC".to_string(),
                    accent: "#38BDF8".to_string(),
                    text: "#F1F5F9".to_string(),
                    muted: "#94A3B8".to_string(),
                    border: "#334155".to_string(),
                    dark_bg: Some("#020617".to_string()),
                    dark_text: Some("#F8FAFC".to_string()),
                },
                typography: BrandTypography {
                    heading_font: "Noto Sans JP".to_string(),
                    body_font: "Noto Sans JP".to_string(),
                    mono_font: Some("JetBrains Mono".to_string()),
                    title_size: 46,
                    heading_size: 28,
                    body_size: 16,
                    caption_size: 12,
                },
                spacing: BrandSpacing {
                    margin_x: 64,
                    margin_y: 48,
                    gutter: 24,
                    radius: 4,
                },
            },
            guidelines: Some(
                "High-contrast dark slate for technical talks and product architecture decks. Keep surfaces flat, avoid neon gradients, and use monospace labels for IDs/metrics."
                    .to_string(),
            ),
            is_builtin: true,
            created_at: BUILTIN_CREATED_AT.to_string(),
        },
    ]
}

struct BuiltinLayoutSpec {
    id: &'static str,
    name: &'static str,
    page_type: LayoutPageType,
    page_rhythm: PageRhythm,
    svg_content: &'static str,
}

const BUILTIN_LAYOUTS: &[BuiltinLayoutSpec] = &[
    BuiltinLayoutSpec {
        id: "builtin:cover-editorial",
        name: "Cover — Editorial",
        page_type: LayoutPageType::Cover,
        page_rhythm: PageRhythm::Statement,
        svg_content: include_str!("../../assets/layouts/cover_editorial.svg"),
    },
    BuiltinLayoutSpec {
        id: "builtin:toc-numbered",
        name: "TOC — Numbered List",
        page_type: LayoutPageType::Toc,
        page_rhythm: PageRhythm::Focus,
        svg_content: include_str!("../../assets/layouts/toc_numbered.svg"),
    },
    BuiltinLayoutSpec {
        id: "builtin:section-split",
        name: "Section — Split Divider",
        page_type: LayoutPageType::Section,
        page_rhythm: PageRhythm::Statement,
        svg_content: include_str!("../../assets/layouts/section_split.svg"),
    },
    BuiltinLayoutSpec {
        id: "builtin:content-kpi-hero",
        name: "Content — KPI Hero + Visual",
        page_type: LayoutPageType::Content,
        page_rhythm: PageRhythm::Focus,
        svg_content: include_str!("../../assets/layouts/content_kpi_hero.svg"),
    },
    BuiltinLayoutSpec {
        id: "builtin:content-asymmetric-split",
        name: "Content — Asymmetric Split (35/65)",
        page_type: LayoutPageType::Content,
        page_rhythm: PageRhythm::Standard,
        svg_content: include_str!("../../assets/layouts/content_asymmetric_split.svg"),
    },
    BuiltinLayoutSpec {
        id: "builtin:content-comparison-table",
        name: "Content — Hairline Comparison Table",
        page_type: LayoutPageType::Content,
        page_rhythm: PageRhythm::Dense,
        svg_content: include_str!("../../assets/layouts/content_comparison_table.svg"),
    },
    BuiltinLayoutSpec {
        id: "builtin:content-timeline",
        name: "Content — Horizontal Timeline",
        page_type: LayoutPageType::Content,
        page_rhythm: PageRhythm::Standard,
        svg_content: include_str!("../../assets/layouts/content_timeline.svg"),
    },
    BuiltinLayoutSpec {
        id: "builtin:content-process-flow",
        name: "Content — 3-Step Process Flow",
        page_type: LayoutPageType::Content,
        page_rhythm: PageRhythm::Standard,
        svg_content: include_str!("../../assets/layouts/content_process_flow.svg"),
    },
    BuiltinLayoutSpec {
        id: "builtin:content-two-column-prose",
        name: "Content — Two-Column Prose",
        page_type: LayoutPageType::Content,
        page_rhythm: PageRhythm::Dense,
        svg_content: include_str!("../../assets/layouts/content_two_column_prose.svg"),
    },
    BuiltinLayoutSpec {
        id: "builtin:content-quote-focus",
        name: "Content — Single Insight / Quote",
        page_type: LayoutPageType::Content,
        page_rhythm: PageRhythm::Focus,
        svg_content: include_str!("../../assets/layouts/content_quote_focus.svg"),
    },
    BuiltinLayoutSpec {
        id: "builtin:ending-summary",
        name: "Ending — 3 Decisions Summary",
        page_type: LayoutPageType::Ending,
        page_rhythm: PageRhythm::Standard,
        svg_content: include_str!("../../assets/layouts/ending_summary.svg"),
    },
];

pub fn builtin_layouts() -> Vec<Layout> {
    BUILTIN_LAYOUTS
        .iter()
        .map(|spec| Layout {
            id: spec.id.to_string(),
            kit_id: Some(BUILTIN_CORE_KIT_ID.to_string()),
            name: spec.name.to_string(),
            page_type: spec.page_type,
            page_rhythm: Some(spec.page_rhythm),
            svg_content: spec.svg_content.to_string(),
            is_builtin: true,
            created_at: BUILTIN_CREATED_AT.to_string(),
        })
        .collect()
}
