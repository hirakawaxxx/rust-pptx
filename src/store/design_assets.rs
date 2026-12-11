use std::str::FromStr;

use anyhow::{Context, Result, bail};
use roxmltree::Document;
use rusqlite::{OptionalExtension, Row, params};

use crate::assets::design_kits::{builtin_brands, builtin_kits, builtin_layouts, is_builtin_id};

use super::Store;
use super::crud::{new_id, now_iso8601, parse_opt_page_rhythm};
use super::models::{
    Brand, BrandTokens, Kit, KitSourceKind, Layout, LayoutPageType, LayoutSlot, SaveBrandInput,
    SaveKitInput, SaveLayoutInput,
};

/// Extracts declared `data-pptx-bounds="x y w h"` slot frames from a layout SVG.
pub fn extract_layout_slots(svg_content: &str) -> Vec<LayoutSlot> {
    let Ok(doc) = Document::parse(svg_content) else {
        return Vec::new();
    };
    let mut slots = Vec::new();
    for node in doc.descendants().filter(|n| n.is_element()) {
        let Some(bounds_raw) = node.attribute("data-pptx-bounds") else {
            continue;
        };
        let nums: Vec<f64> = bounds_raw
            .split_whitespace()
            .filter_map(|part| part.parse::<f64>().ok())
            .collect();
        if nums.len() != 4
            || !nums.iter().all(|v| v.is_finite())
            || nums[2] <= 0.0
            || nums[3] <= 0.0
        {
            continue;
        }
        let placeholder = node
            .attribute("data-pptx-placeholder")
            .or_else(|| node.attribute("id"))
            .unwrap_or("slot")
            .to_string();
        slots.push(LayoutSlot {
            placeholder,
            x: nums[0],
            y: nums[1],
            width: nums[2],
            height: nums[3],
        });
    }
    slots
}

fn map_kit(row: &Row<'_>) -> rusqlite::Result<Kit> {
    let kind_raw: String = row.get(3)?;
    let source_kind = KitSourceKind::from_str(&kind_raw).map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                err.to_string(),
            )),
        )
    })?;
    Ok(Kit {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        source_kind,
        source_ref: row.get(4)?,
        is_builtin: false,
        created_at: row.get(5)?,
    })
}

fn map_brand(row: &Row<'_>) -> rusqlite::Result<Brand> {
    let tokens_raw: String = row.get(3)?;
    let tokens: BrandTokens = serde_json::from_str(&tokens_raw).map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                err.to_string(),
            )),
        )
    })?;
    Ok(Brand {
        id: row.get(0)?,
        kit_id: row.get(1)?,
        name: row.get(2)?,
        tokens,
        guidelines: row.get(4)?,
        is_builtin: false,
        created_at: row.get(5)?,
    })
}

fn map_layout(row: &Row<'_>) -> rusqlite::Result<Layout> {
    let pt_raw: String = row.get(3)?;
    let page_type = LayoutPageType::from_str(&pt_raw).map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                err.to_string(),
            )),
        )
    })?;
    let page_rhythm = parse_opt_page_rhythm(4, row.get(4)?)?;
    Ok(Layout {
        id: row.get(0)?,
        kit_id: row.get(1)?,
        name: row.get(2)?,
        page_type,
        page_rhythm,
        svg_content: row.get(5)?,
        is_builtin: false,
        created_at: row.get(6)?,
    })
}

impl Store {
    pub fn list_kits(&self) -> Result<Vec<Kit>> {
        let mut kits = builtin_kits();
        let mut stmt = self.connection().prepare(
            "SELECT id, name, description, source_kind, source_ref, created_at
             FROM kits
             ORDER BY created_at DESC, name ASC",
        )?;
        for row in stmt.query_map([], map_kit)? {
            kits.push(row?);
        }
        Ok(kits)
    }

    pub fn get_kit(&self, id: &str) -> Result<Option<Kit>> {
        if is_builtin_id(id) {
            return Ok(builtin_kits().into_iter().find(|k| k.id == id));
        }
        let kit = self
            .connection()
            .query_row(
                "SELECT id, name, description, source_kind, source_ref, created_at
                 FROM kits WHERE id = ?1",
                params![id],
                map_kit,
            )
            .optional()?;
        Ok(kit)
    }

    pub fn save_kit(&self, input: SaveKitInput) -> Result<Kit> {
        if input.name.trim().is_empty() {
            bail!("kit name must not be empty");
        }
        if input.source_kind == KitSourceKind::Builtin {
            bail!("cannot save user kit with source_kind=builtin");
        }
        let id = match input.id {
            Some(ref existing) if is_builtin_id(existing) => {
                bail!("cannot modify built-in kit: {existing}")
            }
            Some(existing) if !existing.trim().is_empty() => existing,
            _ => new_id(),
        };
        let now = now_iso8601();
        self.connection().execute(
            "INSERT INTO kits (id, name, description, source_kind, source_ref, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                source_kind = excluded.source_kind,
                source_ref = excluded.source_ref",
            params![
                id,
                input.name,
                input.description,
                input.source_kind.as_str(),
                input.source_ref,
                now,
            ],
        )?;
        self.get_kit(&id)?.context("kit disappeared after save_kit")
    }

