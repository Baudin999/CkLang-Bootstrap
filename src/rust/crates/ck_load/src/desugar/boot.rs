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
//!   Worker::ck_start_at(sup.id, 0::usize);
//!   Worker::ck_start_at(sup.id, 0::usize);
//!   Logger::ck_start_at(sup.id, 0::usize);
//! ```
//!
//! One ordinary statement per instance, on the site's own indentation — not a
//! block expression, because the boot IS a sequence of starts and a block would
//! wrap it in a value position it never occupies.
//!
//! # Where the instance lives is not a runtime question (owner ruling #43)
//!
//! Each start above is `ck_start_at`, not `ck_start`, and the difference is the
//! whole slice: `ck_start` ACQUIRES a region and then initializes it;
//! `ck_start_at` is handed one. A declared instance's region is a FIELD of the
//! program plex ([`ck_lower::program_plex`]) — the roster is a record, the
//! instances are its fields, and a field's address is `Σ of the sizes of
//! everything declared before it`. So the second argument is a placeholder the
//! driver settles through the same span-keyed seat channel the message widths
//! and the roster-position ids already use (a **placement seat**), carrying the
//! instance's roster-position id (owner ruling #38) so the offset derives from
//! the one numbering and never a second one.
//!
//! A start whose row is TRANSIENT (a receive-less actor below a supervisor —
//! `Roster::instance_ids` yields `None` for it, because it never registers and
//! its region ends with its own `spawn`) has no field in the plex and keeps
//! today's `ck_start`, unchanged. Placement places the ROSTER's persistent
//! instances; it does not outlaw the rest.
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

/// The entry hand-off site — the second half of ruling #34's "entry is an
/// entry, not a topology class".
///
/// `Program::entry()` is written by the entry shell an app with its OWN
/// `fn main` boots through (`BootEntry.ck`). It expands to a plain call of that
/// `fn main`, so the app's entry becomes something the shell CALLS rather than
/// something that REPLACES the shell — which is what lets the boot run first
/// for this app shape too.
const ENTRY_SITE: &str = "Program::entry";

/// What the shell expansion knows: the declared roster, which roster paths
/// REGISTER when they start (and therefore hold a placed field —
/// `Roster::instance_ids`'s `registered` input, the closure-wide set the
/// loader assembles from every page's `registered_actors`), and the module
/// holding the app's own free `fn main` (`None` when the app declares none,
/// and in the stdlib-only closure, which has no app at all).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shell<'a> {
    pub roster: &'a Roster,
    pub registered: &'a [String],
    pub entry_module: Option<&'a str>,
}

/// One generated `0::usize` placement placeholder — a byte range into the
/// expanded shell page, plus WHICH declared instance it stands for.
///
/// The key is the instance's **roster-position id** (owner ruling #38), not a
/// fresh index: the offset the driver settles is Σ over the instances declared
/// before it, and deriving that from the id keeps one numbering for the DI
/// binding and the placement alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlexSeat {
    /// The placeholder's byte range in the expanded page.
    pub expr: (usize, usize),
    /// The instance's roster-position id (1-based, registered starts only).
    pub instance: u32,
}

/// Expand an entry shell's sites in `src`, returning the regenerated page — or
/// `None` if the page carries neither site, which is every page but a shell.
///
/// Both sites SELF-DELETE when they have nothing to say: an empty roster emits
/// no `ck_start`, and an absent `fn main` emits no hand-off. That is the opt-in
/// law as a property of the text, and it is why a page carrying a site still
/// compiles in a closure that supplies neither fact.
pub(crate) fn expand(
    src: &str,
    tree: &SyntaxNode,
    shell: Shell<'_>,
) -> Option<(String, Vec<PlexSeat>)> {
    let mut out: Option<String> = None;
    let mut plex_seats = Vec::new();
    // The ENTRY site is expanded FIRST and the BOOT site LAST, so the boot's
    // placement-placeholder ranges are final: the last mutation cannot be
    // shifted by a later one. (The two sites are independent, so the order is
    // free; the emitted page is the same either way.)
    for (name, emitter) in [
        (ENTRY_SITE, Emitter::Entry(shell.entry_module)),
        (BOOT_SITE, Emitter::Boot(shell.roster, shell.registered)),
    ] {
        let src = out.as_deref().unwrap_or(src);
        // Re-parse between sites: the first expansion moved every byte after
        // it, so the second site's span must come from the text it now sits in.
        let owned;
        let tree = if out.is_some() {
            owned = ck_parser::parse(tree.span.file, ck_lex::lex(tree.span.file, src)).tree;
            &owned
        } else {
            tree
        };
        let Some(site) = find_site(src, tree, name) else {
            continue;
        };
        let (chunk, seats) = emitter.emit(&site.arg, &site.indent);
        let mut next = String::with_capacity(src.len());
        next.push_str(&src[..site.start]);
        next.push_str(&chunk);
        next.push_str(&src[site.end..]);
        out = Some(next);
        plex_seats = seats
            .into_iter()
            .map(|s| PlexSeat {
                expr: (s.expr.0 + site.start, s.expr.1 + site.start),
                ..s
            })
            .collect();
    }
    out.map(|src| (src, plex_seats))
}

