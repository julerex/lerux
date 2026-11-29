#![cfg(test)]

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{bail, Context, Result};

use crate::board::load_boards;

const OUTSIDE_WORKFLOW: &str = "In test-all, outside the workflow";
const WAITING_ON_SMOKE: &str = "Waiting on a smoke";

struct SmokeCensus {
    include: Vec<String>,
    ci_doc_counts: Vec<usize>,
    ci_doc: String,
    ci_true: BTreeSet<String>,
    ci_false: BTreeSet<String>,
}

fn load_census(root: &Path) -> Result<SmokeCensus> {
    let workflow = fs::read_to_string(root.join(".github/workflows/rust.yml"))
        .context("read .github/workflows/rust.yml")?;
    let ci_doc = fs::read_to_string(root.join("docs/guide/ops/ci.md"))
        .context("read docs/guide/ops/ci.md")?;
    let boards = load_boards(root)?;
    Ok(SmokeCensus {
        include: smoke_include_boards(&workflow)?,
        ci_doc_counts: ci_doc_smoke_counts(&ci_doc)?,
        ci_doc,
        ci_true: boards
            .iter()
            .filter(|(_, board)| board.ci)
            .map(|(name, _)| name.clone())
            .collect(),
        ci_false: boards
            .into_iter()
            .filter(|(_, board)| !board.ci)
            .map(|(name, _)| name)
            .collect(),
    })
}

fn check_census(census: &SmokeCensus) -> Result<()> {
    if census.include.is_empty() {
        bail!("workflow smoke include list is empty");
    }
    let mut errors = Vec::new();
    push_census_counts(&mut errors, census);
    push_census_membership(&mut errors, census);
    if errors.is_empty() {
        Ok(())
    } else {
        bail!("{}", errors.join("\n"))
    }
}

fn push_census_counts(errors: &mut Vec<String>, census: &SmokeCensus) {
    push_count_errors(
        errors,
        "docs/guide/ops/ci.md",
        &census.ci_doc_counts,
        census.include.len(),
    );
}

fn push_census_membership(errors: &mut Vec<String>, census: &SmokeCensus) {
    for board in &census.include {
        if !census.ci_true.contains(board) {
            errors.push(format!(
                "{board} is in the workflow include list but ci is not true"
            ));
        }
    }
    let include_set: BTreeSet<&str> = census.include.iter().map(String::as_str).collect();
    let outside: BTreeSet<String> = census
        .ci_true
        .iter()
        .filter(|board| !include_set.contains(board.as_str()))
        .cloned()
        .collect();
    push_section_errors(
        errors,
        &census.ci_doc,
        OUTSIDE_WORKFLOW,
        &outside,
        "ci = true and outside the workflow",
    );
    push_section_errors(
        errors,
        &census.ci_doc,
        WAITING_ON_SMOKE,
        &census.ci_false,
        "ci = false",
    );
}

fn push_section_errors(
    errors: &mut Vec<String>,
    doc: &str,
    heading: &str,
    expected: &BTreeSet<String>,
    why: &str,
) {
    let listed = match section_boards(doc, heading) {
        Ok(listed) => listed,
        Err(err) => {
            errors.push(err.to_string());
            return;
        }
    };
    for board in expected.difference(&listed) {
        errors.push(format!(
            "docs/guide/ops/ci.md \"{heading}\" is missing {board} ({why})"
        ));
    }
    for board in listed.difference(expected) {
        errors.push(format!(
            "docs/guide/ops/ci.md \"{heading}\" lists {board}, which is not {why}"
        ));
    }
}

fn section_boards(doc: &str, heading: &str) -> Result<BTreeSet<String>> {
    let marker = format!("## {heading}");
    let Some(start) = doc.find(&marker) else {
        bail!("docs/guide/ops/ci.md is missing heading {marker}");
    };
    let rest = &doc[start + marker.len()..];
    let body = rest.split("\n## ").next().unwrap_or(rest);
    let mut names = BTreeSet::new();
    for (index, part) in body.split('`').enumerate() {
        if index % 2 == 1 && is_board_name(part) {
            names.insert(part.to_string());
        }
    }
    Ok(names)
}

fn is_board_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn push_count_errors(errors: &mut Vec<String>, path: &str, counts: &[usize], include_len: usize) {
    if counts.is_empty() {
        errors.push(format!("{path} has no smoke count"));
        return;
    }
    for count in counts {
        if *count != include_len {
            errors.push(format!(
                "{path} count {count} does not match workflow include length {include_len}"
            ));
        }
    }
}

fn smoke_include_boards(workflow: &str) -> Result<Vec<String>> {
    let mut in_smoke = false;
    let mut in_include = false;
    let mut boards = Vec::new();
    for line in workflow.lines() {
        if !in_smoke {
            if line == "  smoke:" {
                in_smoke = true;
            }
            continue;
        }
        if is_job_header(line) {
            break;
        }
        if !in_include {
            if line.trim() == "include:" {
                in_include = true;
            }
            continue;
        }
        if line.trim() == "steps:" {
            break;
        }
        let Some(rest) = line.trim().strip_prefix("board:") else {
            continue;
        };
        let name = rest.trim();
        if name.is_empty() || name.contains([' ', '"', '\'']) {
            bail!("smoke include has an unreadable board line: {line}");
        }
        boards.push(name.to_string());
    }
    if !in_smoke {
        bail!("workflow has no smoke job");
    }
    if boards.is_empty() {
        bail!("smoke job include list is empty");
    }
    Ok(boards)
}

