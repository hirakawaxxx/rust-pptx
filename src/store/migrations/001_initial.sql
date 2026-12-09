CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    project_dir TEXT,
    canvas_format TEXT NOT NULL,
    design_spec TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE slides (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    page_index INTEGER NOT NULL,
    title TEXT,
    current_revision_id TEXT,
    updated_at TEXT NOT NULL,
    UNIQUE(project_id, page_index)
);

CREATE TABLE slide_revisions (
    id TEXT PRIMARY KEY,
    slide_id TEXT NOT NULL REFERENCES slides(id) ON DELETE CASCADE,
    revision_no INTEGER NOT NULL,
    svg_content TEXT NOT NULL,
    speaker_notes TEXT,
    validation_status TEXT NOT NULL,
    validation_errors_json TEXT,
    change_summary TEXT,
    created_at TEXT NOT NULL,
    UNIQUE(slide_id, revision_no)
);

CREATE TABLE exports (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    export_dir TEXT NOT NULL,
    output_path TEXT NOT NULL,
    slide_count INTEGER NOT NULL,
    revision_snapshot_json TEXT NOT NULL,
    exported_at TEXT NOT NULL
);

CREATE INDEX idx_slides_project_id ON slides(project_id);
CREATE INDEX idx_slide_revisions_slide_id ON slide_revisions(slide_id);
CREATE INDEX idx_exports_project_id ON exports(project_id);
