//! Consistency checks for the skill folder, run by `cargo test` in CI.
//!
//! - Every file is reachable from `SKILL.md` through links (relative markdown links or
//!   backticked relative paths; a directory link covers every file under it).
//! - Every relative markdown link, and every backticked path into `references/`,
//!   `templates/` or `workflows/`, resolves to a bundled file or folder.
//! - No ppt-master script names (`*.py`, Python invocations) are left in the skill.
//! - `assets/skills/UPSTREAM.md` matches the `<!-- upstream: ... -->` headers of ported files.

use std::collections::{BTreeSet, VecDeque};

use super::{DECK_SKILL_FILES, DECK_SKILL_URI_PREFIX, SkillFileAsset, get_skill_file_by_path};

const UPSTREAM_MD: &str = include_str!("../../assets/skills/UPSTREAM.md");
const UPSTREAM_PREFIX: &str = "skills/ppt-master/";
/// Backticked paths starting with these must resolve; other backticked text may be code.
const STRICT_PATH_PREFIXES: [&str; 4] = ["references/", "templates/", "workflows/", "skill://"];

/// Normalizes `a/./b/../c` to `a/c`. Returns `None` when the path escapes the skill folder.
fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

fn files_under(dir: &str) -> Vec<&'static str> {
    let prefix = format!("{}/", dir.trim_end_matches('/'));
    DECK_SKILL_FILES
        .iter()
        .filter(|f| dir.is_empty() || f.path.starts_with(&prefix))
        .map(|f| f.path)
        .collect()
}

/// Resolves a reference written in `from` to the skill files it covers. Tries the path
/// relative to `from`'s folder, then relative to the skill root (ppt-master style).
fn resolve(from: &str, target: &str) -> Option<Vec<&'static str>> {
    let target = target.split('#').next().unwrap_or("").trim();
    if target.is_empty() {
        return None;
    }
    let candidates: Vec<String> = if let Some(abs) = target.strip_prefix(DECK_SKILL_URI_PREFIX) {
        vec![abs.to_string()]
    } else {
        let dir = from.rsplit_once('/').map_or("", |(d, _)| d);
        vec![format!("{dir}/{target}"), target.to_string()]
    };
    candidates
        .iter()
        .filter_map(|c| normalize(c))
        .find_map(|norm| {
            if let Some(f) = get_skill_file_by_path(&norm) {
                return Some(vec![f.path]);
            }
            if norm.is_empty() {
                // The skill root itself (`skill://rust-pptx-deck/`): valid, links no file.
                return Some(Vec::new());
            }
            let under = files_under(&norm);
            (!under.is_empty()).then_some(under)
        })
}

/// `(target, strict)` pairs for every reference in a markdown file.
fn references(content: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    // Markdown links: [text](target "title")
    let mut rest = content;
    while let Some(i) = rest.find("](") {
        rest = &rest[i + 2..];
        let Some(end) = rest.find(')') else { break };
        let raw = rest[..end].trim();
        let target = raw
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches(|c| c == '<' || c == '>');
        let external = target.is_empty()
            || target.starts_with('#')
            || target.contains("://") && !target.starts_with(DECK_SKILL_URI_PREFIX)
            || target.starts_with("mailto:");
        if !external {
            out.push((target.to_string(), true));
        }
    }
    // Backticked paths: `references/anti-slop.md`
    for (i, span) in content.split('`').enumerate() {
        if i % 2 == 0 || span.is_empty() || span.contains(char::is_whitespace) {
            continue;
        }
        let looks_like_path = span.contains('/')
            || [".md", ".svg", ".json"]
                .iter()
                .any(|ext| span.ends_with(ext));
        if looks_like_path {
            let strict = STRICT_PATH_PREFIXES.iter().any(|p| span.starts_with(p));
            out.push((span.to_string(), strict));
        }
    }
    out
}

#[test]
fn every_link_resolves_and_every_file_is_reachable_from_skill_md() {
    let mut broken = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::from(["SKILL.md"]);
    let mut queue = VecDeque::from(["SKILL.md"]);
    let mut checked: BTreeSet<&str> = BTreeSet::new();

    // Check links in every markdown file, reachable or not.
    for file in DECK_SKILL_FILES.iter().filter(|f| f.path.ends_with(".md")) {
        for (target, strict) in references(file.content) {
            if strict && resolve(file.path, &target).is_none() {
                broken.push(format!("{} -> {target}", file.path));
            }
        }
    }

    while let Some(path) = queue.pop_front() {
        if !checked.insert(path) || !path.ends_with(".md") {
            continue;
        }
        let file = get_skill_file_by_path(path).expect("queued path exists");
        for (target, _) in references(file.content) {
            for hit in resolve(path, &target).unwrap_or_default() {
                if seen.insert(hit) {
                    queue.push_back(hit);
                }
            }
        }
    }

    let unreachable: Vec<&str> = DECK_SKILL_FILES
        .iter()
        .map(|f| f.path)
        .filter(|p| !seen.contains(p))
        .collect();
    assert!(
        broken.is_empty(),
        "broken links in the skill folder:\n{}",
        broken.join("\n")
    );
    assert!(
        unreachable.is_empty(),
        "not reachable from SKILL.md (link them from SKILL.md or from a file it links):\n{}",
        unreachable.join("\n")
    );
}

