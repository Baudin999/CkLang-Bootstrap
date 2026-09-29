//! The instance manifest — `Program.ck`, parsed as CkLang (owner rulings #33 /
//! #34, 2026-08-13: "Program.ck is the root of our DI and our configuration").
//!
//! `project.ck` names the project; `config.{env}.ck` picks a provider;
//! `Program.ck` declares **how many instances of each actor the program may
//! run**. All three are CkLang data read shallowly by the loader, never modules
//! in the closure — configuration is the language, not a second config format
//! (`docs/modules.md`, `ck_driver::config`).
//!
//! ```text
//! mod Program
//!
//! const instances: List<Tuple<TypeRef, Int>> = [
//!   (| Worker::Worker, 2 |),
//!   (| Logger::Logger, 1 |)
//! ];
//! ```
//!
//! # Why this form
//!
//! Nothing here is new surface. The pieces are all already spelled:
//!
//! - a **named `const`** read out of a manifest module is the `project.ck`
//!   precedent this file's sibling [`crate::manifest`] already implements;
//! - the **tuple literal** `(| a, b |)` is one of the three locked tuple forms
//!   (`CLAUDE.md` §4, `docs/values.md`) and is written throughout the stdlib
//!   (`List.ck:181`, `Bytes.ck:54`);
//! - **`TypeRef`** — "a const-only value denoting a type" — is the owner-ruled
//!   D6 admission (`questions.md` #1, RULED yes 2026-08-13; `plan_grammar.md`
//!   :622,628,832-833). A const-only instance table is exactly the position D6
//!   admits it for.
//!
//! The actor is named by a **path**, never a string. A string would force the
//! compiler to match a declared name against a resolved type — the name-probe
//! shape `CLAUDE.md` §2 names as a stop tell. A path is what every other
//! actor-naming site writes (`Spawn::spawn::<Main::Main>`, the turbofish as the
//! universal pin), so the roster reads the same way the boot it drives does.
//!
//! # The extraction is shallow, and deliberately so
//!
//! Like [`crate::manifest`], this does not evaluate the file. It takes the
//! `instances` constant's **initializer** ([`ConstDecl::value`]) — never the
//! whole declaration, because the annotation `List<Tuple<TypeRef, Int>>` does
//! carry `Ident` tokens and would otherwise be read as data — and reads one
//! row per `TupleExpr` under it: the `Ident`/`::` run is the actor's path, the
//! `IntLit` is its instance count.

use std::path::Path;

use ck_diag::Diagnostic;
use ck_lex::{SyntaxKind, Token};
use ck_span::Span;
use ck_syntax::{DeclHead, SyntaxChild, SyntaxNode, child_nodes};

use crate::FileSystem;
use crate::loader::{Ctx, LoadedKind};

/// The instance manifest's filename. One name, in one place: the loader reads
/// it and `loader::discovery` excludes it from the module closure by it.
pub(crate) const FILE: &str = "Program.ck";

/// The constant the roster is read from. One name, in one place.
const INSTANCES: &str = "instances";

/// One declared instance line: `(| Worker::Worker, 2 |)`.
///
/// `actor` is the path **as written** — resolution is the consumer's job, not
/// the loader's. `count` is how many instances of it the program may run;
/// `count_span` anchors the refusal at the number the author wrote, exactly as
/// [`crate::manifest::Manifest::tick_interval`] anchors **E0605**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instance {
    pub actor: String,
    pub count: u32,
    pub actor_span: Span,
    pub count_span: Span,
}

/// A parsed `Program.ck` — the program's declared instance roster.
///
/// **Empty is the opt-in boundary** (owner ruling #34): a program that declares
/// no instances has no boot phase and is byte-identical to one with no
/// `Program.ck` at all. Absence and emptiness are therefore the same state on
/// purpose, and this type carries no `present` flag to tell them apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Roster {
    pub instances: Vec<Instance>,
}

impl Roster {
    /// Whether the program declares any instance at all — the one question the
    /// boot expansion asks (`crate::desugar::boot`).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }

