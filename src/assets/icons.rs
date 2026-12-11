//! Bundled MIT-licensed curated 24x24 vector icons for `<use href="#icon-<name>"/>`.

use std::borrow::Cow;
use std::collections::BTreeSet;

pub const ICON_PREFIX: &str = "icon-";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconAsset {
    pub name: &'static str,
    /// Inner SVG primitives in a `0 0 24 24` coordinate space (stroke-based, fill="none").
    pub primitives: &'static str,
}

const ICONS: &[IconAsset] = &[
    IconAsset {
        name: "arrow-right",
        primitives: r#"<line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/>"#,
    },
    IconAsset {
        name: "arrow-up-right",
        primitives: r#"<line x1="7" y1="17" x2="17" y2="7"/><polyline points="7 7 17 7 17 17"/>"#,
    },
    IconAsset {
        name: "trending-up",
        primitives: r#"<polyline points="22 7 13.5 15.5 8.5 10.5 2 17"/><polyline points="16 7 22 7 22 13"/>"#,
    },
    IconAsset {
        name: "trending-down",
        primitives: r#"<polyline points="22 17 13.5 8.5 8.5 13.5 2 7"/><polyline points="16 17 22 17 22 11"/>"#,
    },
    IconAsset {
        name: "refresh",
        primitives: r#"<path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><polyline points="3 3 3 8 8 8"/><path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16"/><polyline points="16 16 21 16 21 21"/>"#,
    },
    IconAsset {
        name: "chevron-right",
        primitives: r#"<polyline points="9 18 15 12 9 6"/>"#,
    },
    IconAsset {
        name: "check",
        primitives: r#"<polyline points="20 6 9 17 4 12"/>"#,
    },
    IconAsset {
        name: "check-circle",
        primitives: r#"<circle cx="12" cy="12" r="10"/><polyline points="9 12 11 14 15 10"/>"#,
    },
    IconAsset {
        name: "x-circle",
        primitives: r#"<circle cx="12" cy="12" r="10"/><line x1="15" y1="9" x2="9" y2="15"/><line x1="9" y1="9" x2="15" y2="15"/>"#,
    },
    IconAsset {
        name: "alert-triangle",
        primitives: r#"<polygon points="12 3 22 20 2 20"/><line x1="12" y1="9" x2="12" y2="14"/><line x1="12" y1="17" x2="12.01" y2="17"/>"#,
    },
    IconAsset {
        name: "shield",
        primitives: r#"<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>"#,
    },
    IconAsset {
        name: "lock",
        primitives: r#"<rect x="4" y="11" width="16" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>"#,
    },
    IconAsset {
        name: "target",
        primitives: r#"<circle cx="12" cy="12" r="10"/><circle cx="12" cy="12" r="6"/><circle cx="12" cy="12" r="2"/>"#,
    },
    IconAsset {
        name: "briefcase",
        primitives: r#"<rect x="2" y="7" width="20" height="14" rx="2"/><path d="M16 7V5a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v2"/>"#,
    },
    IconAsset {
        name: "building",
        primitives: r#"<rect x="4" y="2" width="16" height="20"/><line x1="9" y1="6" x2="9" y2="6.01"/><line x1="15" y1="6" x2="15" y2="6.01"/><line x1="9" y1="10" x2="9" y2="10.01"/><line x1="15" y1="10" x2="15" y2="10.01"/><line x1="9" y1="14" x2="9" y2="14.01"/><line x1="15" y1="14" x2="15" y2="14.01"/><line x1="9" y1="22" x2="9" y2="18"/><line x1="15" y1="22" x2="15" y2="18"/>"#,
    },
    IconAsset {
        name: "users",
        primitives: r#"<circle cx="9" cy="7" r="4"/><path d="M2 21v-2a4 4 0 0 1 4-4h6a4 4 0 0 1 4 4v2"/><circle cx="17" cy="8" r="3"/><path d="M22 21v-2a3 3 0 0 0-3-3h-1"/>"#,
    },
    IconAsset {
        name: "user",
        primitives: r#"<circle cx="12" cy="8" r="4"/><path d="M4 21v-2a5 5 0 0 1 5-5h6a5 5 0 0 1 5 5v2"/>"#,
    },
    IconAsset {
        name: "globe",
        primitives: r#"<circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><ellipse cx="12" cy="12" rx="4" ry="10"/>"#,
    },
    IconAsset {
        name: "award",
        primitives: r#"<circle cx="12" cy="8" r="6"/><polyline points="8.21 13.89 7 23 12 20 17 23 15.79 13.88"/>"#,
    },
    IconAsset {
        name: "flag",
        primitives: r#"<line x1="4" y1="22" x2="4" y2="3"/><path d="M4 4h14l-3 5 3 5H4"/>"#,
    },
    IconAsset {
        name: "bar-chart",
        primitives: r#"<line x1="18" y1="20" x2="18" y2="10"/><line x1="12" y1="20" x2="12" y2="4"/><line x1="6" y1="20" x2="6" y2="14"/>"#,
    },
    IconAsset {
        name: "pie-chart",
        primitives: r#"<circle cx="12" cy="12" r="10"/><line x1="12" y1="2" x2="12" y2="12"/><line x1="12" y1="12" x2="20.6" y2="17"/>"#,
    },
    IconAsset {
        name: "activity",
        primitives: r#"<polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/>"#,
    },
    IconAsset {
        name: "database",
        primitives: r#"<ellipse cx="12" cy="5" rx="9" ry="3"/><path d="M3 5v14a9 3 0 0 0 18 0V5"/><path d="M3 12a9 3 0 0 0 18 0"/>"#,
    },
    IconAsset {
        name: "layers",
        primitives: r#"<polygon points="12 2 2 7 12 12 22 7"/><polyline points="2 12 12 17 22 12"/><polyline points="2 17 12 22 22 17"/>"#,
    },
    IconAsset {
        name: "sliders",
        primitives: r#"<line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/><line x1="1" y1="14" x2="7" y2="14"/><line x1="9" y1="8" x2="15" y2="8"/><line x1="17" y1="16" x2="23" y2="16"/>"#,
    },
    IconAsset {
        name: "cpu",
        primitives: r#"<rect x="5" y="5" width="14" height="14" rx="2"/><rect x="9" y="9" width="6" height="6"/><line x1="9" y1="2" x2="9" y2="5"/><line x1="15" y1="2" x2="15" y2="5"/><line x1="9" y1="19" x2="9" y2="22"/><line x1="15" y1="19" x2="15" y2="22"/><line x1="2" y1="9" x2="5" y2="9"/><line x1="2" y1="15" x2="5" y2="15"/><line x1="19" y1="9" x2="22" y2="9"/><line x1="19" y1="15" x2="22" y2="15"/>"#,
    },
    IconAsset {
        name: "code",
        primitives: r#"<polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/>"#,
    },
    IconAsset {
        name: "terminal",
        primitives: r#"<polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/>"#,
    },
    IconAsset {
        name: "cloud",
        primitives: r#"<path d="M18 10h-1.26A8 8 0 1 0 9 20h9a5 5 0 0 0 0-10z"/>"#,
    },
    IconAsset {
        name: "server",
        primitives: r#"<rect x="2" y="3" width="20" height="8" rx="2"/><rect x="2" y="13" width="20" height="8" rx="2"/><line x1="6" y1="7" x2="6.01" y2="7"/><line x1="6" y1="17" x2="6.01" y2="17"/>"#,
    },
    IconAsset {
        name: "zap",
        primitives: r#"<polygon points="13 2 3 14 12 14 11 22 21 10 12 10"/>"#,
    },
    IconAsset {
        name: "clock",
        primitives: r#"<circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/>"#,
    },
    IconAsset {
        name: "calendar",
        primitives: r#"<rect x="3" y="4" width="18" height="18" rx="2"/><line x1="16" y1="2" x2="16" y2="6"/><line x1="8" y1="2" x2="8" y2="6"/><line x1="3" y1="10" x2="21" y2="10"/>"#,
    },
    IconAsset {
        name: "file-text",
        primitives: r#"<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="8" y1="13" x2="16" y2="13"/><line x1="8" y1="17" x2="16" y2="17"/>"#,
    },
    IconAsset {
        name: "sparkles",
        primitives: r#"<path d="M12 3l2 6 6 2-6 2-2 6-2-6-6-2 6-2z"/><path d="M19 3l1 3 3 1-3 1-1 3-1-3-3-1 3-1z"/>"#,
    },
];