/// What one site expands to.
enum Emitter<'a> {
    /// The declared instances, one start statement each, against the closure's
    /// registered-actor set (which start is placed and which is transient).
    Boot(&'a Roster, &'a [String]),
    /// The app's own `fn main`, called by the shell.
    Entry(Option<&'a str>),
}

impl Emitter<'_> {
    /// The replacement text, plus any placement placeholders in it (byte
    /// ranges RELATIVE to the returned chunk; the caller rebases them).
    fn emit(&self, arg: &str, indent: &str) -> (String, Vec<PlexSeat>) {
        match self {
            Self::Boot(roster, registered) => emit(roster, registered, arg, indent),
            Self::Entry(None) => (String::new(), Vec::new()),
            Self::Entry(Some(module)) => (format!("{indent}{module}::main();\n"), Vec::new()),
        }
    }
}

/// The replacement text for one boot site, covering the whole consumed
/// statement — indentation and trailing newline included.
///
/// A non-empty roster expands to one start statement per instance in
/// declaration order, each declared count flattened to that many statements
/// ([`Roster::instance_ids`]). An empty roster expands to nothing — see the
/// module docs on the opt-in law.
///
/// A row that REGISTERS is PLACED (owner ruling #43): it starts through
/// `ck_start_at`, handed the address of its own field in the program plex as a
/// placement placeholder the driver settles. A TRANSIENT row (`None` — a
/// receive-less actor, whose region ends with its own `spawn`) has no field and
/// keeps `ck_start`.
fn emit(
    roster: &Roster,
    registered: &[String],
    arg: &str,
    indent: &str,
) -> (String, Vec<PlexSeat>) {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut seats = Vec::new();
    for (actor, instance) in roster.instance_ids(|a| registered.iter().any(|r| r == a)) {
        // The path's HEAD segment is the module whose generated start free fn
        // starts it — the same projection `rewrite::try_rewrite_start` makes
        // out of the turbofish pin.
        let module = actor.split("::").next().unwrap_or(actor);
        out.push_str(indent);
        let Some(instance) = instance else {
            let _ = writeln!(out, "{module}::ck_start({arg});");
            continue;
        };
        let _ = write!(out, "{module}::ck_start_at({arg}, ");
        let start = out.len();
        out.push_str(PLACEMENT_PLACEHOLDER);
        seats.push(PlexSeat {
            expr: (start, out.len()),
            instance,
        });
        out.push_str(");\n");
    }
    (out, seats)
}

/// The placement placeholder the driver settles — the same `0::usize` shape
/// every other seat in this channel writes, so the generated page is FE-clean
/// before settlement and the mark is the only thing that changes it.
const PLACEMENT_PLACEHOLDER: &str = "0::usize";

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
fn find_site(src: &str, tree: &SyntaxNode, name: &str) -> Option<Site> {
    let call = find_call(src, tree, name)?;
    let arg = arg_text(src, call).unwrap_or_default();
    let call_start = call.span.start.to_usize();
    let start = line_start(src, call_start);
    Some(Site {
        start,
        end: statement_end(src, call.span.end.to_usize()),
        arg,
        indent: src[start..call_start].to_owned(),
    })
}

/// The first `Call` node whose callee path is `name`.
fn find_call<'a>(src: &str, node: &'a SyntaxNode, name: &str) -> Option<&'a SyntaxNode> {
    if node.kind == SyntaxKind::CallExpr && callee_is(src, node, name) {
        return Some(node);
    }
    node.children.iter().find_map(|child| match child {
        SyntaxChild::Node(inner) => find_call(src, inner, name),
        SyntaxChild::Token(_) => None,
    })
}

