use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use rusqlite::{OptionalExtension, Row, TransactionBehavior, params};
use uuid::Uuid;

use super::Store;
use super::models::{
    CreateProjectInput, ExportRecord, PageRhythm, Project, ProjectSummary, RecordExportInput,
    Slide, SlideRevision, SlideWithRevision, UpsertSlideInput, ValidationStatus,
};

pub(super) fn now_iso8601() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = dur.as_secs();
    let micros = dur.subsec_micros();
    let days = (total_secs / 86_400) as i64;
    let sod = total_secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{micros:06}Z",
        sod / 3_600,
        (sod % 3_600) / 60,
        sod % 60
    )
}

/// Howard Hinnant's civil-from-days algorithm (UTC calendar date from days since 1970-01-01).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

pub(super) fn new_id() -> String {
    Uuid::new_v4().to_string()
}

fn map_project(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        project_dir: row.get(2)?,
        canvas_format: row.get(3)?,
        design_spec: row.get(4)?,
        brand_id: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

fn map_slide_revision(row: &Row<'_>, offset: usize) -> rusqlite::Result<SlideRevision> {
    let status_str: String = row.get(offset + 5)?;
    let validation_status = ValidationStatus::from_str(&status_str).map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(
            offset + 5,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                err.to_string(),
            )),
        )
    })?;

    Ok(SlideRevision {
        id: row.get(offset)?,
        slide_id: row.get(offset + 1)?,
        revision_no: row.get(offset + 2)?,
        svg_content: row.get(offset + 3)?,
        speaker_notes: row.get(offset + 4)?,
        validation_status,
        validation_errors_json: row.get(offset + 6)?,
        change_summary: row.get(offset + 7)?,
        created_at: row.get(offset + 8)?,
    })
}

pub(super) fn parse_opt_page_rhythm(
    col: usize,
    raw: Option<String>,
) -> rusqlite::Result<Option<PageRhythm>> {
    raw.map(|s| {
        PageRhythm::from_str(&s).map_err(|err| {
            rusqlite::Error::FromSqlConversionFailure(
                col,
                rusqlite::types::Type::Text,
                Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    err.to_string(),
                )),
            )
        })
    })
    .transpose()
}

fn map_slide_with_revision(row: &Row<'_>) -> rusqlite::Result<SlideWithRevision> {
    let page_rhythm = parse_opt_page_rhythm(4, row.get(4)?)?;
    let slide = Slide {
        id: row.get(0)?,
        project_id: row.get(1)?,
        page_index: row.get(2)?,
        title: row.get(3)?,
        page_rhythm,
        layout_id: row.get(5)?,
        current_revision_id: row.get(6)?,
        updated_at: row.get(7)?,
    };
    let revision = map_slide_revision(row, 8)?;
    Ok(SlideWithRevision { slide, revision })
}

fn map_export_record(row: &Row<'_>) -> rusqlite::Result<ExportRecord> {
    Ok(ExportRecord {
        id: row.get(0)?,
        project_id: row.get(1)?,
        export_dir: row.get(2)?,
        output_path: row.get(3)?,
        slide_count: row.get(4)?,
        revision_snapshot_json: row.get(5)?,
        exported_at: row.get(6)?,
    })
}

impl Store {
    /// Creates a new presentation project.
    pub fn create_project(&self, input: CreateProjectInput) -> Result<Project> {
        if input.name.trim().is_empty() {
            bail!("project name must not be empty");
        }
        if input.canvas_format.trim().is_empty() {
            bail!("canvas_format must not be empty");
        }

        let now = now_iso8601();
        let project = Project {
            id: new_id(),
            name: input.name,
            project_dir: input.project_dir,
            canvas_format: input.canvas_format,
            design_spec: input.design_spec,
            brand_id: input.brand_id,
            created_at: now.clone(),
            updated_at: now,
        };

        self.connection().execute(
            "INSERT INTO projects (id, name, project_dir, canvas_format, design_spec, brand_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                project.id,
                project.name,
                project.project_dir,
                project.canvas_format,
                project.design_spec,
                project.brand_id,
                project.created_at,
                project.updated_at,
            ],
        )?;

