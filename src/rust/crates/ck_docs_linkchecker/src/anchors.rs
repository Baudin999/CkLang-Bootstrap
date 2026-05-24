//! Heading collection: the set of `#anchor` slugs a Markdown file exposes.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use crate::slug::slugify;

/// Collect the set of valid GitHub-style anchor slugs for the headings in the
/// Markdown file at `path`.
///
/// # Panics
///
/// Panics if `path` cannot be read. Callers reach here only after confirming
/// the file exists, so a read failure is a genuine fault worth surfacing.
#[must_use]
pub(crate) fn collect(path: &Path) -> BTreeSet<String> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("ck_docs_linkchecker: cannot read {}: {e}", path.display()));
    anchors_in(&text)
}

/// Compute the anchor set for already-loaded Markdown `text`.
///
/// Duplicate headings get GitHub's disambiguating suffix: the first `foo`
/// heading is `#foo`, the second `#foo-1`, the third `#foo-2`, and so on.
fn anchors_in(text: &str) -> BTreeSet<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut set = BTreeSet::new();
    let mut in_fence = false;

    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let Some(heading) = heading_text(line) else {
            continue;
        };
        let base = slugify(heading);
        if base.is_empty() {
            continue;
        }
        let n = counts.entry(base.clone()).or_insert(0);
        let anchor = if *n == 0 {
            base.clone()
        } else {
            format!("{base}-{n}")
        };
        *n += 1;
        set.insert(anchor);
    }
    set
}

/// Return the heading text if `line` is an ATX heading (`#`–`######` followed
/// by a space), else `None`.
fn heading_text(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let hashes = trimmed.bytes().take_while(|b| *b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &trimmed[hashes..];
    // A real ATX heading needs whitespace after the hashes; `#foo` is not one.
    rest.strip_prefix(' ').map(str::trim)
}

#[cfg(test)]
mod tests {
    use super::anchors_in;

    fn set(text: &str) -> Vec<String> {
        anchors_in(text).into_iter().collect()
    }

    #[test]
    fn collects_headings_at_each_level() {
        let text = "# Title\n## Section One\n###### Deep";
        assert_eq!(set(text), vec!["deep", "section-one", "title"]);
    }

    #[test]
    fn ignores_non_headings_and_fences() {
        let text = "#nospace is not a heading\n```\n# fenced\n```\ntext # mid";
        assert!(anchors_in(text).is_empty());
    }

    #[test]
    fn duplicate_headings_get_numeric_suffixes() {
        let text = "# Dup\n# Dup\n# Dup";
        assert_eq!(set(text), vec!["dup", "dup-1", "dup-2"]);
    }
}
