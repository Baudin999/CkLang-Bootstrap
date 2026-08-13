//! The boot expansion — `Program::boot(cell)` becomes the declared roster
//! (owner ruling #34, 2026-08-13).
//!
//! > Boot is neither a compiler-synthesised prologue (Rust magic) nor author
//! > `fn main` code (new syntax): it is the DECLARED semantics of `Program.ck`,
//! > executed by `Bootstrap.ck` — CkLang running CkLang.
//!
//! `Bootstrap.ck` writes ONE ordinary CkLang call:
//!
//! ```text
//! Program::boot(sup.id);
//! ```
//!
//! and this pass replaces it with one `ck_start` per declared instance —
//! exactly the call `rewrite::try_rewrite_start` already emits for
//! `Actor::start::<Mod::Ty>()` inside an actor body, with the Supervisor's
//! registry base threaded in as the written argument rather than as `c.sup`:
//!
//! ```text
//!   Worker::ck_start(sup.id);
//!   Worker::ck_start(sup.id);
//!   Logger::ck_start(sup.id);
//! ```
//!
//! One ordinary statement per instance, on the site's own indentation — not a
//! block expression, because the boot IS a sequence of starts and a block would
//! wrap it in a value position it never occupies.
//!
//! # This is the TickSites shape, not a new one
//!
//! The compiler enumerates a DECLARED fact into a table and CkLang consumes it.
//! `TickSites` numbers registration sites and the drive turns a tag back into a
//! **direct** call — no `FuncAddr`, no `CallIndirect`. The roster is the same
//! bargain one tier earlier: the table is statically known at load time, so the
//! iteration is discharged where every bound in this language is discharged —
//! before the program runs. Nothing dispatches on a runtime tag, so no widened
//! `Floor::call_indirect` (LC8) and no second sanctioned grain are needed.
//!
//! # The opt-in law is a deletion, not a branch
//!
//! > A program whose `Program.ck` declares no instances has no boot phase and
//! > is byte-identical to today — the boot is opt-in by declaration, never
//! > ambient. — owner ruling #34
//!
//! An empty roster therefore deletes the whole `Program::boot(…)` **statement**
//! — its indentation, its call and its `;` — rather than leaving an empty block
//! behind. The regenerated page is then byte-for-byte the page as written minus
//! that one line, which is what makes "no declaration ⇒ nothing changed" a
//! property of the text rather than a claim about the backend. The
//! stdlib-only closure (which has no app, hence no roster) takes this path,
//! so `Bootstrap.ck` still compiles alone.

use ck_lex::SyntaxKind;
use ck_syntax::{SyntaxChild, SyntaxNode};

use crate::program::Roster;

/// The site this pass expands. A written call, never a module-name probe: the
/// page that declares the boot site is whichever page wrote this call.
const BOOT_SITE: &str = "Program::boot";

/// Expand the `Program::boot(cell)` site in `src` against `roster`, returning
/// the regenerated page — or `None` if the page has no such site, which is
/// every page but the entry shell.
pub(crate) fn expand(src: &str, tree: &SyntaxNode, roster: &Roster) -> Option<String> {
    let site = find_site(src, tree)?;
    let mut out = String::with_capacity(src.len());
    out.push_str(&src[..site.start]);
    out.push_str(&emit(roster, &site.arg, &site.indent));
    out.push_str(&src[site.end..]);
    Some(out)
}

/// The replacement text for one boot site, covering the whole consumed
/// statement — indentation and trailing newline included.
///
/// A non-empty roster expands to one `ck_start` statement per instance in
/// declaration order, each declared count flattened to that many statements
/// ([`Roster::started`]). An empty roster expands to nothing — see the module
/// docs on the opt-in law.
fn emit(roster: &Roster, arg: &str, indent: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for actor in roster.started() {
        // The path's HEAD segment is the module whose generated `ck_start`
        // free fn starts it — the same projection
        // `rewrite::try_rewrite_start` makes out of the turbofish pin.
        let module = actor.split("::").next().unwrap_or(actor);
        out.push_str(indent);
        let _ = writeln!(out, "{module}::ck_start({arg});");
    }
    out
}

/// One located boot site: the byte range to replace, the argument to thread
/// into every generated call, and the indentation to reproduce on each.
struct Site {
    start: usize,
    end: usize,
    arg: String,
    indent: String,
}

/// Locate the boot site: the byte range to replace, and the argument text to
/// thread into every generated call.
///
/// The range covers the whole **statement** — the call, its trailing `;`, and
/// the indentation before it — so an empty roster deletes a line rather than
/// leaving a stray `;` the parser would then reject.
fn find_site(src: &str, tree: &SyntaxNode) -> Option<Site> {
    let call = find_call(src, tree)?;
    let arg = arg_text(src, call)?;
    let call_start = call.span.start.to_usize();
    let start = line_start(src, call_start);
    Some(Site {
        start,
        end: statement_end(src, call.span.end.to_usize()),
        arg,
        indent: src[start..call_start].to_owned(),
    })
}

/// The first `Call` node whose callee path is [`BOOT_SITE`].
fn find_call<'a>(src: &str, node: &'a SyntaxNode) -> Option<&'a SyntaxNode> {
    if node.kind == SyntaxKind::CallExpr && callee_is_boot(src, node) {
        return Some(node);
    }
    node.children.iter().find_map(|child| match child {
        SyntaxChild::Node(inner) => find_call(src, inner),
        SyntaxChild::Token(_) => None,
    })
}