        Ok(project)
    }

    /// Fetches a project by ID.
    pub fn get_project(&self, project_id: &str) -> Result<Option<Project>> {
        let project = self
            .connection()
            .query_row(
                "SELECT id, name, project_dir, canvas_format, design_spec, brand_id, created_at, updated_at
                 FROM projects
                 WHERE id = ?1",
                params![project_id],
                map_project,
            )
            .optional()?;
        Ok(project)
    }

    /// Lists all projects ordered by most recently updated first.
    pub fn list_projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self.connection().prepare(
            "SELECT id, name, project_dir, canvas_format, design_spec, brand_id, created_at, updated_at
             FROM projects
             ORDER BY updated_at DESC, created_at DESC",
        )?;
        let rows = stmt.query_map([], map_project)?;
        let mut projects = Vec::new();
        for row in rows {
            projects.push(row?);
        }
        Ok(projects)
    }

    /// Lists all projects with slide/invalid/export counts and cover SVG in a single SQL query.
    pub fn list_project_summaries(&self) -> Result<Vec<ProjectSummary>> {
        let mut stmt = self.connection().prepare(
            "SELECT
                p.id,
                p.name,
                p.canvas_format,
                p.project_dir,
                p.brand_id,
                p.updated_at,
                (SELECT COUNT(*) FROM slides s WHERE s.project_id = p.id) AS slide_count,
                (SELECT COUNT(*)
                 FROM slides s
                 INNER JOIN slide_revisions r ON r.id = s.current_revision_id
                 WHERE s.project_id = p.id AND r.validation_status = 'invalid') AS invalid_count,
                (SELECT COUNT(*) FROM exports e WHERE e.project_id = p.id) AS export_count,
                (SELECT r.svg_content
                 FROM slides s
                 INNER JOIN slide_revisions r ON r.id = s.current_revision_id
                 WHERE s.project_id = p.id AND r.validation_status != 'invalid'
                 ORDER BY s.page_index ASC
                 LIMIT 1) AS cover_svg
             FROM projects p
             ORDER BY p.updated_at DESC, p.created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let slide_count: i64 = row.get(6)?;
            let invalid_count: i64 = row.get(7)?;
            let export_count: i64 = row.get(8)?;
            Ok(ProjectSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                canvas_format: row.get(2)?,
                project_dir: row.get(3)?,
                brand_id: row.get(4)?,
                updated_at: row.get(5)?,
                slide_count: slide_count.max(0) as usize,
                invalid_count: invalid_count.max(0) as usize,
                export_count: export_count.max(0) as usize,
                cover_svg: row.get(9)?,
            })
        })?;
        let mut summaries = Vec::new();
        for row in rows {
            summaries.push(row?);
        }
        Ok(summaries)
    }

    /// Updates a project's `design_spec` and `updated_at`.
    pub fn update_project_design_spec(
        &self,
        project_id: &str,
        design_spec: Option<&str>,
    ) -> Result<Project> {
        let now = now_iso8601();
        let affected = self.connection().execute(
            "UPDATE projects SET design_spec = ?1, updated_at = ?2 WHERE id = ?3",
            params![design_spec, now, project_id],
        )?;
        if affected == 0 {
            bail!("project not found: {project_id}");
        }
        self.get_project(project_id)?
            .ok_or_else(|| anyhow!("project disappeared after update: {project_id}"))
    }

    /// Inserts or updates a slide at `(project_id, page_index)`, appending a new revision.
    pub fn upsert_slide(&mut self, input: UpsertSlideInput) -> Result<SlideWithRevision> {
        if input.page_index < 1 {
            bail!("page_index must be >= 1");
        }

        let now = now_iso8601();
        let tx = self
            .connection_mut()
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .context("failed to start upsert_slide transaction")?;

        let candidate_slide_id = new_id();
        let rhythm_str = input.page_rhythm.map(PageRhythm::as_str);
        let (slide_id, effective_title, effective_rhythm_raw, effective_layout_id): (
            String,
            Option<String>,
            Option<String>,
            Option<String>,
        ) = tx.query_row(
            "INSERT INTO slides (id, project_id, page_index, title, page_rhythm, layout_id, current_revision_id, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7)
             ON CONFLICT(project_id, page_index) DO UPDATE SET
                title = COALESCE(excluded.title, slides.title),
                page_rhythm = COALESCE(excluded.page_rhythm, slides.page_rhythm),
                layout_id = COALESCE(excluded.layout_id, slides.layout_id),
                updated_at = excluded.updated_at
             RETURNING id, title, page_rhythm, layout_id",
            params![
                candidate_slide_id,
                input.project_id,
                input.page_index,
                input.title,
                rhythm_str,
                input.layout_id,
                now,
            ],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        let effective_rhythm = effective_rhythm_raw
            .as_deref()
            .map(PageRhythm::from_str)
            .transpose()?;

        let max_rev: i64 = tx.query_row(
            "SELECT COALESCE(MAX(revision_no), 0) FROM slide_revisions WHERE slide_id = ?1",
            params![slide_id],
            |row| row.get(0),
        )?;
        let next_revision_no = max_rev + 1;

        let revision_id = new_id();
        tx.execute(
            "INSERT INTO slide_revisions (
                id, slide_id, revision_no, svg_content, speaker_notes,
                validation_status, validation_errors_json, change_summary, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                revision_id,
                slide_id,
                next_revision_no,
                input.svg_content,
                input.speaker_notes,
                input.validation_status.as_str(),
                input.validation_errors_json,
                input.change_summary,
                now,
            ],
        )?;

        tx.execute(
            "UPDATE slides
             SET title = ?1, current_revision_id = ?2, updated_at = ?3
             WHERE id = ?4",
            params![effective_title, revision_id, now, slide_id],
        )?;

        tx.execute(
            "UPDATE projects SET updated_at = ?1 WHERE id = ?2",
            params![now, input.project_id],
        )?;

        tx.commit().context("failed to commit upsert_slide")?;

        let slide = Slide {
            id: slide_id.clone(),
            project_id: input.project_id,
            page_index: input.page_index,
            title: effective_title,
            page_rhythm: effective_rhythm,
            layout_id: effective_layout_id,
            current_revision_id: Some(revision_id.clone()),
            updated_at: now.clone(),
        };
        let revision = SlideRevision {
            id: revision_id,
            slide_id,
            revision_no: next_revision_no,
            svg_content: input.svg_content,
            speaker_notes: input.speaker_notes,
            validation_status: input.validation_status,
            validation_errors_json: input.validation_errors_json,
            change_summary: input.change_summary,
            created_at: now,
        };

        Ok(SlideWithRevision { slide, revision })
    }

    /// The active SVG of a slide plus its project's `project_dir` (base for relative image hrefs).
    pub fn slide_svg_and_project_dir(
        &self,
        project_id: &str,
        page_index: i64,
    ) -> Result<Option<(String, Option<String>)>> {
        let Some(item) = self.get_slide(project_id, page_index)? else {
            return Ok(None);
        };
        let project_dir = self
            .get_project(project_id)
            .ok()
            .flatten()
            .and_then(|p| p.project_dir);
        Ok(Some((item.revision.svg_content, project_dir)))
    }

    /// Fetches a slide and its currently active revision by `(project_id, page_index)`.
    pub fn get_slide(
        &self,
        project_id: &str,
        page_index: i64,
    ) -> Result<Option<SlideWithRevision>> {
        let item = self
            .connection()
            .query_row(
                "SELECT
                    s.id, s.project_id, s.page_index, s.title, s.page_rhythm, s.layout_id, s.current_revision_id, s.updated_at,
                    r.id, r.slide_id, r.revision_no, r.svg_content, r.speaker_notes,
                    r.validation_status, r.validation_errors_json, r.change_summary, r.created_at
                 FROM slides s
                 INNER JOIN slide_revisions r ON r.id = s.current_revision_id
                 WHERE s.project_id = ?1 AND s.page_index = ?2",
                params![project_id, page_index],
                map_slide_with_revision,
            )
            .optional()?;
        Ok(item)
    }

    /// Lists all slides and their active revisions for a project, ordered by `page_index ASC`.
    pub fn list_slides(&self, project_id: &str) -> Result<Vec<SlideWithRevision>> {
        let mut stmt = self.connection().prepare(
            "SELECT
                s.id, s.project_id, s.page_index, s.title, s.page_rhythm, s.layout_id, s.current_revision_id, s.updated_at,
                r.id, r.slide_id, r.revision_no, r.svg_content, r.speaker_notes,
                r.validation_status, r.validation_errors_json, r.change_summary, r.created_at
             FROM slides s
             INNER JOIN slide_revisions r ON r.id = s.current_revision_id
             WHERE s.project_id = ?1
             ORDER BY s.page_index ASC",
        )?;
        let rows = stmt.query_map(params![project_id], map_slide_with_revision)?;
        let mut slides = Vec::new();
        for row in rows {
            slides.push(row?);
        }
        Ok(slides)
    }

    /// Lists all revisions for a given slide ordered by `revision_no ASC`.
    pub fn list_slide_revisions(&self, slide_id: &str) -> Result<Vec<SlideRevision>> {
        let mut stmt = self.connection().prepare(
            "SELECT
                id, slide_id, revision_no, svg_content, speaker_notes,
                validation_status, validation_errors_json, change_summary, created_at
             FROM slide_revisions
             WHERE slide_id = ?1
             ORDER BY revision_no ASC",
        )?;
        let rows = stmt.query_map(params![slide_id], |row| map_slide_revision(row, 0))?;
        let mut revisions = Vec::new();
        for row in rows {
            revisions.push(row?);
        }
        Ok(revisions)
    }

    /// Switches a slide's active revision to an earlier `revision_no` without deleting history.
    pub fn rollback_slide_revision(
        &mut self,
        project_id: &str,
        page_index: i64,
        revision_no: i64,
    ) -> Result<SlideWithRevision> {
        if page_index < 1 || revision_no < 1 {
            bail!("page_index and revision_no must be >= 1");
        }

        let now = now_iso8601();
        let tx = self
            .connection_mut()
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .context("failed to start rollback transaction")?;

        let slide_id: String = tx
            .query_row(
                "SELECT id FROM slides WHERE project_id = ?1 AND page_index = ?2",
                params![project_id, page_index],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| anyhow!("slide not found: project={project_id}, page={page_index}"))?;

        let target_revision_id: String = tx
            .query_row(
                "SELECT id FROM slide_revisions WHERE slide_id = ?1 AND revision_no = ?2",
                params![slide_id, revision_no],
                |row| row.get(0),
            )
            .optional()?
            .ok_or_else(|| {
                anyhow!("revision not found: slide={slide_id}, revision_no={revision_no}")
            })?;

        tx.execute(
            "UPDATE slides SET current_revision_id = ?1, updated_at = ?2 WHERE id = ?3",
            params![target_revision_id, now, slide_id],
        )?;
        tx.execute(
            "UPDATE projects SET updated_at = ?1 WHERE id = ?2",
            params![now, project_id],
        )?;

        tx.commit().context("failed to commit rollback")?;

        self.get_slide(project_id, page_index)?.ok_or_else(|| {
            anyhow!("slide disappeared after rollback: project={project_id}, page={page_index}")
        })
    }

    /// Records an export event with the snapshot of exported slide revisions.
    pub fn record_export(&self, input: RecordExportInput) -> Result<ExportRecord> {
        let record = ExportRecord {
            id: new_id(),
            project_id: input.project_id,
            export_dir: input.export_dir,
            output_path: input.output_path,
            slide_count: input.slide_count,
            revision_snapshot_json: input.revision_snapshot_json,
            exported_at: now_iso8601(),
        };

        self.connection().execute(
            "INSERT INTO exports (
                id, project_id, export_dir, output_path, slide_count,
                revision_snapshot_json, exported_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                record.id,
                record.project_id,
                record.export_dir,
                record.output_path,
                record.slide_count,
                record.revision_snapshot_json,
                record.exported_at,
            ],
        )?;

        Ok(record)
    }

    /// Lists export history for a project ordered by most recent first.
    pub fn list_exports(&self, project_id: &str) -> Result<Vec<ExportRecord>> {
        let mut stmt = self.connection().prepare(
            "SELECT
                id, project_id, export_dir, output_path, slide_count,
                revision_snapshot_json, exported_at
             FROM exports
             WHERE project_id = ?1
             ORDER BY exported_at DESC",
        )?;
        let rows = stmt.query_map(params![project_id], map_export_record)?;
        let mut records = Vec::new();
        for row in rows {
            records.push(row?);
        }
        Ok(records)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_project_input(name: &str) -> CreateProjectInput {
        CreateProjectInput {
            name: name.to_string(),
            project_dir: Some("/tmp/demo-deck".to_string()),
            canvas_format: "16:9".to_string(),
            design_spec: None,
            brand_id: None,
        }
    }

    #[test]
    fn creates_lists_and_updates_projects() {
        let store = Store::open_in_memory().expect("open store");

        let p1 = store
            .create_project(sample_project_input("Deck A"))
            .expect("create p1");
        let p2 = store
            .create_project(sample_project_input("Deck B"))
            .expect("create p2");

        let fetched = store
            .get_project(&p1.id)
            .expect("get p1")
            .expect("p1 exists");
        assert_eq!(fetched.name, "Deck A");
        assert_eq!(fetched.canvas_format, "16:9");

        let updated = store
            .update_project_design_spec(&p1.id, Some("# Design Spec"))
            .expect("update spec");
        assert_eq!(updated.design_spec.as_deref(), Some("# Design Spec"));

        let listed = store.list_projects().expect("list projects");
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().any(|p| p.id == p1.id));
        assert!(listed.iter().any(|p| p.id == p2.id));
    }

    #[test]
    fn upserts_slides_preserves_revision_history_and_supports_rollback() {
        let mut store = Store::open_in_memory().expect("open store");
        let project = store
            .create_project(sample_project_input("Deck"))
            .expect("create project");

        // Revision 1
        let rev1 = store
            .upsert_slide(UpsertSlideInput {
                project_id: project.id.clone(),
                page_index: 1,
                title: Some("Cover".to_string()),
                page_rhythm: Some(PageRhythm::Anchor),
                layout_id: None,
                svg_content: "<svg><rect id=\"v1\"/></svg>".to_string(),
                speaker_notes: Some("Intro notes".to_string()),
                validation_status: ValidationStatus::Valid,
                validation_errors_json: None,
                change_summary: Some("Initial draft".to_string()),
            })
            .expect("upsert rev 1");
        assert_eq!(rev1.revision.revision_no, 1);
        assert_eq!(rev1.slide.title.as_deref(), Some("Cover"));
        assert_eq!(rev1.slide.page_rhythm, Some(PageRhythm::Anchor));
        assert_eq!(
            rev1.slide.current_revision_id.as_deref(),
            Some(rev1.revision.id.as_str())
        );

        // Revision 2 on the same page (title & rhythm omitted -> keeps existing)
        let rev2 = store
            .upsert_slide(UpsertSlideInput {
                project_id: project.id.clone(),
                page_index: 1,
                title: None,
                page_rhythm: None,
                layout_id: None,
                svg_content: "<svg><rect id=\"v2\"/></svg>".to_string(),
                speaker_notes: Some("Revised notes".to_string()),
                validation_status: ValidationStatus::Invalid,
                validation_errors_json: Some(r#"["disallowed element"]"#.to_string()),
                change_summary: Some("Updated layout".to_string()),
            })
            .expect("upsert rev 2");
        assert_eq!(rev2.slide.id, rev1.slide.id);
        assert_eq!(rev2.slide.title.as_deref(), Some("Cover"));
        assert_eq!(rev2.slide.page_rhythm, Some(PageRhythm::Anchor));
        assert_eq!(rev2.revision.revision_no, 2);
        assert_eq!(rev2.revision.validation_status, ValidationStatus::Invalid);

        // Page 2
        let page2 = store
            .upsert_slide(UpsertSlideInput {
                project_id: project.id.clone(),
                page_index: 2,
                title: Some("Agenda".to_string()),
                page_rhythm: Some(PageRhythm::Breathing),
                layout_id: None,
                svg_content: "<svg><text>Agenda</text></svg>".to_string(),
                speaker_notes: None,
                validation_status: ValidationStatus::Unchecked,
                validation_errors_json: None,
                change_summary: None,
            })
            .expect("upsert page 2");
        assert_eq!(page2.slide.page_index, 2);
        assert_eq!(page2.slide.page_rhythm, Some(PageRhythm::Breathing));

        // Verify list_slides ordering and active revisions
        let slides = store.list_slides(&project.id).expect("list slides");
        assert_eq!(slides.len(), 2);
        assert_eq!(slides[0].slide.page_index, 1);
        assert_eq!(slides[0].revision.revision_no, 2);
        assert_eq!(slides[1].slide.page_index, 2);
        assert_eq!(slides[1].revision.revision_no, 1);

        // Verify revision history for page 1
        let history = store
            .list_slide_revisions(&rev1.slide.id)
            .expect("list revisions");
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].revision_no, 1);
        assert_eq!(history[1].revision_no, 2);

        // Rollback page 1 to revision 1
        let rolled_back = store
            .rollback_slide_revision(&project.id, 1, 1)
            .expect("rollback to rev 1");
        assert_eq!(rolled_back.revision.revision_no, 1);
        assert_eq!(
            rolled_back.revision.svg_content,
            "<svg><rect id=\"v1\"/></svg>"
        );

        let active = store
            .get_slide(&project.id, 1)
            .expect("get slide")
            .expect("slide exists");
        assert_eq!(active.revision.id, rev1.revision.id);

        // Subsequent upsert after rollback appends revision 3 (history preserved)
        let rev3 = store
            .upsert_slide(UpsertSlideInput {
                project_id: project.id.clone(),
                page_index: 1,
                title: Some("Cover Final".to_string()),
                page_rhythm: Some(PageRhythm::Dense),
                layout_id: None,
                svg_content: "<svg><rect id=\"v3\"/></svg>".to_string(),
                speaker_notes: None,
                validation_status: ValidationStatus::Valid,
                validation_errors_json: None,
                change_summary: Some("Final polish".to_string()),
            })
            .expect("upsert rev 3");
        assert_eq!(rev3.revision.revision_no, 3);
        assert_eq!(
            store
                .list_slide_revisions(&rev1.slide.id)
                .expect("revisions")
                .len(),
            3
        );
    }

    #[test]
    fn records_and_lists_exports() {
        let store = Store::open_in_memory().expect("open store");
        let project = store
            .create_project(sample_project_input("Deck"))
            .expect("create project");

        let rec = store
            .record_export(RecordExportInput {
                project_id: project.id.clone(),
                export_dir: "/tmp/out".to_string(),
                output_path: "/tmp/out/deck.pptx".to_string(),
                slide_count: 3,
                revision_snapshot_json: r#"[{"page_index":1,"revision_id":"r1"}]"#.to_string(),
            })
            .expect("record export");
        assert_eq!(rec.slide_count, 3);

        let exports = store.list_exports(&project.id).expect("list exports");
        assert_eq!(exports.len(), 1);
        assert_eq!(exports[0].output_path, "/tmp/out/deck.pptx");
    }
}
