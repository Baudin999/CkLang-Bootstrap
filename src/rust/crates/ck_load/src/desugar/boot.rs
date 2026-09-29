//! The **entry-shell expansion** — `Bootstrap.ck` / `BootEntry.ck` become the
//! program they declare (owner rulings #34, 2026-08-13; #47, 2026-08-14).
//!
//! > Boot is neither a compiler-synthesised prologue (Rust magic) nor author
//! > `fn main` code (new syntax): it is the DECLARED semantics of `Program.ck`,
//! > executed by `Bootstrap.ck` — CkLang running CkLang.
//!
//! **The shell page IS the derivation text.** Nothing here is a compiler-known
//! topology: the pass reads three sites the shell WROTE, in the order it wrote
//! them, and the whole program's placement falls out of that order —
//!
//! ```text
//! let sup: ActorRef<Supervisor::Supervisor> = Actor::start::<Supervisor::Supervisor>();
//! Program::boot(sup.id);
//! Program::entry()
//! ```
//!
//! — the ROOT before the roster before the entry. So the root is plex field 0
//! and every declared instance follows it, by the one running Σ and by no
//! second rule (see [`ROOT_SITE`]).
//!
//! The boot site replaces itself with one `ck_start` per declared instance —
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
//! wrap it in a value position it never occupies. The ROOT start is the other
//! shape for the same reason: it sits in someone else's `let`, so it becomes an
//! expression and only the call is consumed.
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

use std::fmt::Write as _;

use ck_lex::SyntaxKind;
use ck_syntax::{SyntaxChild, SyntaxNode};

use crate::program::Roster;

/// The site this pass expands. A written call, never a module-name probe: the
/// page that declares the boot site is whichever page wrote this call.
const BOOT_SITE: &str = "Program::boot";

/// The ROOT START site — `Actor::start::<Mod::Ty>()`, the niladic doorway
/// (owner ruling #47, 2026-08-14).
///
/// A shell writes it on the line ABOVE [`BOOT_SITE`], and that is the whole
/// derivation: the program's own text starts the root before the roster, so the
/// root is the plex field declared before every declared one — roster position
/// **0**, the position the running Σ starts at. Nothing is added to
/// the roster and no surface is invented; the order is read off the page that
/// wrote both lines.
///
/// Scoped to the shell exactly as the other two sites are: this pass only runs
/// on a page carrying a `Program::` site, so a `test fn`'s own
/// `Actor::start::<Supervisor::Supervisor>()` is untouched — an ordinary
/// dynamic start, acquiring its own region, precisely as a `Spawn::spawn` does.
const ROOT_SITE: &str = "Actor::start";

/// The entry hand-off site — the second half of ruling #34's "entry is an
/// entry, not a topology class".
///
/// `Program::entry()` is written by the entry shell a program with an entry fn
/// boots through (`BootEntry.ck`), as the shell's tail. It expands to a call of
/// that fn, whose answer is the exit code, so the entry is something the shell
/// CALLS rather than something that REPLACES it, and the boot runs first.
const ENTRY_SITE: &str = "Program::entry";

/// What the shell expansion knows: the declared roster, which roster paths
/// REGISTER when they start (and therefore hold a placed field —
/// `Roster::instance_ids`'s `registered` input, the closure-wide set the
/// loader assembles from every page's `registered_actors`), and the program's
/// entry fn `(module, fn, answers Int)` (`None` when the app declares none, and in the
/// stdlib-only closure, which has no app at all).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shell<'a> {
    pub roster: &'a Roster,
    pub registered: &'a [String],
    pub entry: &'a Option<(String, String, bool)>,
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
    /// The instance's roster-position id (1-based, registered starts only) —
    /// or [`PlexSeat::ROOT`] for the root the shell starts before the roster.
    pub instance: u32,
}

impl PlexSeat {
    /// The ROOT's roster position: **0** — the position before every declared
    /// row, because the shell's own text starts the root before it calls
    /// [`BOOT_SITE`] (owner ruling #47). One numbering (owner ruling #38),
    /// extended at its own beginning rather than duplicated.
    pub const ROOT: u32 = 0;
}