/// Positions of `name.py` tokens and Python invocations in `text`.
fn script_mentions(text: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        let lower = line.to_ascii_lowercase();
        let py_file = lower.match_indices(".py").any(|(i, _)| {
            let before = lower[..i].chars().next_back();
            let after = lower[i + 3..].chars().next();
            before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                && !after.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        if py_file || lower.contains("python") {
            hits.push(format!("{}: {}", line_no + 1, line.trim()));
        }
    }
    hits
}

#[test]
fn no_ppt_master_script_names_in_skill() {
    let offenders: Vec<String> = DECK_SKILL_FILES
        .iter()
        .flat_map(|f| {
            script_mentions(f.content)
                .into_iter()
                .map(move |hit| format!("{}:{hit}", f.path))
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "ppt-master script references must be rewritten for rust-pptx MCP tools:\n{}",
        offenders.join("\n")
    );
}

#[derive(Debug)]
struct LedgerRow {
    upstream: String,
    status: String,
    local: String,
    note: String,
}

fn ledger_rows() -> Vec<LedgerRow> {
    let mut rows = Vec::new();
    let mut in_table = false;
    for line in UPSTREAM_MD.lines() {
        let line = line.trim();
        if !line.starts_with('|') {
            in_table = false;
            continue;
        }
        let cells: Vec<String> = line
            .trim_matches('|')
            .split('|')
            .map(|c| c.trim().trim_matches('`').to_string())
            .collect();
        if cells
            .first()
            .is_some_and(|c| c.eq_ignore_ascii_case("upstream path"))
        {
            in_table = true;
            continue;
        }
        if !in_table
            || cells
                .iter()
                .all(|c| c.chars().all(|ch| matches!(ch, '-' | ':')))
        {
            continue;
        }
        assert_eq!(cells.len(), 4, "UPSTREAM.md row needs 4 cells: {line}");
        rows.push(LedgerRow {
            upstream: cells[0].clone(),
            status: cells[1].clone(),
            local: cells[2].clone(),
            note: cells[3].clone(),
        });
    }
    rows
}

/// `(upstream path, status)` from a `<!-- upstream: skills/ppt-master/<path> @ <sha>; status: <s> -->` header.
fn upstream_header(file: &SkillFileAsset) -> Option<(String, String)> {
    let line = file
        .content
        .lines()
        .find(|l| l.trim_start().starts_with("<!-- upstream:"))?;
    let inner = line
        .trim()
        .strip_prefix("<!-- upstream:")?
        .strip_suffix("-->")?;
    let (source, status) = inner.split_once(';')?;
    let path = source.split('@').next()?.trim();
    let path = path.strip_prefix(UPSTREAM_PREFIX).unwrap_or(path);
    let status = status.trim().strip_prefix("status:")?.trim();
    Some((path.to_string(), status.to_string()))
}

#[test]
fn upstream_ledger_matches_ported_files() {
    let rows = ledger_rows();
    let mut errors = Vec::new();
    let mut upstreams = BTreeSet::new();
    for row in &rows {
        if !upstreams.insert(row.upstream.as_str()) {
            errors.push(format!("duplicate row for {}", row.upstream));
        }
        match row.status.as_str() {
            "ported" | "adapted" => match get_skill_file_by_path(&row.local) {
                None => errors.push(format!(
                    "{}: local file `{}` missing",
                    row.upstream, row.local
                )),
                Some(file) => match upstream_header(file) {
                    Some((up, status)) if up == row.upstream && status == row.status => {}
                    other => errors.push(format!(
                        "{}: header in {} is {other:?}, expected ({}, {})",
                        row.upstream, row.local, row.upstream, row.status
                    )),
                },
            },
            "excluded" => {
                if row.note.is_empty() {
                    errors.push(format!("{}: excluded without a reason", row.upstream));
                }
            }
            other => errors.push(format!("{}: unknown status `{other}`", row.upstream)),
        }
    }
    for file in DECK_SKILL_FILES {
        if let Some((up, _)) = upstream_header(file)
            && !rows
                .iter()
                .any(|r| r.upstream == up && r.local == file.path)
        {
            errors.push(format!(
                "{} has an upstream header but no UPSTREAM.md row",
                file.path
            ));
        }
    }
    assert!(
        errors.is_empty(),
        "UPSTREAM.md out of sync:\n{}",
        errors.join("\n")
    );
}

#[test]
fn checker_helpers_behave() {
    assert_eq!(
        normalize("references/../templates/./a.svg").as_deref(),
        Some("templates/a.svg")
    );
    assert_eq!(normalize("../x"), None);
    assert_eq!(script_mentions("run `svg_to_pptx.py` now").len(), 1);
    assert!(script_mentions("see notes.pyramid and page.py_x").is_empty());
    let refs = references("[a](references/x.md#h) `templates/` [b](https://e.com) `font-size`");
    assert_eq!(
        refs,
        vec![
            ("references/x.md#h".to_string(), true),
            ("templates/".to_string(), true)
        ]
    );
}