fn is_job_header(line: &str) -> bool {
    let Some(name) = line.strip_prefix("  ") else {
        return false;
    };
    if name.starts_with(' ') {
        return false;
    }
    let Some(name) = name.strip_suffix(':') else {
        return false;
    };
    !name.is_empty() && !name.contains([' ', ':'])
}

fn ci_doc_smoke_counts(text: &str) -> Result<Vec<usize>> {
    let mut counts = counts_before(text, " parallel matrix jobs", "docs/guide/ops/ci.md")?;
    counts.extend(counts_after(
        text,
        "smoke matrix x",
        "docs/guide/ops/ci.md",
    )?);
    Ok(counts)
}

fn counts_before(text: &str, suffix: &str, path: &str) -> Result<Vec<usize>> {
    let mut counts = Vec::new();
    let mut rest = text;
    while let Some(index) = rest.find(suffix) {
        let digits = digits_before(&rest[..index]);
        if digits.is_empty() {
            bail!("{path} is missing a smoke count");
        }
        counts.push(parse_count(path, digits)?);
        rest = &rest[index + suffix.len()..];
    }
    if counts.is_empty() {
        bail!("{path} has no smoke count");
    }
    Ok(counts)
}

fn counts_after(text: &str, prefix: &str, path: &str) -> Result<Vec<usize>> {
    let mut counts = Vec::new();
    let mut rest = text;
    while let Some(index) = rest.find(prefix) {
        let after = &rest[index + prefix.len()..];
        let digits = digits_after(after);
        if digits.is_empty() {
            bail!("{path} is missing a smoke count");
        }
        counts.push(parse_count(path, digits)?);
        rest = &after[digits.len()..];
    }
    if counts.is_empty() {
        bail!("{path} has no smoke count");
    }
    Ok(counts)
}

fn digits_before(text: &str) -> &str {
    let start = text
        .char_indices()
        .rev()
        .find(|(_, ch)| !ch.is_ascii_digit())
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    &text[start..]
}

fn digits_after(text: &str) -> &str {
    let end = text
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(text.len());
    &text[..end]
}

fn parse_count(path: &str, digits: &str) -> Result<usize> {
    digits
        .parse()
        .with_context(|| format!("{path} smoke count {digits}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn include_list_matches_docs() {
        let census = load_census(&root()).expect("load smoke lists");
        let include_len = census.include.len();
        assert!(
            census
                .ci_doc_counts
                .iter()
                .all(|count| *count == include_len),
            "docs/guide/ops/ci.md counts {:?} vs include {include_len}",
            census.ci_doc_counts
        );
        check_census(&census).expect("smoke lists match");
    }

    #[test]
    fn ci_doc_count_mismatch_names_the_file() {
        let repo = root();
        let mut census = load_census(&repo).expect("load smoke lists");
        let include_len = census.include.len();
        let wrong = include_len.saturating_sub(1);
        let ci_doc = census.ci_doc.replacen(
            &format!("{include_len} parallel matrix jobs"),
            &format!("{wrong} parallel matrix jobs"),
            1,
        );
        assert!(
            ci_doc.contains(&format!("{wrong} parallel matrix jobs")),
            "docs/guide/ops/ci.md fixture did not adjust the smoke count"
        );
        census.ci_doc_counts =
            ci_doc_smoke_counts(&ci_doc).expect("parse docs/guide/ops/ci.md fixture");
        assert_eq!(census.ci_doc_counts, vec![wrong, include_len]);
        let err = check_census(&census).expect_err("docs/guide/ops/ci.md count mismatch");
        assert_eq!(
            err.to_string(),
            format!(
                "docs/guide/ops/ci.md count {wrong} does not match workflow include length {include_len}"
            )
        );
    }

    #[test]
    fn workflow_board_missing_ci_names_the_board() {
        let mut census = load_census(&root()).expect("load smoke lists");
        let board = "qemu_virt_aarch64";
        assert!(
            census.include.iter().any(|name| name == board),
            "{board} is not in the workflow include list"
        );
        assert!(census.ci_true.remove(board));
        let err = check_census(&census).expect_err("missing ci");
        assert_eq!(
            err.to_string(),
            "qemu_virt_aarch64 is in the workflow include list but ci is not true"
        );
    }

    #[test]
    fn ci_true_outside_the_workflow_must_be_named() {
        let mut census = load_census(&root()).expect("load smoke lists");
        census.ci_true.insert("not_a_real_board".to_string());
        let err = check_census(&census).expect_err("unlisted board");
        assert!(
            err.to_string().contains(
                "docs/guide/ops/ci.md \"In test-all, outside the workflow\" is missing not_a_real_board"
            ),
            "{err}"
        );
    }
}
