//! Histogram of repository files by line count.

use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

const LARGEST: usize = 10;
const BAR_WIDTH: usize = 40;
const SKIP_DIRS: &[&str] = &[".git", "build", "deps", "target"];

struct FileLines {
    path: PathBuf,
    lines: usize,
}

struct Bucket {
    label: &'static str,
    min: usize,
    max: Option<usize>,
}

const BUCKETS: &[Bucket] = &[
    Bucket {
        label: "0",
        min: 0,
        max: Some(0),
    },
    Bucket {
        label: "1-10",
        min: 1,
        max: Some(10),
    },
    Bucket {
        label: "11-50",
        min: 11,
        max: Some(50),
    },
    Bucket {
        label: "51-100",
        min: 51,
        max: Some(100),
    },
    Bucket {
        label: "101-250",
        min: 101,
        max: Some(250),
    },
    Bucket {
        label: "251-500",
        min: 251,
        max: Some(500),
    },
    Bucket {
        label: "501-1000",
        min: 501,
        max: Some(1000),
    },
    Bucket {
        label: "1001-2000",
        min: 1001,
        max: Some(2000),
    },
    Bucket {
        label: "2001+",
        min: 2001,
        max: None,
    },
];

/// Walk `root` and print a line-count histogram.
pub fn print_line_hist(root: &Path) -> Result<()> {
    let files = collect_files(root)?;
    print!("{}", format_report(root, &files));
    Ok(())
}

fn collect_files(root: &Path) -> Result<Vec<FileLines>> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        visit_dir(root, &dir, &mut stack, &mut files)?;
    }
    files.sort_by(|a, b| b.lines.cmp(&a.lines).then_with(|| a.path.cmp(&b.path)));
    Ok(files)
}

fn visit_dir(
    root: &Path,
    dir: &Path,
    stack: &mut Vec<PathBuf>,
    files: &mut Vec<FileLines>,
) -> Result<()> {
    let entries = fs::read_dir(dir).with_context(|| format!("read {}", dir.display()))?;
    for entry in entries {
        let entry = entry.with_context(|| format!("read entry in {}", dir.display()))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .with_context(|| format!("stat {}", path.display()))?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            if !skip_dir(&path) {
                stack.push(path);
            }
            continue;
        }
        if file_type.is_file()
            && !is_git_file(&path)
            && let Some(lines) = count_file_lines(&path)?
        {
            files.push(FileLines {
                path: relative_to(root, &path),
                lines,
            });
        }
    }
    Ok(())
}

fn skip_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| SKIP_DIRS.contains(&name))
}

fn is_git_file(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == ".git")
}

fn relative_to(root: &Path, path: &Path) -> PathBuf {
    path.strip_prefix(root).unwrap_or(path).to_path_buf()
}

fn count_file_lines(path: &Path) -> Result<Option<usize>> {
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    if bytes.contains(&0) {
        return Ok(None);
    }
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return Ok(None);
    };
    Ok(Some(count_lines(text)))
}

fn count_lines(text: &str) -> usize {
    text.lines().count()
}

fn bucket_index(lines: usize) -> usize {
    BUCKETS
        .iter()
        .position(|bucket| lines >= bucket.min && bucket.max.is_none_or(|max| lines <= max))
        .unwrap_or(BUCKETS.len() - 1)
}

fn format_report(root: &Path, files: &[FileLines]) -> String {
    let mut counts = vec![0usize; BUCKETS.len()];
    for file in files {
        counts[bucket_index(file.lines)] += 1;
    }
    let mut out = String::new();
    writeln!(out, "line-count histogram for {}", root.display()).expect("format into string");
    writeln!(out, "files: {}\n", files.len()).expect("format into string");
    out.push_str(&format_histogram(&counts));
    out.push_str("\nlargest files:\n");
    out.push_str(&format_largest(files));
    out
}

fn format_histogram(counts: &[usize]) -> String {
    let peak = counts.iter().copied().max().unwrap_or(0).max(1);
    let mut out = String::from("lines        files\n");
    for (bucket, count) in BUCKETS.iter().zip(counts) {
        let bar_len = count.saturating_mul(BAR_WIDTH) / peak;
        let bar = "#".repeat(bar_len);
        writeln!(out, "{:<12} {:>5}  {bar}", bucket.label, count).expect("format into string");
    }
    out
}

fn format_largest(files: &[FileLines]) -> String {
    if files.is_empty() {
        return "  (none)\n".to_string();
    }
    let mut out = String::new();
    for file in files.iter().take(LARGEST) {
        writeln!(out, "  {:>6}  {}", file.lines, file.path.display()).expect("format into string");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn count_lines_matches_text_shape() {
        assert_eq!(count_lines(""), 0);
        assert_eq!(count_lines("one"), 1);
        assert_eq!(count_lines("one\n"), 1);
        assert_eq!(count_lines("one\ntwo"), 2);
        assert_eq!(count_lines("one\ntwo\n"), 2);
    }

    #[test]
    fn buckets_cover_line_counts() {
        assert_eq!(BUCKETS[bucket_index(0)].label, "0");
        assert_eq!(BUCKETS[bucket_index(10)].label, "1-10");
        assert_eq!(BUCKETS[bucket_index(11)].label, "11-50");
        assert_eq!(BUCKETS[bucket_index(2001)].label, "2001+");
    }

    #[test]
    fn walk_skips_ignored_trees_and_bins() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write_lines(&root.join("keep.rs"), 3);
        write_lines(&root.join("src/lib.rs"), 12);
        fs::create_dir_all(root.join("deps/workspace")).unwrap();
        write_lines(&root.join("deps/workspace/skip.rs"), 80);
        fs::create_dir_all(root.join("build")).unwrap();
        write_lines(&root.join("build/out.rs"), 40);
        fs::create_dir_all(root.join("crate/target")).unwrap();
        write_lines(&root.join("crate/target/gen.rs"), 90);
        fs::write(root.join("blob.bin"), [0, 1, 2, b'\n']).unwrap();
        fs::write(root.join(".git"), "gitdir: /tmp/worktree\n").unwrap();
        fs::create_dir_all(root.join("nested")).unwrap();
        fs::write(root.join("nested/.git"), "gitdir: /tmp/submodule\n").unwrap();
        write_lines(&root.join("src/target"), 5);

        let files = collect_files(root).unwrap();
        let paths: Vec<_> = files
            .iter()
            .map(|file| file.path.to_string_lossy().into_owned())
            .collect();
        assert_eq!(files.len(), 3, "{paths:?}");
        assert!(paths.iter().any(|path| path.ends_with("keep.rs")));
        assert!(paths.iter().any(|path| path.ends_with("lib.rs")));
        assert!(paths.iter().any(|path| path.ends_with("target")));
        assert!(
            !paths.iter().any(|path| {
                Path::new(path)
                    .file_name()
                    .is_some_and(|name| name == ".git")
            }),
            "{paths:?}"
        );
        assert_eq!(files[0].lines, 12);
        assert_eq!(files[1].lines, 5);
        assert_eq!(files[2].lines, 3);

        let report = format_report(root, &files);
        assert!(report.contains("files: 3"), "{report}");
        assert!(report.contains("1-10"), "{report}");
        assert!(report.contains("11-50"), "{report}");
        assert!(report.contains("keep.rs"), "{report}");
        assert!(report.contains("lib.rs"), "{report}");
    }

    fn write_lines(path: &Path, lines: usize) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let mut file = fs::File::create(path).unwrap();
        for i in 0..lines {
            writeln!(file, "line {i}").unwrap();
        }
    }
}