    /// Every declared instance, flattened to one entry per *instance* rather
    /// than one per declared line: `(| W::W, 2 |)` yields the path twice.
    ///
    /// This is the boot's own order and the footprint's own count — the two
    /// consumers that must never disagree about how many regions exist
    /// (`plan_determinism.md` §6: if an actor CAN start, its memory already
    /// exists).
    pub fn started(&self) -> impl Iterator<Item = &str> {
        self.instances
            .iter()
            .flat_map(|i| std::iter::repeat_n(i.actor.as_str(), i.count as usize))
    }

    /// The **compile-time instance id** each declared start receives, in boot
    /// order — the key provider DI binds through (owner ruling #38).
    ///
    /// Roster position is the right id *because it derives from the program's
    /// own text*: [`started`](Self::started) is the boot's own order, boot
    /// starts in that order, and the Supervisor's mint counter only ever grows
    /// and never recycles (`Supervisor.ck`). So the mapping is fixed before the
    /// program runs, which is what makes the #37(b) lowering deterministic
    /// rather than a runtime search.
    ///
    /// `registered` answers "does this actor declare a receive set", which the
    /// caller knows and this module does not — the abstract-input shape
    /// `ck_effects` and `dispatch::resolve_ops` both use, and the reason no
    /// desugar knowledge has to reach the loader. It matters because **only a
    /// registered actor consumes an id**: a receive-less actor started below a
    /// supervisor is TRANSIENT (never registered, region freed at `spawn`'s
    /// end, id 0 — `desugar::lifecycle`'s `ck_settle`), so it must not advance
    /// the counter or every id after it would be wrong by one.
    ///
    /// A transient start is still yielded, carrying `None`: dropping it would
    /// lose the boot-order correspondence a caller checking "which start is
    /// this" depends on, and `None` is the honest id for a row that never
    /// enters the registry.
    pub fn instance_ids(&self, registered: impl Fn(&str) -> bool) -> Vec<(&str, Option<u32>)> {
        let mut next = 0u32;
        self.started()
            .map(|actor| {
                if registered(actor) {
                    next += 1;
                    (actor, Some(next))
                } else {
                    (actor, None)
                }
            })
            .collect()
    }

    /// The compile-time id of `actor`'s instance, when the roster declares
    /// EXACTLY ONE registered instance of it.
    ///
    /// `None` for zero or for more than one — the refusal the E0504/E0505
    /// family reports for an effect bound to that provider (owner ruling #31:
    /// one effect, one provider, one instance). Returning `None` for both
    /// directions keeps this function a lookup; WHICH of them it was is
    /// [`instance_binding`](Self::instance_binding)'s answer, and the
    /// diagnostic's raw material.
    pub fn sole_instance_id(&self, actor: &str, registered: impl Fn(&str) -> bool) -> Option<u32> {
        match self.instance_binding(actor, registered) {
            InstanceBinding::Bound(id) => Some(id),
            _ => None,
        }
    }

    /// WHICH of the four states `actor`'s roster declaration is in — the honest
    /// inspection [`sole_instance_id`](Self::sole_instance_id) collapses to
    /// `Option`.
    ///
    /// Commit 1 left this to "the diagnostic's job"; this is that job's lookup,
    /// living here rather than being re-derived from `instance_ids` at each
    /// diagnostic site, so there is exactly one place that knows what a roster
    /// row means.
    pub fn instance_binding(
        &self,
        actor: &str,
        registered: impl Fn(&str) -> bool,
    ) -> InstanceBinding {
        let ids = self.instance_ids(registered);
        let mine: Vec<Option<u32>> = ids
            .iter()
            .filter(|(name, _)| *name == actor)
            .map(|(_, id)| *id)
            .collect();
        match mine.as_slice() {
            [] => InstanceBinding::Undeclared,
            // Exactly one declared start. Its id is the binding — or, when that
            // start is transient (receive-less), no binding at all: it holds no
            // state to provide from and never enters the registry, so
            // `must_base` on its row would raise `Registry::Gone`.
            [Some(id)] => InstanceBinding::Bound(*id),
            [None] => InstanceBinding::Transient,
            many => InstanceBinding::Many(many.len()),
        }
    }
}