    pub fn list_brands(&self, kit_id: Option<&str>) -> Result<Vec<Brand>> {
        let mut brands: Vec<Brand> = builtin_brands()
            .into_iter()
            .filter(|b| kit_id.is_none_or(|k| b.kit_id.as_deref() == Some(k)))
            .collect();
        let mut stmt = self.connection().prepare(
            "SELECT id, kit_id, name, tokens_json, guidelines, created_at
             FROM brands
             WHERE (?1 IS NULL OR kit_id = ?1)
             ORDER BY created_at DESC, name ASC",
        )?;
        for row in stmt.query_map(params![kit_id], map_brand)? {
            brands.push(row?);
        }
        Ok(brands)
    }

    pub fn get_brand(&self, id: &str) -> Result<Option<Brand>> {
        if is_builtin_id(id) {
            return Ok(builtin_brands().into_iter().find(|b| b.id == id));
        }
        let brand = self
            .connection()
            .query_row(
                "SELECT id, kit_id, name, tokens_json, guidelines, created_at
                 FROM brands WHERE id = ?1",
                params![id],
                map_brand,
            )
            .optional()?;
        Ok(brand)
    }

    pub fn save_brand(&self, input: SaveBrandInput) -> Result<Brand> {
        if input.name.trim().is_empty() {
            bail!("brand name must not be empty");
        }
        let id = match input.id {
            Some(ref existing) if is_builtin_id(existing) => {
                bail!("cannot modify built-in brand: {existing}")
            }
            Some(existing) if !existing.trim().is_empty() => existing,
            _ => new_id(),
        };
        if let Some(ref kid) = input.kit_id
            && is_builtin_id(kid)
        {
            bail!("cannot attach user brand to built-in kit: {kid}");
        }
        let tokens_json = serde_json::to_string(&input.tokens)?;
        let now = now_iso8601();
        self.connection().execute(
            "INSERT INTO brands (id, kit_id, name, tokens_json, guidelines, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                kit_id = excluded.kit_id,
                name = excluded.name,
                tokens_json = excluded.tokens_json,
                guidelines = excluded.guidelines",
            params![
                id,
                input.kit_id,
                input.name,
                tokens_json,
                input.guidelines,
                now,
            ],
        )?;
        self.get_brand(&id)?
            .context("brand disappeared after save_brand")
    }

    pub fn list_layouts(
        &self,
        kit_id: Option<&str>,
        page_type: Option<LayoutPageType>,
    ) -> Result<Vec<Layout>> {
        let mut layouts: Vec<Layout> = builtin_layouts()
            .into_iter()
            .filter(|l| {
                kit_id.is_none_or(|k| l.kit_id.as_deref() == Some(k))
                    && page_type.is_none_or(|pt| l.page_type == pt)
            })
            .collect();
        let pt_str = page_type.map(LayoutPageType::as_str);
        let mut stmt = self.connection().prepare(
            "SELECT id, kit_id, name, page_type, page_rhythm, svg_content, created_at
             FROM layouts
             WHERE (?1 IS NULL OR kit_id = ?1)
               AND (?2 IS NULL OR page_type = ?2)
             ORDER BY created_at DESC, name ASC",
        )?;
        for row in stmt.query_map(params![kit_id, pt_str], map_layout)? {
            layouts.push(row?);
        }
        Ok(layouts)
    }

    pub fn get_layout(&self, id: &str) -> Result<Option<Layout>> {
        if is_builtin_id(id) {
            return Ok(builtin_layouts().into_iter().find(|l| l.id == id));
        }
        let layout = self
            .connection()
            .query_row(
                "SELECT id, kit_id, name, page_type, page_rhythm, svg_content, created_at
                 FROM layouts WHERE id = ?1",
                params![id],
                map_layout,
            )
            .optional()?;
        Ok(layout)
    }

