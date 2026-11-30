//! Line-based diff for the GPUI file-changes viewer.
//!
//! A dependency-free LCS diff over the `beforeContent`/`afterContent` pair of
//! each `fileChanges[]` snapshot entry. Pure logic — no GPUI, no I/O — so the
//! algorithm is unit-tested directly against known edits.

/// One rendered line of a unified diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub old_no: Option<usize>,
    pub new_no: Option<usize>,
    pub text: String,
}

/// Lines above this cap on either side skip the LCS table (memory bound) and
/// render as a wholesale replacement instead.
pub const MAX_DIFF_LINES: usize = 2_000;

/// Split into display lines, normalizing CRLF and dropping the trailing
/// newline's empty tail (a trailing newline is not an extra empty line).
fn split_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
}

/// Compute the unified line diff between two file contents.
pub fn diff_lines(before: &str, after: &str) -> Vec<DiffLine> {
    let a = split_lines(before);
    let b = split_lines(after);
    if a.len() > MAX_DIFF_LINES || b.len() > MAX_DIFF_LINES {
        // Honest fallback for huge files: show the replacement, not a fake diff.
        let mut out = Vec::new();
        for (no, text) in a.iter().enumerate().take(5) {
            out.push(DiffLine {
                kind: DiffKind::Removed,
                old_no: Some(no + 1),
                new_no: None,
                text: (*text).to_string(),
            });
        }
        if a.len() > 5 {
            out.push(DiffLine {
                kind: DiffKind::Removed,
                old_no: None,
                new_no: None,
                text: format!("… {} lines total", a.len()),
            });
        }
        for (no, text) in b.iter().enumerate().take(5) {
            out.push(DiffLine {
                kind: DiffKind::Added,
                old_no: None,
                new_no: Some(no + 1),
                text: (*text).to_string(),
            });
        }
        if b.len() > 5 {
            out.push(DiffLine {
                kind: DiffKind::Added,
                old_no: None,
                new_no: None,
                text: format!("… {} lines total", b.len()),
            });
        }
        return out;
    }

    // LCS table: lcs[i][j] = LCS length of a[i..] and b[j..].
    let n = a.len();
    let m = b.len();
    let mut lcs = vec![0u32; (n + 1) * (m + 1)];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i * (m + 1) + j] = if a[i] == b[j] {
                lcs[(i + 1) * (m + 1) + j + 1] + 1
            } else {
                lcs[(i + 1) * (m + 1) + j].max(lcs[i * (m + 1) + j + 1])
            };
        }
    }

    let mut out = Vec::with_capacity(n + m);
    let mut old_no = 0usize;
    let mut new_no = 0usize;
    let mut i = 0usize;
    let mut j = 0usize;
    while i < n && j < m {
        if a[i] == b[j] {
            old_no += 1;
            new_no += 1;
            out.push(DiffLine {
                kind: DiffKind::Context,
                old_no: Some(old_no),
                new_no: Some(new_no),
                text: a[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if lcs[(i + 1) * (m + 1) + j] >= lcs[i * (m + 1) + j + 1] {
            old_no += 1;
            out.push(DiffLine {
                kind: DiffKind::Removed,
                old_no: Some(old_no),
                new_no: None,
                text: a[i].to_string(),
            });
            i += 1;
        } else {
            new_no += 1;
            out.push(DiffLine {
                kind: DiffKind::Added,
                old_no: None,
                new_no: Some(new_no),
                text: b[j].to_string(),
            });
            j += 1;
        }
    }
    while i < n {
        old_no += 1;
        out.push(DiffLine {
            kind: DiffKind::Removed,
            old_no: Some(old_no),
            new_no: None,
            text: a[i].to_string(),
        });
        i += 1;
    }
    while j < m {
        new_no += 1;
        out.push(DiffLine {
            kind: DiffKind::Added,
            old_no: None,
            new_no: Some(new_no),
            text: b[j].to_string(),
        });
        j += 1;
    }
    out
}

/// Added/removed line counts for the file header.
pub fn diff_stats(lines: &[DiffLine]) -> (usize, usize) {
    let added = lines.iter().filter(|l| l.kind == DiffKind::Added).count();
    let removed = lines.iter().filter(|l| l.kind == DiffKind::Removed).count();
    (added, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(lines: &[DiffLine]) -> Vec<DiffKind> {
        lines.iter().map(|l| l.kind.clone()).collect()
    }

    #[test]
    fn identical_contents_are_all_context() {
        let lines = diff_lines("a\nb\nc", "a\nb\nc");
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|l| l.kind == DiffKind::Context));
        assert_eq!(lines[0].old_no, Some(1));
        assert_eq!(lines[0].new_no, Some(1));
    }

    #[test]
    fn pure_addition_appends_added_lines() {
        let lines = diff_lines("a\nb", "a\nb\nc");
        assert_eq!(
            kinds(&lines),
            vec![DiffKind::Context, DiffKind::Context, DiffKind::Added]
        );
        assert_eq!(lines[2].text, "c");
        assert_eq!(lines[2].new_no, Some(3));
        assert_eq!(lines[2].old_no, None);
    }

    #[test]
    fn pure_removal_produces_removed_lines() {
        let lines = diff_lines("a\nb\nc", "a\nc");
        assert_eq!(
            kinds(&lines),
            vec![DiffKind::Context, DiffKind::Removed, DiffKind::Context]
        );
        assert_eq!(lines[1].text, "b");
        assert_eq!(lines[1].old_no, Some(2));
        assert_eq!(lines[1].new_no, None);
    }

    #[test]
    fn replacement_mixes_remove_and_add() {
        let lines = diff_lines("old line", "new line");
        assert_eq!(kinds(&lines), vec![DiffKind::Removed, DiffKind::Added]);
        assert_eq!(lines[0].text, "old line");
        assert_eq!(lines[1].text, "new line");
    }

    #[test]
    fn crlf_and_trailing_newline_are_normalized() {
        let lines = diff_lines("a\r\nb\r\n", "a\nb");
        assert!(lines.iter().all(|l| l.kind == DiffKind::Context));
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn empty_to_content_is_all_added() {
        let lines = diff_lines("", "one\ntwo");
        assert_eq!(kinds(&lines), vec![DiffKind::Added, DiffKind::Added]);
        let (added, removed) = diff_stats(&lines);
        assert_eq!((added, removed), (2, 0));
    }

    #[test]
    fn oversized_files_fall_back_to_a_replacement_summary() {
        let big = "x\n".repeat(MAX_DIFF_LINES + 10);
        let lines = diff_lines(&big, "y");
        assert!(lines.iter().any(|l| l.text.contains("lines total")));
        let (_, removed) = diff_stats(&lines);
        assert!(removed >= 5);
    }

    #[test]
    fn diff_stats_counts_both_sides() {
        let lines = diff_lines("keep\nold", "keep\nnew\nextra");
        let (added, removed) = diff_stats(&lines);
        assert_eq!((added, removed), (2, 1));
    }
}