/// What the roster says about one actor's instances — the four states a
/// provider binding can be in (owner ruling #31: "one effect, one provider,
/// one instance"), each with its own fix and therefore its own diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceBinding {
    /// Exactly one declared start, and it registers: its compile-time id.
    Bound(u32),
    /// The roster declares no instance of this actor at all.
    Undeclared,
    /// Exactly one declared start, but the actor declares no `receive` — it is
    /// TRANSIENT (never registered, region freed at `spawn`'s end), so it holds
    /// no state to provide from.
    Transient,
    /// More than one declared start: a tie the config cannot break.
    Many(usize),
}

/// Read the `instances` roster out of a parsed `Program.ck` tree.
///
/// Unknown constants and any other declaration are ignored — forward-compatible
/// exactly as [`crate::manifest::extract`] is, so a later schema may add fields
/// without breaking older readers.
pub(crate) fn extract(tree: &SyntaxNode, src: &str) -> Roster {
    let mut roster = Roster::default();
    for node in child_nodes(tree) {
        let Some(DeclHead::Const(decl)) = DeclHead::from_node(node) else {
            continue;
        };
        if decl.name().is_none_or(|n| n.text(src) != INSTANCES) {
            continue;
        }
        let Some(value) = decl.value() else { continue };
        collect_rows(value, src, &mut roster.instances);
    }
    roster
}

/// One [`Instance`] per `TupleExpr` under the initializer, in source order.
fn collect_rows(node: &SyntaxNode, src: &str, out: &mut Vec<Instance>) {
    if node.kind == SyntaxKind::TupleExpr {
        if let Some(row) = read_row(node, src) {
            out.push(row);
        }
        return; // a row is a leaf: never recurse into one and re-read its parts.
    }
    for child in &node.children {
        if let SyntaxChild::Node(inner) = child {
            collect_rows(inner, src, out);
        }
    }
}

/// Read one `(| Path::To::Actor, N |)` row.
///
/// The `Ident`/`::` run before the number is the path; the first `IntLit` is
/// the count. A row missing either half is not a row — it is dropped here and
/// the parser's own diagnostic is the report, the same tolerance
/// [`crate::manifest`] applies to a malformed manifest constant.
fn read_row(node: &SyntaxNode, src: &str) -> Option<Instance> {
    let mut segments: Vec<&str> = Vec::new();
    let mut actor_span: Option<Span> = None;
    let mut tokens = Vec::new();
    flatten(node, &mut tokens);
    for tok in tokens {
        match tok.kind {
            SyntaxKind::Ident => {
                segments.push(&src[tok.span.start.to_usize()..tok.span.end.to_usize()]);
                actor_span = Some(match actor_span {
                    None => tok.span,
                    Some(s) => Span::new(s.file, s.start, tok.span.end),
                });
            }
            SyntaxKind::IntLit if !segments.is_empty() => {
                let raw = &src[tok.span.start.to_usize()..tok.span.end.to_usize()];
                let count = raw.replace('_', "").parse::<u32>().ok()?;
                return Some(Instance {
                    actor: segments.join("::"),
                    count,
                    actor_span: actor_span?,
                    count_span: tok.span,
                });
            }
            _ => {}
        }
    }
    None
}