    pub fn save_layout(&self, input: SaveLayoutInput) -> Result<Layout> {
        if input.name.trim().is_empty() {
            bail!("layout name must not be empty");
        }
        let id = match input.id {
            Some(ref existing) if is_builtin_id(existing) => {
                bail!("cannot modify built-in layout: {existing}")
            }
            Some(existing) if !existing.trim().is_empty() => existing,
            _ => new_id(),
        };
        if let Some(ref kid) = input.kit_id
            && is_builtin_id(kid)
        {
            bail!("cannot attach user layout to built-in kit: {kid}");
        }
        let now = now_iso8601();
        let rhythm_str = input.page_rhythm.map(super::models::PageRhythm::as_str);
        self.connection().execute(
            "INSERT INTO layouts (id, kit_id, name, page_type, page_rhythm, svg_content, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                kit_id = excluded.kit_id,
                name = excluded.name,
                page_type = excluded.page_type,
                page_rhythm = excluded.page_rhythm,
                svg_content = excluded.svg_content",
            params![
                id,
                input.kit_id,
                input.name,
                input.page_type.as_str(),
                rhythm_str,
                input.svg_content,
                now,
            ],
        )?;
        self.get_layout(&id)?
            .context("layout disappeared after save_layout")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::design_kits::BUILTIN_CORE_KIT_ID;
    use crate::store::models::{BrandColors, BrandSpacing, BrandTypography, PageRhythm};
    use crate::svg::validate_svg;

    #[test]
    fn builtin_design_assets_are_valid_and_have_slots() {
        let store = Store::open_in_memory().expect("open store");
        let kits = store.list_kits().expect("list kits");
        assert!(
            kits.iter()
                .any(|k| k.id == BUILTIN_CORE_KIT_ID && k.is_builtin)
        );

        let brands = store.list_brands(None).expect("list brands");
        assert_eq!(brands.len(), 3);
        assert!(brands.iter().all(|b| b.is_builtin));

        let layouts = store.list_layouts(None, None).expect("list layouts");
        assert_eq!(layouts.len(), 11);
        for layout in &layouts {
            let report = validate_svg(&layout.svg_content);
            assert!(
                report.valid,
                "builtin layout {} failed SVG validation: {:?}",
                layout.id, report.errors
            );
            assert!(
                report.warnings.is_empty(),
                "builtin layout {} triggered Anti-Slop / quality warnings: {:?}",
                layout.id,
                report.warnings
            );
            let slots = extract_layout_slots(&layout.svg_content);
            assert!(
                !slots.is_empty(),
                "builtin layout {} must declare data-pptx-bounds slots",
                layout.id
            );
        }
    }

    #[test]
    fn saves_lists_and_protects_builtin_design_assets() {
        let store = Store::open_in_memory().expect("open store");

        assert!(
            store
                .save_kit(SaveKitInput {
                    id: Some(BUILTIN_CORE_KIT_ID.to_string()),
                    name: "Hack".to_string(),
                    description: None,
                    source_kind: KitSourceKind::Manual,
                    source_ref: None,
                })
                .is_err()
        );

        let kit = store
            .save_kit(SaveKitInput {
                id: None,
                name: "IR Deck Kit".to_string(),
                description: Some("Extracted from Q3 IR".to_string()),
                source_kind: KitSourceKind::Images,
                source_ref: Some("/tmp/ir".to_string()),
            })
            .expect("save kit");
        assert!(!kit.is_builtin);

        let brand = store
            .save_brand(SaveBrandInput {
                id: None,
                kit_id: Some(kit.id.clone()),
                name: "IR Brand".to_string(),
                tokens: BrandTokens {
                    colors: BrandColors {
                        bg: "#FFFFFF".to_string(),
                        surface: "#F5F5F5".to_string(),
                        primary: "#111111".to_string(),
                        accent: "#0055FF".to_string(),
                        text: "#111111".to_string(),
                        muted: "#666666".to_string(),
                        border: "#DDDDDD".to_string(),
                        dark_bg: None,
                        dark_text: None,
                    },
                    typography: BrandTypography {
                        heading_font: "Noto Sans JP".to_string(),
                        body_font: "Noto Sans JP".to_string(),
                        mono_font: None,
                        title_size: 44,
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
                guidelines: Some("Clean editorial".to_string()),
            })
            .expect("save brand");

        let layout = store
            .save_layout(SaveLayoutInput {
                id: None,
                kit_id: Some(kit.id.clone()),
                name: "IR Cover".to_string(),
                page_type: LayoutPageType::Cover,
                page_rhythm: Some(PageRhythm::Anchor),
                svg_content: r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 720"><g data-pptx-placeholder="title" data-pptx-bounds="64 120 900 100"><text x="64" y="180" font-size="40" fill="#111111">Title</text></g></svg>"##.to_string(),
            })
            .expect("save layout");

        assert_eq!(store.list_brands(Some(&kit.id)).expect("brands").len(), 1);
        assert_eq!(
            store
                .list_layouts(Some(&kit.id), Some(LayoutPageType::Cover))
                .expect("layouts")
                .len(),
            1
        );
        assert_eq!(extract_layout_slots(&layout.svg_content).len(), 1);
        assert_eq!(
            store.get_brand(&brand.id).expect("get").unwrap().name,
            "IR Brand"
        );
    }
}