/// What one shell page's expansion produced.
#[derive(Debug)]
pub(crate) struct Expanded {
    /// The regenerated page.
    pub src: String,
    /// Every placement placeholder in it — the root's (roster position 0) and
    /// one per declared start.
    pub plex_seats: Vec<PlexSeat>,
    /// The root actor this shell's own text starts, when it was placed —
    /// `Supervisor::Supervisor` as the page spells it in its turbofish. The
    /// driver needs the path to fold the root's own Σ, and reading it off the
    /// written pin is what keeps this a fact of the program's text rather than
    /// a name the compiler knows.
    pub root: Option<String>,
}

/// Whether `src` is an entry SHELL — a page that WROTE one of this pass's
/// sites.
///
/// It is the question [`expand`] asks, answered off the same CALLS; a comment
/// naming a site is not one (it made a page a shell, and lost its entry).
/// Callers use it to tell a shell's own `fn main` (the boot's) from the APP's
/// entry, which are indistinguishable by declaration kind.
#[must_use]
pub(crate) fn is_shell(src: &str, tree: &SyntaxNode) -> bool {
    [BOOT_SITE, ENTRY_SITE]
        .into_iter()
        .any(|site| find_call(src, tree, site).is_some())
}

/// Expand an entry shell's sites in `src`, returning the regenerated page — or
/// `None` if the page carries none of them, which is every page but a shell.
///
/// Every site says nothing when it has nothing to say: an empty roster emits no
/// `ck_start` and places no root, and an absent entry fn answers 0.
/// That is the opt-in law as a property of the text, and it is why a page
/// carrying a site still compiles in a closure that supplies neither fact.
pub(crate) fn expand(src: &str, tree: &SyntaxNode, shell: Shell<'_>) -> Option<Expanded> {
    let mut out: Option<String> = None;
    let mut plex_seats = Vec::new();
    let mut root = None;
    // The sites are expanded in ASCENDING SOURCE ORDER — root start, boot,
    // entry — which is what makes every recorded placeholder range FINAL: an
    // expansion moves only the bytes AFTER it, so a range already written down
    // sits before every mutation still to come.
    for (name, emitter) in [
        (ROOT_SITE, Emitter::Root(!shell.roster.is_empty())),
        (BOOT_SITE, Emitter::Boot(shell.roster, shell.registered)),
        (ENTRY_SITE, Emitter::Entry(shell.entry)),
    ] {
        let src = out.as_deref().unwrap_or(src);
        // Re-parse between sites: an earlier expansion moved every byte after
        // it, so the next site's span must come from the text it now sits in.
        let owned;
        let tree = if out.is_some() {
            owned = ck_parser::parse(tree.span.file, ck_lex::lex(tree.span.file, src)).tree;
            &owned
        } else {
            tree
        };
        let Some(site) = emitter.site(src, tree, name) else {
            continue;
        };
        let (chunk, seats, actor) = emitter.emit(&site.arg, &site.indent);
        let mut next = String::with_capacity(src.len());
        next.push_str(&src[..site.start]);
        next.push_str(&chunk);
        next.push_str(&src[site.end..]);
        out = Some(next);
        root = root.or(actor);
        plex_seats.extend(seats.into_iter().map(|s| PlexSeat {
            expr: (s.expr.0 + site.start, s.expr.1 + site.start),
            ..s
        }));
    }
    out.map(|src| Expanded {
        src,
        plex_seats,
        root,
    })
}

/// What one site expands to.
enum Emitter<'a> {
    /// The shell's own root start, PLACED at roster position 0 when the program
    /// declares a plex at all (the flag) — see [`ROOT_SITE`].
    Root(bool),
    /// The declared instances, one start statement each, against the closure's
    /// registered-actor set (which start is placed and which is transient).
    Boot(&'a Roster, &'a [String]),
    /// The entry fn, `(module, fn, answers Int)`: the shell's tail, its exit code.
    Entry(&'a Option<(String, String, bool)>),
}

