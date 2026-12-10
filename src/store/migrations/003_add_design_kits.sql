CREATE TABLE kits (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    source_kind TEXT NOT NULL CHECK(source_kind IN ('pptx', 'images', 'manual')),
    source_ref TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE brands (
    id TEXT PRIMARY KEY,
    kit_id TEXT REFERENCES kits(id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    tokens_json TEXT NOT NULL,
    guidelines TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE layouts (
    id TEXT PRIMARY KEY,
    kit_id TEXT REFERENCES kits(id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    page_type TEXT NOT NULL CHECK(page_type IN ('cover', 'toc', 'section', 'content', 'ending')),
    page_rhythm TEXT CHECK(page_rhythm IS NULL OR page_rhythm IN ('anchor', 'dense', 'breathing')),
    svg_content TEXT NOT NULL,
    created_at TEXT NOT NULL
);

ALTER TABLE projects ADD COLUMN brand_id TEXT;
ALTER TABLE slides ADD COLUMN layout_id TEXT;

CREATE INDEX idx_brands_kit_id ON brands(kit_id);
CREATE INDEX idx_layouts_kit_id ON layouts(kit_id);
CREATE INDEX idx_layouts_page_type ON layouts(page_type);