pub fn list_icons() -> &'static [IconAsset] {
    ICONS
}

pub fn get_icon(name: &str) -> Option<&'static IconAsset> {
    let key = name.strip_prefix(ICON_PREFIX).unwrap_or(name);
    ICONS.iter().find(|i| i.name == key)
}

/// Injects `<defs><g id="icon-...">...</g></defs>` for any `#icon-<name>` referenced via `<use>`
/// that is not already defined in the SVG. Returns `Cow::Borrowed` when no injection is needed.
pub fn inject_referenced_icons(svg: &str) -> Cow<'_, str> {
    if !svg.contains("#icon-") {
        return Cow::Borrowed(svg);
    }
    let mut needed: BTreeSet<&'static str> = BTreeSet::new();
    let mut rest = svg;
    while let Some(pos) = rest.find("#icon-") {
        let after = &rest[pos + 6..];
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .unwrap_or(after.len());
        let name = &after[..end];
        if let Some(icon) = get_icon(name) {
            let id_marker = format!("id=\"icon-{}\"", icon.name);
            if !svg.contains(&id_marker) {
                needed.insert(icon.name);
            }
        }
        rest = &after[end..];
    }
    if needed.is_empty() {
        return Cow::Borrowed(svg);
    }

    let Some(svg_start) = svg.find("<svg") else {
        return Cow::Borrowed(svg);
    };
    let Some(tag_end_rel) = svg[svg_start..].find('>') else {
        return Cow::Borrowed(svg);
    };
    let insert_pos = svg_start + tag_end_rel + 1;

    let mut defs = String::from("\n<defs data-rust-pptx-icons=\"true\">");
    for name in needed {
        if let Some(icon) = get_icon(name) {
            defs.push_str(&format!(
                "<g id=\"icon-{}\" fill=\"none\">{}</g>",
                icon.name, icon.primitives
            ));
        }
    }
    defs.push_str("</defs>\n");

    let mut out = String::with_capacity(svg.len() + defs.len());
    out.push_str(&svg[..insert_pos]);
    out.push_str(&defs);
    out.push_str(&svg[insert_pos..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_icons_count_and_injection() {
        assert_eq!(list_icons().len(), 36);
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><use href="#icon-shield" x="80" y="80" width="48" height="48" stroke="#18181B" stroke-width="2"/></svg>"##;
        let expanded = inject_referenced_icons(svg);
        assert!(expanded.contains(r#"id="icon-shield""#));
        assert!(crate::svg::validate_svg(&expanded).valid);
    }
}