impl Emitter<'_> {
    /// Locate this site, and say what to consume of it. A `Program::` site is a
    /// whole STATEMENT — indentation and `;` included — so an empty expansion
    /// deletes the line rather than leaving a stray `;` the parser would then
    /// reject. The ROOT start is an EXPRESSION in someone else's `let`, so only
    /// the call is replaced, and its own turbofish pin is the argument.
    fn site(&self, src: &str, tree: &SyntaxNode, name: &str) -> Option<Site> {
        let (call, pin) = find_call(src, tree, name)?;
        let (start, end) = (call.span.start.to_usize(), call.span.end.to_usize());
        if let Self::Root(placed) = self {
            let arg = pin.filter(|_| *placed)?;
            return Some(Site {
                start,
                end,
                arg: arg.to_owned(),
                indent: String::new(),
            });
        }
        let line = line_start(src, start);
        Some(Site {
            start: line,
            end: statement_end(src, end),
            arg: arg_text(src, call).unwrap_or_default(),
            indent: src[line..start].to_owned(),
        })
    }

    /// The replacement text, any placement placeholders in it (byte ranges
    /// RELATIVE to the returned chunk; the caller rebases them), and the root
    /// actor path when this site placed one.
    fn emit(&self, arg: &str, indent: &str) -> (String, Vec<PlexSeat>, Option<String>) {
        match self {
            Self::Root(_) => emit_root(arg),
            Self::Boot(roster, registered) => {
                let (src, seats) = emit(roster, registered, arg, indent);
                (src, seats, None)
            }
            Self::Entry(Some((m, f, true))) => (format!("{indent}{m}::{f}()"), Vec::new(), None),
            Self::Entry(Some((m, f, _))) => (format!("{indent}{{ {m}::{f}(); 0 }}"), vec![], None),
            Self::Entry(None) => (format!("{indent}0"), Vec::new(), None),
        }
    }
}