/// Whether `call`'s callee is the literal path `Program::boot`.
fn callee_is_boot(src: &str, call: &SyntaxNode) -> bool {
    let Some(SyntaxChild::Node(callee)) = call.children.first() else {
        return false;
    };
    if callee.kind != SyntaxKind::PathExpr {
        return false;
    }
    let span = callee.span;
    src[span.start.to_usize()..span.end.to_usize()].trim() == BOOT_SITE
}

/// The call's single argument, as written. The generated calls thread it
/// verbatim, so the site — not this pass — decides what the Supervisor's
/// registry base is spelled as.
fn arg_text(src: &str, call: &SyntaxNode) -> Option<String> {
    let arg = call.children.iter().skip(1).find_map(|c| match c {
        SyntaxChild::Node(n) if n.kind == SyntaxKind::ArgList => Some(n),
        _ => None,
    })?;
    let span = arg.span;
    let raw = src[span.start.to_usize()..span.end.to_usize()].trim();
    let inner = raw.strip_prefix('(')?.strip_suffix(')')?.trim();
    (!inner.is_empty()).then(|| inner.to_owned())
}

/// The start of the line `pos` sits on — the indentation this pass consumes so
/// a deleted statement leaves no trailing blank run.
fn line_start(src: &str, pos: usize) -> usize {
    src[..pos].rfind('\n').map_or(0, |i| i + 1)
}

/// One past the statement's terminator: the `;` after `pos` (and the newline
/// after that), or `pos` itself if the site is not statement-shaped.
fn statement_end(src: &str, pos: usize) -> usize {
    let rest = &src[pos..];
    let Some(semi) = rest.find(';') else {
        return pos;
    };
    if !rest[..semi].trim().is_empty() {
        return pos; // something else sits between — not this statement's `;`.
    }
    let after = pos + semi + 1;
    match src[after..].find('\n') {
        Some(nl) if src[after..after + nl].trim().is_empty() => after + nl + 1,
        _ => after,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    fn page(body: &str) -> String {
        format!("mod Bootstrap\n\nfn main() -> Unit {{\n  let sup: Int = 1;\n{body}}}\n")
    }

    fn expand_page(body: &str, roster: &Roster) -> Option<String> {
        let src = page(body);
        let file = FileId(0);
        let tree = parse(file, lex(file, &src)).tree;
        expand(&src, &tree, roster)
    }

    fn roster(rows: &[(&str, u32)]) -> Roster {
        let src = format!(
            "mod Program\nconst instances: List<Tuple<TypeRef, Int>> = [{}];\n",
            rows.iter()
                .map(|(a, n)| format!("(| {a}, {n} |)"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let file = FileId(0);
        let tree = parse(file, lex(file, &src)).tree;
        crate::program::extract(&tree, &src)
    }

    #[test]
    fn a_page_without_the_site_is_untouched() {
        assert_eq!(
            expand_page("  Meta::despawned(1, 0);\n", &roster(&[])),
            None
        );
    }

    #[test]
    fn an_empty_roster_deletes_the_whole_statement() {
        let out = expand_page("  Program::boot(sup);\n", &roster(&[])).expect("site found");
        assert_eq!(
            out,
            page(""),
            "the line vanishes, indentation and `;` with it"
        );
    }

    #[test]
    fn a_declared_roster_expands_to_one_ck_start_per_instance() {
        let out = expand_page(
            "  Program::boot(sup);\n",
            &roster(&[("W::W", 2), ("L::L", 1)]),
        )
        .unwrap();
        assert_eq!(
            out,
            page("  W::ck_start(sup);\n  W::ck_start(sup);\n  L::ck_start(sup);\n"),
            "one statement per instance, on the site's own indentation"
        );
    }

    #[test]
    fn the_written_argument_is_threaded_verbatim() {
        let out = expand_page("  Program::boot(sup.id);\n", &roster(&[("W::W", 1)])).unwrap();
        assert!(out.contains("W::ck_start(sup.id);"), "got: {out}");
    }

    #[test]
    fn the_module_head_of_the_path_names_the_ck_start() {
        // `Deep::Nested::Actor` starts through `Deep::ck_start` — the same
        // head-segment projection the turbofish rewrite makes.
        let out = expand_page("  Program::boot(c);\n", &roster(&[("Deep::Nested", 1)])).unwrap();
        assert!(out.contains("Deep::ck_start(c);"), "got: {out}");
    }

    #[test]
    fn the_expansion_reparses() {
        let out = expand_page(
            "  Program::boot(sup);\n",
            &roster(&[("W::W", 2), ("L::L", 1)]),
        )
        .unwrap();
        let file = FileId(0);
        let parsed = parse(file, lex(file, &out));
        assert!(
            parsed.diagnostics.is_empty(),
            "generated page must parse: {:?}",
            parsed.diagnostics
        );
    }

    #[test]
    fn the_deletion_reparses() {
        let out = expand_page("  Program::boot(sup);\n", &roster(&[])).unwrap();
        let file = FileId(0);
        let parsed = parse(file, lex(file, &out));
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    }
}
