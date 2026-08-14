//! Reading the **names** out of a written parameter list — the one thing the
//! §2a desugar needs that [`super::FnParts::params_text`] (raw source text)
//! does not already answer.
//!
//! Every other consumer of `params_text` splices it VERBATIM (`join_receiver`
//! / `join_trailing_receiver` prepend or append one receiver and copy the rest
//! byte-for-byte), so until now nothing had to look inside it. A generated
//! FORWARDER does: it declares the op's own parameters and then passes them on
//! by name, so it needs `["n", "m"]` out of `"n: Int, m: Tuple<u8, usize>"`.
//!
//! # Why splitting on `,` is wrong, and what this does instead
//!
//! A type argument list carries commas — `Tuple<u8, usize>`, `List<T, 4>`,
//! `(| a: u8, b: usize |)` — so a naive `split(',')` cuts a parameter in half
//! and yields a name that was never written. The split here is **depth-aware**:
//! it counts `<`/`>`, `(`/`)`, `[`/`]` and `{`/`}` and cuts only at depth 0.
//! Within a parameter the name is everything before the first depth-0 `:`, the
//! manifest-typing surface's one shape (`CLAUDE.md` §0 — "every type visible in
//! the syntax"), so there is no second form to guess at.
//!
//! # It REFUSES rather than guesses
//!
//! [`names`] returns `None` for a list it cannot read honestly — unbalanced
//! delimiters, a parameter with no `:`, an empty or non-identifier name. The
//! caller then emits no forwarder for that handler, which leaves the existing
//! **E0507** refusal exactly where it was: an operation nothing supplies. A
//! wrong name spliced into generated text would be a compile error inside
//! text the author never wrote, which is strictly worse than the honest
//! refusal it replaced.

/// The parameter NAMES of a written parameter list's inner text, in order.
///
/// `""` (a niladic fn) is `Some(vec![])` — no parameters is a lawful answer,
/// not a failure. `None` means "this list cannot be read"; see the module docs.
pub(super) fn names(params_text: &str) -> Option<Vec<&str>> {
    let mut out = Vec::new();
    for part in split_top_level(params_text)? {
        out.push(name_of(part)?);
    }
    Some(out)
}

/// Split on depth-0 commas. `None` if the delimiters do not balance.
fn split_top_level(text: &str) -> Option<Vec<&str>> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (i, ch) in trimmed.char_indices() {
        match ch {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' | ')' | ']' | '}' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            ',' if depth == 0 => {
                parts.push(&trimmed[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    parts.push(&trimmed[start..]);
    Some(parts)
}

/// One parameter's bound name: everything before its first depth-0 `:`.
///
/// The depth guard matters for the same reason the split does — a named-tuple
/// parameter type `(| a: u8, b: usize |)` carries `:` of its own, and the
/// parameter's own `:` is the first one outside it.
fn name_of(param: &str) -> Option<&str> {
    let mut depth = 0i32;
    for (i, ch) in param.char_indices() {
        match ch {
            '<' | '(' | '[' | '{' => depth += 1,
            '>' | ')' | ']' | '}' => depth -= 1,
            ':' if depth == 0 => {
                let name = param[..i].trim();
                return is_ident(name).then_some(name);
            }
            _ => {}
        }
    }
    None
}

/// Whether `s` is one plain identifier — the only thing a parameter binder can
/// be in generated text (a destructuring binder is refused upstream, `E0312`).
fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_niladic_list_has_no_names() {
        assert_eq!(names(""), Some(vec![]));
        assert_eq!(names("   "), Some(vec![]));
    }

    #[test]
    fn one_parameter() {
        assert_eq!(names("n: Int"), Some(vec!["n"]));
    }

    #[test]
    fn several_parameters() {
        assert_eq!(names("a: Int, b: String<8>"), Some(vec!["a", "b"]));
    }

    /// THE NAMED UNKNOWN: a generic type argument carries commas of its own,
    /// so a naive `split(',')` yields ` usize>` as a parameter and mines a name
    /// out of it that was never written.
    #[test]
    fn a_generic_type_argument_is_not_a_parameter_boundary() {
        assert_eq!(
            names("n: Int, m: Tuple<u8, usize>, z: List<Int, 4>"),
            Some(vec!["n", "m", "z"])
        );
    }

    /// A named-tuple parameter type carries BOTH commas and colons.
    #[test]
    fn a_named_tuple_type_is_read_whole() {
        assert_eq!(
            names("p: (| a: u8, b: usize |), q: Int"),
            Some(vec!["p", "q"])
        );
    }

    #[test]
    fn nested_generics_nest() {
        assert_eq!(names("x: List<Tuple<Int, Int>, 4>"), Some(vec!["x"]));
    }

    #[test]
    fn a_parameter_without_a_type_is_refused() {
        // Manifest typing: a parameter always writes its type. Anything else is
        // not a shape this reads — it refuses rather than guessing.
        assert_eq!(names("n"), None);
        assert_eq!(names("a: Int, b"), None);
    }

    #[test]
    fn an_unbalanced_list_is_refused() {
        assert_eq!(names("n: Tuple<u8, usize"), None);
        assert_eq!(names("n: Int>"), None);
    }

    #[test]
    fn a_non_identifier_binder_is_refused() {
        assert_eq!(names("{ a, b }: Pair"), None);
        assert_eq!(names(": Int"), None);
    }

    #[test]
    fn whitespace_is_trimmed_off_every_name() {
        assert_eq!(names("  a : Int ,  b : Int  "), Some(vec!["a", "b"]));
    }
}