/// Whether `call`'s callee is the literal path `name`.
fn callee_is(src: &str, call: &SyntaxNode, name: &str) -> bool {
    let Some(SyntaxChild::Node(callee)) = call.children.first() else {
        return false;
    };
    if callee.kind != SyntaxKind::PathExpr {
        return false;
    }
    let span = callee.span;
    src[span.start.to_usize()..span.end.to_usize()].trim() == name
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

    /// Every roster row registers — the ordinary placed shape.
    fn expand_page(body: &str, roster: &Roster) -> Option<String> {
        shell_page(body, roster, None).map(|(src, _)| src)
    }

    fn shell_page(
        body: &str,
        roster: &Roster,
        entry_module: Option<&str>,
    ) -> Option<(String, Vec<PlexSeat>)> {
        let registered: Vec<String> = roster.instances.iter().map(|i| i.actor.clone()).collect();
        expand_with(body, roster, &registered, entry_module)
    }

    fn expand_with(
        body: &str,
        roster: &Roster,
        registered: &[String],
        entry_module: Option<&str>,
    ) -> Option<(String, Vec<PlexSeat>)> {
        let src = page(body);
        let file = FileId(0);
        let tree = parse(file, lex(file, &src)).tree;
        expand(
            &src,
            &tree,
            Shell {
                roster,
                registered,
                entry_module,
            },
        )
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
    fn a_declared_roster_expands_to_one_placed_start_per_instance() {
        let out = expand_page(
            "  Program::boot(sup);\n",
            &roster(&[("W::W", 2), ("L::L", 1)]),
        )
        .unwrap();
        assert_eq!(
            out,
            page(
                "  W::ck_start_at(sup, 0::usize);\n  \
                 W::ck_start_at(sup, 0::usize);\n  \
                 L::ck_start_at(sup, 0::usize);\n"
            ),
            "one statement per instance, on the site's own indentation"
        );
    }

    /// THE PLACEMENT KEY (owner rulings #38/#43): one seat per placed start,
    /// keyed by the instance's roster-position id — the SAME numbering the DI
    /// binding uses, never a second one — and each range covers exactly the
    /// placeholder the driver settles.
    #[test]
    fn each_placed_start_carries_its_roster_position_id() {
        let (out, seats) = shell_page(
            "  Program::boot(sup);\n",
            &roster(&[("W::W", 2), ("L::L", 1)]),
            None,
        )
        .unwrap();
        assert_eq!(
            seats.iter().map(|s| s.instance).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        for seat in &seats {
            assert_eq!(&out[seat.expr.0..seat.expr.1], PLACEMENT_PLACEHOLDER);
        }
    }

    /// A TRANSIENT row (receive-less: it never registers, and its region ends
    /// with its own `spawn`) has no field in the plex and keeps the acquiring
    /// `ck_start` — placement places the roster's persistent instances, it does
    /// not outlaw the rest.
    #[test]
    fn a_transient_row_is_not_placed() {
        let r = roster(&[("T::T", 1), ("K::K", 1)]);
        let (out, seats) =
            expand_with("  Program::boot(sup);\n", &r, &["K::K".to_owned()], None).unwrap();
        assert_eq!(
            out,
            page("  T::ck_start(sup);\n  K::ck_start_at(sup, 0::usize);\n")
        );
        assert_eq!(seats.len(), 1);
        assert_eq!(seats[0].instance, 1, "the transient consumed no id");
    }

    #[test]
    fn the_written_argument_is_threaded_verbatim() {
        let out = expand_page("  Program::boot(sup.id);\n", &roster(&[("W::W", 1)])).unwrap();
        assert!(out.contains("W::ck_start_at(sup.id, "), "got: {out}");
    }

    #[test]
    fn the_module_head_of_the_path_names_the_start() {
        // `Deep::Nested::Actor` starts through `Deep::ck_start_at` — the same
        // head-segment projection the turbofish rewrite makes.
        let out = expand_page("  Program::boot(c);\n", &roster(&[("Deep::Nested", 1)])).unwrap();
        assert!(out.contains("Deep::ck_start_at(c, "), "got: {out}");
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
    fn the_entry_site_calls_the_apps_own_fn_main() {
        let (out, _) = shell_page("  Program::entry();\n", &roster(&[]), Some("Main")).unwrap();
        assert_eq!(out, page("  Main::main();\n"));
    }

    #[test]
    fn the_entry_site_deletes_itself_without_an_app_entry() {
        // The stdlib-only closure supplies no app, so the shell must still
        // compile with nothing to hand off to.
        let (out, _) = shell_page("  Program::entry();\n", &roster(&[]), None).unwrap();
        assert_eq!(out, page(""));
    }

    #[test]
    fn both_sites_expand_in_one_pass() {
        // Each expansion moves every byte after it, so the second site's span
        // has to be re-derived from the text the first produced.
        let (out, seats) = shell_page(
            "  Program::boot(sup.id);\n  Program::entry();\n",
            &roster(&[("W::W", 2)]),
            Some("App"),
        )
        .unwrap();
        assert_eq!(
            out,
            page(
                "  W::ck_start_at(sup.id, 0::usize);\n  \
                 W::ck_start_at(sup.id, 0::usize);\n  \
                 App::main();\n"
            )
        );
        // THE RANGE INVARIANT: the boot site is expanded LAST, so its seats
        // index the FINAL page — not a text some later splice has moved.
        for seat in &seats {
            assert_eq!(&out[seat.expr.0..seat.expr.1], PLACEMENT_PLACEHOLDER);
        }
    }

    #[test]
    fn a_shell_with_both_sites_and_neither_fact_empties_cleanly() {
        let (out, seats) = shell_page(
            "  Program::boot(sup.id);\n  Program::entry();\n",
            &roster(&[]),
            None,
        )
        .unwrap();
        assert_eq!(out, page(""), "both sites self-delete");
        assert!(seats.is_empty(), "nothing declared, nothing placed");
        let file = FileId(0);
        assert!(parse(file, lex(file, &out)).diagnostics.is_empty());
    }

    #[test]
    fn the_deletion_reparses() {
        let out = expand_page("  Program::boot(sup);\n", &roster(&[])).unwrap();
        let file = FileId(0);
        let parsed = parse(file, lex(file, &out));
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    }
}
