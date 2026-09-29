//! The project manifest — `project.ck`, parsed as CkLang (slice L1).
//!
//! `docs/modules.md` locks the manifest's *role* (name the project, list its
//! dependencies by local path) and that it is **CkLang data**, the same line
//! `config.{env}.ck` follows — configuration is the language, not a second
//! config format. v0 reads two top-level constants:
//!
//! ```text
//! mod Project
//! const name: String = "greeter";
//! const deps: List<String> = ["../shared"];
//! const tickInterval: Int = 1000000;
//! ```
//!
//! Extraction is deliberately shallow: it does not evaluate the file, it reads
//! the string literals under the `name` and `deps` constants. The annotation
//! (`String` / `List<String>`) carries no string literals, so collecting every
//! `StringLit` under a `const` yields exactly its value. Escapes are not
//! processed in v0 — a manifest path is a plain literal. `tickInterval` reads
//! the same way one tier over: the first `IntLit` under the constant, because
//! an `Int` annotation carries no integer literal either.
//!
//! **`tickInterval`** (owner ruling, 2026-08-12) is the period, in
//! nanoseconds, of the tick every actor with a receive set registers to drain
//! its own mailboxes (`ck_load::desugar::drive`). It is OPTIONAL — absent means
//! [`crate::DEFAULT_TICK_INTERVAL_NS`] (1 ms) — and it feeds ONLY that
//! generated registration: hand-written CkLang calling `Floor::tick(…)`
//! directly passes its own period and is untouched by it.

use ck_lex::SyntaxKind;
use ck_span::Span;
use ck_syntax::{DeclHead, SyntaxChild, SyntaxNode, child_nodes};

/// One dependency the manifest declares: the local path string as written, and
/// the span of that string literal so [`crate::loader`] can point **E0604** at
/// it when the path's source is absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    pub path: String,
    pub span: Span,
}

/// A parsed `project.ck`. `name` is the project's declared name (`None` if the
/// manifest omits the `name` constant); `deps` are its local-path dependencies
/// in declaration order; `tick_interval` is the optional `tickInterval`
/// setting with the span of its literal, so the loader can point **E0605** at
/// the number the author wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifest {
    pub name: Option<String>,
    pub deps: Vec<Dependency>,
    pub tick_interval: Option<(u64, Span)>,
}

/// Read `name` and `deps` out of a parsed `project.ck` tree. Unknown constants
/// and any other declarations are ignored (forward-compatible: a later schema
/// may add fields without breaking older readers).
pub(crate) fn extract(tree: &SyntaxNode, src: &str) -> Manifest {
    let mut manifest = Manifest::default();
    for node in child_nodes(tree) {
        let Some(DeclHead::Const(decl)) = DeclHead::from_node(node) else {
            continue;
        };
        let Some(name_tok) = decl.name() else {
            continue;
        };
        match name_tok.text(src) {
            "name" => manifest.name = string_lits(node, src).into_iter().next().map(|(t, _)| t),
            "deps" => {
                manifest.deps = string_lits(node, src)
                    .into_iter()
                    .map(|(path, span)| Dependency { path, span })
                    .collect();
            }
            "tickInterval" => manifest.tick_interval = first_int_lit(node, src),
            _ => {}
        }
    }
    manifest
}

/// The first integer literal under `node`, as `(value, span)`. An `Int`
/// annotation carries no literal, so the first one under a `const` IS its
/// value — the same shallowness `string_lits` relies on. A literal too large
/// for a `u64` reads as `None`: it cannot be a period anyone meant.
fn first_int_lit(node: &SyntaxNode, src: &str) -> Option<(u64, Span)> {
    let mut out = Vec::new();
    collect_ints(node, src, &mut out);
    out.into_iter().next()
}

fn collect_ints(node: &SyntaxNode, src: &str, out: &mut Vec<(u64, Span)>) {
    for child in &node.children {
        match child {
            SyntaxChild::Token(tok) if tok.kind == SyntaxKind::IntLit => {
                let raw = &src[tok.span.start.to_usize()..tok.span.end.to_usize()];
                if let Ok(v) = raw.replace('_', "").parse::<u64>() {
                    out.push((v, tok.span));
                }
            }
            SyntaxChild::Node(inner) => collect_ints(inner, src, out),
            SyntaxChild::Token(_) => {}
        }
    }
}

/// Every string literal under `node`, as `(unquoted text, span)` in source
/// order. A `const`'s value is the only place a `StringLit` appears, so this
/// captures the constant's string contents and nothing from its annotation.
fn string_lits(node: &SyntaxNode, src: &str) -> Vec<(String, Span)> {
    let mut out = Vec::new();
    collect(node, src, &mut out);
    out
}

fn collect(node: &SyntaxNode, src: &str, out: &mut Vec<(String, Span)>) {
    for child in &node.children {
        match child {
            SyntaxChild::Token(tok) if tok.kind == SyntaxKind::StringLit => {
                let raw = &src[tok.span.start.to_usize()..tok.span.end.to_usize()];
                out.push((unquote(raw).to_owned(), tok.span));
            }
            SyntaxChild::Node(inner) => collect(inner, src, out),
            SyntaxChild::Token(_) => {}
        }
    }
}

/// Strip the surrounding double quotes from a string-literal lexeme. A literal
/// the lexer accepted always has both quotes; anything else is returned as-is.
fn unquote(lexeme: &str) -> &str {
    lexeme
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(lexeme)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    fn manifest_of(src: &str) -> Manifest {
        let file = FileId(0);
        let tree = parse(file, lex(file, src)).tree;
        extract(&tree, src)
    }

    #[test]
    fn reads_name_and_local_path_deps() {
        let src = "mod Project\n\nconst name: String = \"greeter\";\n\
                   const deps: List<String> = [\"../shared\", \"src/modules/db\"];\n";
        let m = manifest_of(src);
        assert_eq!(m.name.as_deref(), Some("greeter"));
        let paths: Vec<&str> = m.deps.iter().map(|d| d.path.as_str()).collect();
        assert_eq!(paths, ["../shared", "src/modules/db"]);
    }

    #[test]
    fn empty_deps_list_is_no_dependencies() {
        let src = "mod Project\n\nconst name: String = \"solo\";\nconst deps: List<String> = [];\n";
        let m = manifest_of(src);
        assert_eq!(m.name.as_deref(), Some("solo"));
        assert!(m.deps.is_empty());
    }

    #[test]
    fn missing_name_constant_yields_none() {
        let src = "mod Project\n\nconst deps: List<String> = [];\n";
        assert_eq!(manifest_of(src).name, None);
    }

    #[test]
    fn dependency_span_points_at_the_path_literal() {
        // The E0604 anchor must be the path string, not the whole const.
        let src = "mod Project\nconst deps: List<String> = [\"../x\"];\n";
        let m = manifest_of(src);
        let dep = &m.deps[0];
        let lexeme = &src[dep.span.start.to_usize()..dep.span.end.to_usize()];
        assert_eq!(lexeme, "\"../x\"", "span covers the quoted literal");
    }
}