/// Expand the shell's root start into the PLACED start of roster position 0:
///
/// ```text
/// { let ckrg = Supervisor::ck_region(); let ckid = Supervisor::ck_start_at(0::usize, ckrg);
///   Actor::ActorRef::<Supervisor::Supervisor> { id: ckid } }
/// ```
///
/// `rewrite::try_rewrite_start`'s shape with two words changed: the supervisor
/// threaded (nothing — this IS the root) and the region started over. Every
/// word comes out of `arg`, the pin the page wrote: its HEAD segment names the
/// module whose lifecycle fns live, and the pin re-appears on the `ActorRef`
/// literal (`ActorRef<T>` is phantom in `T` — an unpinned literal is E0706).
///
/// # The region placeholder is the ACQUISITION, not a zero
///
/// The seat sits on `Mod::ck_region()` — the acquiring half of the start, split
/// off for exactly this (`super::lifecycle`). Settled, it lowers to the root's
/// field; UN-settled it stays the call it is written as and the root acquires
/// its own region, exactly as before placement existed. That fail-safe is
/// load-bearing here in a way it is not for a declared row: a roster line has a
/// `instances` span for **E0761** to point at, and the root has none — it is
/// named by a stdlib shell, so an unbounded root is a compiler fault with no
/// author line to report, and degrading to the acquisition beats a zero address.
fn emit_root(arg: &str) -> (String, Vec<PlexSeat>, Option<String>) {
    let inner = arg.trim();
    let Some(module) = inner
        .split("::")
        .next()
        .map(str::trim)
        .filter(|m| !m.is_empty())
    else {
        return (String::new(), Vec::new(), None);
    };
    let mut out = String::from("{ let ckrg = ");
    let start = out.len();
    let _ = write!(out, "{module}::ck_region()");
    let seat = PlexSeat {
        expr: (start, out.len()),
        instance: PlexSeat::ROOT,
    };
    let _ = write!(
        out,
        "; let ckid = {module}::ck_start_at(0::usize, ckrg); \
         Actor::ActorRef::<{inner}> {{ id: ckid }} }}"
    );
    (out, vec![seat], Some(inner.to_owned()))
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

/// The first `Call` node whose callee path is `name` — bare (`Program::boot`)
/// or turbofished (`Actor::start::<Mod::Ty>`), with the pin when there is one.
///
/// The pin travels WITH the site because it is the site's own argument: a
/// `Program::` call threads what it was written with, and the root start
/// threads what it was pinned at.
fn find_call<'a>(
    src: &'a str,
    node: &'a SyntaxNode,
    name: &str,
) -> Option<(&'a SyntaxNode, Option<&'a str>)> {
    if node.kind == SyntaxKind::CallExpr
        && let Some(SyntaxChild::Node(callee)) = node.children.first()
        && callee.kind == SyntaxKind::PathExpr
    {
        let text = src[callee.span.start.to_usize()..callee.span.end.to_usize()].trim();
        match text.split_once("::<") {
            None if text == name => return Some((node, None)),
            Some((head, pin)) if head.trim() == name => {
                return Some((node, pin.split('>').next().map(str::trim)));
            }
            _ => {}
        }
    }
    node.children.iter().find_map(|child| match child {
        SyntaxChild::Node(inner) => find_call(src, inner, name),
        SyntaxChild::Token(_) => None,
    })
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
        with_root(body, "let sup: Int = 1;")
    }

    /// A shell page: its first line binds the Supervisor, then the body.
    fn with_root(body: &str, first: &str) -> String {
        format!("mod Bootstrap\n\nfn main() -> Unit {{\n  {first}\n{body}}}\n")
    }

    /// Every roster row registers — the ordinary placed shape.
    fn expand_page(body: &str, roster: &Roster) -> Option<String> {
        shell_page(body, roster, None).map(|(src, _)| src)
    }

    fn shell_page(
        body: &str,
        roster: &Roster,
        entry: Option<(&str, &str, bool)>,
    ) -> Option<(String, Vec<PlexSeat>)> {
        let registered: Vec<String> = roster.instances.iter().map(|i| i.actor.clone()).collect();
        expand_src(&page(body), roster, &registered, entry).map(|e| (e.src, e.plex_seats))
    }

    fn expand_src(
        src: &str,
        roster: &Roster,
        registered: &[String],
        entry: Option<(&str, &str, bool)>,
    ) -> Option<Expanded> {
        let file = FileId(0);
        let tree = parse(file, lex(file, src)).tree;
        expand(
            src,
            &tree,
            Shell {
                roster,
                registered,
                entry: &entry.map(|(m, f, int)| (m.to_owned(), f.to_owned(), int)),
            },
        )
    }

    fn roster(rows: &[(&str, u32)]) -> Roster {
        let src = format!(
            "mod Project\nconfig {{\n  instances: [{}],\n}}\n",
            rows.iter()
                .map(|(a, n)| format!("(| {a}, {n} |)"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let file = FileId(0);
        let tree = parse(file, lex(file, &src)).tree;
        crate::program::extract(&tree, &src).expect("the key is written")
    }

    /// A shell page as the stdlib writes one: the root start, then the boot.
    fn expand_shell(body: &str, roster: &Roster) -> Expanded {
        let src = with_root(
            body,
            "let sup: ActorRef<Supervisor::Supervisor> = \
             Actor::start::<Supervisor::Supervisor>();",
        );
        let registered: Vec<String> = roster.instances.iter().map(|i| i.actor.clone()).collect();
        expand_src(&src, roster, &registered, None).expect("shell page")
    }

    /// THE ROOT IS PLACED AT POSITION 0 (owner ruling #47). The shell's own text
    /// starts the root before it boots the roster, so the root is the field
    /// declared before every declared one — and the placeholder the driver
    /// settles is the ACQUISITION, so an un-settled root still acquires.
    #[test]
    fn the_shells_root_start_is_placed_at_roster_position_zero() {
        let out = expand_shell("  Program::boot(sup.id);\n", &roster(&[("W::W", 1)]));
        assert!(
            out.src.contains(
                "{ let ckrg = Supervisor::ck_region(); \
                 let ckid = Supervisor::ck_start_at(0::usize, ckrg); \
                 Actor::ActorRef::<Supervisor::Supervisor> { id: ckid } }"
            ),
            "{}",
            out.src
        );
        assert_eq!(out.root.as_deref(), Some("Supervisor::Supervisor"));
        // ONE numbering, extended at its beginning (owner rulings #38/#47) —
        // and every recorded range is exact in the FINAL text, which is what
        // the ascending expansion order buys.
        assert_eq!(
            out.plex_seats
                .iter()
                .map(|s| s.instance)
                .collect::<Vec<_>>(),
            [PlexSeat::ROOT, 1]
        );
        for seat in &out.plex_seats {
            let text = &out.src[seat.expr.0..seat.expr.1];
            let want = if seat.instance == PlexSeat::ROOT {
                "Supervisor::ck_region()"
            } else {
                PLACEMENT_PLACEHOLDER
            };
            assert_eq!(text, want, "seat {seat:?}");
        }
        let file = FileId(0);
        assert!(parse(file, lex(file, &out.src)).diagnostics.is_empty());
    }

    /// THE OPT-IN LAW, unmoved (owner ruling #34): a program declaring no
    /// instance has no plex, so nothing is placed — the root included, and its
    /// start is left exactly as the shell wrote it.
    #[test]
    fn an_empty_roster_places_no_root() {
        let out = expand_shell("  Program::boot(sup.id);\n", &roster(&[]));
        assert!(
            out.src
                .contains("= Actor::start::<Supervisor::Supervisor>();"),
            "{}",
            out.src
        );
        assert!(out.root.is_none());
        assert!(out.plex_seats.is_empty());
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
        let k = ["K::K".to_owned()];
        let e = expand_src(&page("  Program::boot(sup);\n"), &r, &k, None).unwrap();
        let (out, seats) = (e.src, e.plex_seats);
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
    fn the_entry_site_answers_the_apps_own_exit_code() {
        let int = Some(("Main", "main", true));
        let (out, _) = shell_page("  Program::entry()\n", &roster(&[]), int).unwrap();
        assert_eq!(out, page("  Main::main()\n"));
        let unit = Some(("Main", "main", false));
        let (out, _) = shell_page("  Program::entry()\n", &roster(&[]), unit).unwrap();
        assert_eq!(out, page("  { Main::main(); 0 }\n"));
    }

    #[test]
    fn the_entry_site_answers_zero_without_an_app_entry() {
        // The stdlib-only closure supplies no app, so the shell must still
        // compile with nothing to hand off to.
        let (out, _) = shell_page("  Program::entry()\n", &roster(&[]), None).unwrap();
        assert_eq!(out, page("  0\n"));
    }

    #[test]
    fn both_sites_expand_in_one_pass() {
        // Each expansion moves every byte after it, so the second site's span
        // has to be re-derived from the text the first produced.
        let (out, seats) = shell_page(
            "  Program::boot(sup.id);\n  Program::entry()\n",
            &roster(&[("W::W", 2)]),
            Some(("App", "run", true)),
        )
        .unwrap();
        assert_eq!(
            out,
            page(
                "  W::ck_start_at(sup.id, 0::usize);\n  \
                 W::ck_start_at(sup.id, 0::usize);\n  \
                 App::run()\n"
            )
        );
        // THE RANGE INVARIANT: the boot site is expanded LAST, so its seats
        // index the FINAL page — not a text some later splice has moved.
        for seat in &seats {
            assert_eq!(&out[seat.expr.0..seat.expr.1], PLACEMENT_PLACEHOLDER);
        }
    }

    #[test]
    fn a_shell_with_both_sites_and_neither_fact_answers_zero() {
        let (out, seats) = shell_page(
            "  Program::boot(sup.id);\n  Program::entry()\n",
            &roster(&[]),
            None,
        )
        .unwrap();
        assert_eq!(out, page("  0\n"), "the boot self-deletes, the entry is 0");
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