/// Every token under `node`, in source order.
fn flatten(node: &SyntaxNode, out: &mut Vec<Token>) {
    for child in &node.children {
        match child {
            SyntaxChild::Token(tok) => out.push(*tok),
            SyntaxChild::Node(inner) => flatten(inner, out),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    fn roster_of(src: &str) -> Roster {
        let file = FileId(0);
        let tree = parse(file, lex(file, src)).tree;
        extract(&tree, src)
    }

    const HEAD: &str = "mod Program\n\n";

    #[test]
    fn reads_qualified_actor_paths_and_counts() {
        let r = roster_of(&format!(
            "{HEAD}const instances: List<Tuple<TypeRef, Int>> = [\n  \
             (| Worker::Worker, 2 |),\n  (| Logger::Logger, 1 |)\n];\n"
        ));
        let rows: Vec<(&str, u32)> = r
            .instances
            .iter()
            .map(|i| (i.actor.as_str(), i.count))
            .collect();
        assert_eq!(rows, [("Worker::Worker", 2), ("Logger::Logger", 1)]);
    }

    #[test]
    fn the_annotation_is_never_read_as_data() {
        // `List<Tuple<TypeRef, Int>>` carries four `Ident`s; reading the whole
        // `const` instead of its initializer would mine them as a row.
        let r = roster_of(&format!(
            "{HEAD}const instances: List<Tuple<TypeRef, Int>> = [(| A::B, 3 |)];\n"
        ));
        assert_eq!(r.instances.len(), 1);
        assert_eq!(r.instances[0].actor, "A::B");
    }

    #[test]
    fn an_empty_list_declares_no_instances() {
        let r = roster_of(&format!(
            "{HEAD}const instances: List<Tuple<TypeRef, Int>> = [];\n"
        ));
        assert!(r.is_empty(), "an empty roster is the opt-in boundary");
    }

    #[test]
    fn other_constants_are_ignored() {
        let r = roster_of(&format!("{HEAD}const name: String = \"p\";\n"));
        assert!(r.is_empty());
    }

    #[test]
    fn started_flattens_a_count_into_one_entry_per_instance() {
        let r = roster_of(&format!(
            "{HEAD}const instances: List<Tuple<TypeRef, Int>> = [(| W::W, 3 |), (| L::L, 1 |)];\n"
        ));
        let started: Vec<&str> = r.started().collect();
        assert_eq!(started, ["W::W", "W::W", "W::W", "L::L"]);
    }

    #[test]
    fn the_count_span_covers_the_number_the_author_wrote() {
        // The E0606 anchor must be the count, not the whole row.
        let src = format!("{HEAD}const instances: List<Tuple<TypeRef, Int>> = [(| W::W, 0 |)];\n");
        let r = roster_of(&src);
        let s = r.instances[0].count_span;
        assert_eq!(&src[s.start.to_usize()..s.end.to_usize()], "0");
    }

    #[test]
    fn the_actor_span_covers_the_whole_path() {
        let src = format!("{HEAD}const instances: List<Tuple<TypeRef, Int>> = [(| W::W, 1 |)];\n");
        let r = roster_of(&src);
        let s = r.instances[0].actor_span;
        assert_eq!(&src[s.start.to_usize()..s.end.to_usize()], "W::W");
    }
}

#[cfg(test)]
mod instance_id_tests {
    //! The compile-time instance id (owner ruling #38) — roster position as the
    //! DI key, and the transient rule that makes it correct.

    use super::*;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    fn roster_of(src: &str) -> Roster {
        let file = FileId(0);
        let tree = parse(file, lex(file, src)).tree;
        extract(&tree, src)
    }

    fn roster(rows: &str) -> Roster {
        roster_of(&format!(
            "mod Program\n\nconst instances: List<Tuple<TypeRef, Int>> = [\n{rows}\n];\n"
        ))
    }

    /// Everything registered: ids are 1..N in declaration order, which is boot
    /// order, which is mint order.
    #[test]
    fn ids_follow_declaration_order() {
        let r = roster("  (| A::A, 1 |),\n  (| B::B, 1 |),\n  (| C::C, 1 |)");
        assert_eq!(
            r.instance_ids(|_| true),
            vec![("A::A", Some(1)), ("B::B", Some(2)), ("C::C", Some(3))]
        );
    }

    /// A count > 1 is that many starts, each taking its own id — `started`'s
    /// flattening is the boot's own order.
    #[test]
    fn a_count_yields_one_id_per_instance() {
        let r = roster("  (| W::W, 3 |),\n  (| L::L, 1 |)");
        assert_eq!(
            r.instance_ids(|_| true),
            vec![
                ("W::W", Some(1)),
                ("W::W", Some(2)),
                ("W::W", Some(3)),
                ("L::L", Some(4))
            ]
        );
    }

    /// THE CORRECTNESS POINT: a receive-less actor is transient and never
    /// registers, so it must not consume an id — otherwise every id after it
    /// is off by one and DI resolves to the wrong instance.
    #[test]
    fn a_transient_start_does_not_consume_an_id() {
        let r = roster("  (| T::T, 1 |),\n  (| K::K, 1 |)");
        let ids = r.instance_ids(|a| a == "K::K");
        assert_eq!(ids, vec![("T::T", None), ("K::K", Some(1))]);
    }

    /// The boot-order correspondence survives: a transient row is still
    /// yielded, so a caller can say which start it is looking at.
    #[test]
    fn a_transient_start_is_still_reported() {
        let r = roster("  (| T::T, 2 |)");
        assert_eq!(
            r.instance_ids(|_| false),
            vec![("T::T", None), ("T::T", None)]
        );
    }

    /// The provider lookup: exactly one registered instance resolves.
    #[test]
    fn a_sole_registered_instance_resolves() {
        let r = roster("  (| A::A, 1 |),\n  (| P::P, 1 |)");
        assert_eq!(r.sole_instance_id("P::P", |_| true), Some(2));
    }

    /// Zero declared instances — nothing to bind to.
    #[test]
    fn an_undeclared_provider_has_no_instance() {
        let r = roster("  (| A::A, 1 |)");
        assert_eq!(r.sole_instance_id("P::P", |_| true), None);
    }

    /// More than one — a tie the config cannot break (E0504/E0505 family).
    #[test]
    fn more_than_one_instance_is_not_a_binding() {
        let r = roster("  (| P::P, 2 |)");
        assert_eq!(r.sole_instance_id("P::P", |_| true), None);
        let split = roster("  (| P::P, 1 |),\n  (| P::P, 1 |)");
        assert_eq!(split.sole_instance_id("P::P", |_| true), None);
    }

    /// A declared but RECEIVE-LESS provider is transient: it holds no state to
    /// provide from, and `must_base` on its unregistered row would raise
    /// `Registry::Gone`. Not a binding — the refusal belongs at check.
    #[test]
    fn a_transient_provider_is_not_a_binding() {
        let r = roster("  (| P::P, 1 |)");
        assert_eq!(r.sole_instance_id("P::P", |_| false), None);
    }

    /// An empty roster answers without panicking — the opt-in boundary.
    #[test]
    fn an_empty_roster_binds_nothing() {
        let r = Roster::default();
        assert!(r.instance_ids(|_| true).is_empty());
        assert_eq!(r.sole_instance_id("P::P", |_| true), None);
    }

    /// THE REFUSAL TRIPLE (owner ruling #42's mapping): the three not-a-binding
    /// states are told apart HERE, once, rather than re-derived at each
    /// diagnostic site — zero declared, more than one, and sole-but-transient
    /// have nothing in common but the symptom.
    #[test]
    fn the_binding_states_are_distinguished() {
        let one = roster("  (| P::P, 1 |)");
        assert_eq!(
            one.instance_binding("P::P", |_| true),
            InstanceBinding::Bound(1)
        );
        assert_eq!(
            one.instance_binding("P::P", |_| false),
            InstanceBinding::Transient
        );
        assert_eq!(
            one.instance_binding("Q::Q", |_| true),
            InstanceBinding::Undeclared
        );
        let two = roster("  (| P::P, 2 |)");
        assert_eq!(
            two.instance_binding("P::P", |_| true),
            InstanceBinding::Many(2)
        );
        let split = roster("  (| P::P, 1 |),\n  (| A::A, 1 |),\n  (| P::P, 1 |)");
        assert_eq!(
            split.instance_binding("P::P", |_| true),
            InstanceBinding::Many(2)
        );
        assert_eq!(
            Roster::default().instance_binding("P::P", |_| true),
            InstanceBinding::Undeclared
        );
    }
}

/// Read and validate `<root>/Program.ck` — the entry project's instance
/// manifest (owner rulings #33/#34, 2026-08-13) — into [`Ctx::roster`].
///
/// A missing file yields an empty roster: declaring nothing and declaring no
/// file are the same state, which is exactly what makes the boot opt-in
/// (`crate::program::Roster`). The file is CkLang data, ingested as a
/// [`LoadedKind::Manifest`] so it never joins the linker's input — the same
/// standing a dependency's `project.ck` has, and the reason
/// [`discovery::is_module_source`](super::loader::discovery) excludes it.
pub(crate) fn read_roster(fs: &dyn FileSystem, root: &Path, ctx: &mut Ctx<'_>) {
    read_manifest_roster(fs, &root.join(crate::program::FILE), ctx);
}

/// Read the injected stdlib's OWN `Program.ck` into [`Ctx::roster`], AHEAD of
/// the app's own rows — the roster a TEST binary boots (owner rulings #41/#43).
///
/// A test binary is a program, so the actors its run needs are declared the way
/// every program declares them: `Program.ck`, in CkLang, read by the same
/// shallow extractor at the same one place. The stdlib's copy declares the
/// run's verdict aggregator, because the aggregator is the stdlib's and not the
/// app's — and reading it FIRST is what makes it roster position 1, booted
/// before anything the app under test declares can assert.
///
/// The stdlib is an ordinary unit here, not a special one: its `Program.ck` is
/// exactly the manifest it declares when the stdlib is compiled as its own app,
/// which is why `ckc check <stdlib>` sees the same roster this does.
///
/// It is read only when a test binary is being built. On the run path the
/// injected stdlib's manifest is never opened — `read_roster` reads the APP
/// root's — so every non-test program keeps the byte-identical binary ruling
/// #34's opt-in law promises.
pub(crate) fn read_test_roster(fs: &dyn FileSystem, stdlib: &Path, ctx: &mut Ctx<'_>) {
    ctx.tests = true;
    read_manifest_roster(fs, &stdlib.join(crate::program::FILE), ctx);
}

/// Ingest one `Program.ck`-shaped manifest at `path` and APPEND its rows to
/// [`Ctx::roster`].
///
/// A missing file yields no rows: declaring nothing and declaring no file are
/// the same state, which is exactly what makes the boot opt-in
/// (`crate::program::Roster`). The file is CkLang data, ingested as a
/// [`LoadedKind::Manifest`] so it never joins the linker's input — the same
/// standing a dependency's `project.ck` has, and the reason
/// [`discovery::is_module_source`](super::loader::discovery) excludes it.
fn read_manifest_roster(fs: &dyn FileSystem, path: &Path, ctx: &mut Ctx<'_>) {
    let Ok(src) = fs.read(path) else { return };
    let file = ctx.ingest(path.to_path_buf(), src, LoadedKind::Manifest);
    let stored = &ctx.files[file.0 as usize];
    let roster = crate::program::extract(&stored.tree, &stored.src);
    for instance in &roster.instances {
        if instance.count == 0 {
            ctx.diagnostics
                .push(instance_count_is_zero(&instance.actor, instance.count_span));
        }
    }
    ctx.roster.instances.extend(roster.instances);
}

/// **E0606** — a `Program.ck` instance line declaring a count of zero.
///
/// The roster's whole meaning is "this many instances of this actor may run, so
/// this much memory exists before anything starts" (`plan_determinism.md` §6).
/// A count of zero declares an actor that can never start while still naming it
/// as bootable — the two halves contradict, and a contradiction the compiler
/// can see is a compile error, never a line silently skipped. Declaring nothing
/// is spelled by writing no line.
fn instance_count_is_zero(actor: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0606",
        format!(
            "`{actor}` is declared with 0 instances — that is a contradiction, not a \
             declaration. A roster line means `this actor may run, so its memory already \
             exists before anything starts`; zero of them means it can never run, and an \
             actor that can never run is spelled by omitting the line. Declare 1 or more, or \
             delete the line"
        ),
        span,
    )
}
