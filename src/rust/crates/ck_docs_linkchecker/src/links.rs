//! Inline-link extraction from Markdown source.

/// Extract every inline link / image target from `text`, returning
/// `(line, target)` pairs with 1-based line numbers.
///
/// Targets are taken verbatim from `](target)` spans — both links
/// (`[t](u)`) and images (`![alt](u)`), since an image's `u` is also a path
/// worth checking. Fenced code blocks (```` ``` ````) and inline code spans
/// (`` `…` ``) are skipped so code samples that happen to contain `](` do not
/// register as links. Reference-style links (`[t][ref]`) are not used in the
/// docs and are not handled.
#[must_use]
pub(crate) fn extract(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut in_fence = false;
    for (i, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        line_links(line, i + 1, &mut out);
    }
    out
}

/// Scan one line for `](target)` spans outside inline-code regions.
fn line_links(line: &str, lineno: usize, out: &mut Vec<(usize, String)>) {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut in_code = false;
    while i < bytes.len() {
        match bytes[i] {
            b'`' => in_code = !in_code,
            b']' if !in_code && bytes.get(i + 1) == Some(&b'(') => {
                // `]` and `(` are ASCII, so `i + 2` is a char boundary; the
                // closing `)` we search for is ASCII too.
                if let Some(rel) = line[i + 2..].find(')') {
                    out.push((lineno, line[i + 2..i + 2 + rel].to_string()));
                    i += 2 + rel + 1;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::extract;

    #[test]
    fn extracts_link_targets_with_line_numbers() {
        let text = "intro\nsee [a](one.md) and [b](two.md#sec).";
        assert_eq!(
            extract(text),
            vec![(2, "one.md".to_string()), (2, "two.md#sec".to_string()),]
        );
    }

    #[test]
    fn skips_fenced_code_blocks() {
        let text = "```\n[x](not-a-link.md)\n```\n[y](real.md)";
        assert_eq!(extract(text), vec![(4, "real.md".to_string())]);
    }

    #[test]
    fn skips_inline_code_spans() {
        let text = "literal `[x](nope.md)` then [y](yes.md)";
        assert_eq!(extract(text), vec![(1, "yes.md".to_string())]);
    }

    #[test]
    fn handles_image_targets() {
        let text = "![alt](pic.png)";
        assert_eq!(extract(text), vec![(1, "pic.png".to_string())]);
    }
}
