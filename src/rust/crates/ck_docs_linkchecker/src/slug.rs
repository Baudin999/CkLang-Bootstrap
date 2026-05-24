//! GitHub-style heading-to-anchor slugification.

/// Convert a heading's text to the anchor slug GitHub would generate for it.
///
/// The rules (matching GitHub-flavored Markdown rendering):
/// - lowercase;
/// - keep letters, digits, `_`, and `-`;
/// - convert each space to a hyphen;
/// - drop every other character (punctuation, backticks, em dashes, …).
///
/// Hyphens are *not* collapsed. A heading like `` `Panic` — the transport ``
/// slugifies to `panic--the-transport` (the spaces flanking the dropped em
/// dash both become hyphens), which is exactly what GitHub links resolve to.
#[must_use]
pub fn slugify(heading: &str) -> String {
    let mut out = String::new();
    for c in heading.trim().chars() {
        if c.is_alphanumeric() || c == '_' || c == '-' {
            out.extend(c.to_lowercase());
        } else if c == ' ' {
            out.push('-');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::slugify;

    #[test]
    fn lowercases_and_hyphenates() {
        assert_eq!(slugify("Hello World"), "hello-world");
        assert_eq!(slugify("No GC"), "no-gc");
        assert_eq!(slugify("The native floor"), "the-native-floor");
    }

    #[test]
    fn drops_backticks_and_keeps_existing_hyphens() {
        assert_eq!(slugify("`Bytes`"), "bytes");
        assert_eq!(slugify("name-uniqueness"), "name-uniqueness");
    }

    #[test]
    fn em_dash_yields_double_hyphen() {
        assert_eq!(
            slugify("`Panic` — the unified failure transport"),
            "panic--the-unified-failure-transport"
        );
    }

    #[test]
    fn drops_punctuation() {
        assert_eq!(
            slugify("Why the context parameter <Ctx>?"),
            "why-the-context-parameter-ctx"
        );
    }
}
