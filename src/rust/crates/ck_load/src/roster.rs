//! What the declared roster PROMISES, checked against the loaded closure.
//!
//! [`crate::program`] READS the `instances` key; this module checks what it read. Both
//! checks here need the whole closure — every page's `actor` set, every page's
//! spawn surfaces — so they run once, from [`crate::loader::finish`], rather
//! than at any single page's ingest.
//!
//! - **E0607** — a roster line must name an actor some page declares
//!   (unqualified, or absent from the closure).
//! - **E0762** — a roster line's actor must not ALSO be spawned dynamically.
//!
//! # E0762: the mix, and why it is refused rather than reported
//!
//! Placement (owner ruling #43) made a declared instance's region a FIELD of
//! the program plex, and the kill followed it: a PLACED actor's generated
//! `Actor::stop` deregisters and releases nothing, because the compiler placed
//! those bytes and they exist for the program's life
//! (`crate::desugar::kill`).
//!
//! That `stop` is generated ONCE PER ACTOR TYPE. So an actor that is both
//! rostered and dynamically spawned would hand its dynamic instances — whose
//! regions were ACQUIRED by `ck_start` — the placed kill that releases nothing.
//! The acquired region would outlive every reference to it: a leak, in a
//! language whose one law is that the whole footprint is provable before the
//! program runs.
//!
//! Owner ruling #48 (2026-08-14) refuses the mix at check: "a silent accept of
//! a shape whose semantics are known-wrong is the exact failure mode the doors
//! exist for, and refusal is the standing prior: wrong refusals cost a
//! re-present, wrong tolerances compound." A tracked debt was refused with it —
//! no program uses the shape, so a ledger entry would buy nothing and normalize
//! leak-shaped semantics.
//!
//! **TRAJECTORY — sizes S3 inherits this refusal.** It is a door around an
//! interim, not a law of the language: it exists only because SOME actors are
//! placed and the rest still acquire. When S3 places everything, there is no
//! acquiring path left to mix with — and S3 either RETIRES E0762 outright (the
//! placed kill becomes the only kill) or GENERALIZES it to whatever residual
//! two-kill shape survives. It must not linger as a zombie code.
//!
//! # How the mix is seen
//!
//! Both sides come from the program's own text. The roster side is the parsed
//! `instances` path. The spawn side is [`collect_spawn_sites`], which reads
//! each page's WRITTEN tree for the language's two dynamic spawn surfaces
//! ([`SPAWN_SURFACES`]) and takes the actor from the turbofish pin — the
//! universal pin, the same `<Mod::Ty>` the roster line spells and the same one
//! `crate::desugar::rewrite::try_rewrite_start` already reads to route a
//! child start. Nothing here matches a declared name against a resolved type
//! (the name-probe shape `CLAUDE.md` §2 names as a stop tell): the roster path
//! and the pinned path are two spellings the author wrote, compared to each
//! other.
//!
//! This is **not** the scan architecture rule R10 killed (that rule's banned
//! identifiers are spelled only in `ck_driver/tests/architecture/actors.rs`, so
//! they are not repeated here). The dead one read ONE `spawn` body and EMITTED
//! a drive into somebody else's page — page-local by construction, so it missed
//! a start written inside a `receive`, and a grandchild was never dispatched.
//! This one emits nothing, spans the whole closure, and its own gate is a start
//! inside a `receive` (`tests`).

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxNode, child_nodes};

use crate::loader::{LoadedFile, LoadedKind};
use crate::program::{Instance, Roster};

/// The language's DYNAMIC spawn surfaces — the two written calls that ACQUIRE a
/// region for a fresh instance.
///
/// A written call, never a module-name probe (the standing shape, stated at
/// `crate::desugar::boot`'s `BOOT_SITE`): the page that spawns is whichever
/// page wrote one of these calls. Both are pinned by turbofish, because
/// `ActorRef<T>` is phantom in `T` and nothing but the pin can say which actor
/// is being started.
///
/// - `Actor::start::<Mod::Ty>()` — the ROOT start (`Bootstrap.ck`,
///   `BootEntry.ck`) and, inside an actor body, the child start the §4/§5
///   rewrite turns into `Mod::ck_start(c.sup)`.
/// - `Spawn::spawn::<Mod::Ty>(h)` — the ONE spawn law (`Supervisor.ck`), the
///   same `Mod::ck_start` with the supervisor's ref unwrapped by the generated
///   `impl Spawn<Mod::Ty>`.
///
/// The DECLARED start is not here and never can be: the boot expansion writes
/// `Mod::ck_start_at`, which is handed a placed field rather than acquiring
/// anything (`crate::desugar::boot`).
const SPAWN_SURFACES: [&str; 2] = ["Actor::start", "Spawn::spawn"];

/// One dynamic spawn site, read off a page as the author WROTE it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnSite {
    /// The turbofish-pinned actor path, whitespace-normalized (`Mod::Ty`) — the
    /// same spelling a roster line uses, so the two compare directly.
    pub target: String,
    /// Which surface spawned it — one of [`SPAWN_SURFACES`], so the diagnostic
    /// can echo the call the author wrote rather than describe it.
    pub surface: &'static str,
    /// The call's span in the page's **written** text
    /// ([`LoadedFile::written_src`]), because that is the text the author can
    /// go and edit.
    pub span: Span,
}

/// Every dynamic spawn site in one page's WRITTEN tree.
///
/// Read at ingest, from the tree parsed from the author's own text, for one
/// reason: the §2a actor desugar REWRITES `Actor::start::<Mod::Ty>()` inside an
/// actor body into `Mod::ck_start(c.sup)`, so by the time a page's stored tree
/// exists the surface is gone and the surviving spans index into generated
/// text.
///
/// The walk is an explicit worklist, never native recursion — the same
/// discipline `SyntaxNode`'s own iterative `Drop` keeps, and for the same
/// reason: parse depth is the author's, not the compiler's.
pub(crate) fn collect_spawn_sites(src: &str, tree: &SyntaxNode) -> Vec<SpawnSite> {
    let mut out = Vec::new();
    let mut stack: Vec<&SyntaxNode> = vec![tree];
    while let Some(node) = stack.pop() {
        if node.kind == SyntaxKind::CallExpr
            && let Some(site) = spawn_site(src, node)
        {
            out.push(site);
        }
        for child in node.children.iter().rev() {
            if let SyntaxChild::Node(n) = child {
                stack.push(n);
            }
        }
    }
    // Source order — the walk pushes children in reverse so siblings pop in
    // order, but a `Vec` sort states the guarantee rather than relying on it.
    out.sort_by_key(|s| s.span.start);
    out
}

/// One `CallExpr` read as a dynamic spawn, or `None` if it is any other call.
///
/// The shape is exactly `crate::desugar::rewrite::try_rewrite_start`'s: the
/// callee is a `PathExpr`, its text splits at `::<`, the head is a spawn
/// surface, and the pin is the actor path.
fn spawn_site(src: &str, node: &SyntaxNode) -> Option<SpawnSite> {
    let callee = child_nodes(node).next()?;
    if callee.kind != SyntaxKind::PathExpr {
        return None;
    }
    let text = src.get(callee.span.start.to_usize()..callee.span.end.to_usize())?;
    let (head, pin) = text.split_once("::<")?;
    let surface = SPAWN_SURFACES.into_iter().find(|s| *s == head.trim())?;
    let target: String = pin.split('>').next()?.split_whitespace().collect();
    if target.is_empty() {
        return None;
    }
    Some(SpawnSite {
        target,
        surface,
        span: node.span,
    })
}

/// **E0607** + **E0762** — every closure-wide obligation a roster line carries.
///
/// One walk over the roster, because the two checks answer about the same line
/// and a line that fails the first has nothing to say to the second: an actor
/// no page declares cannot be placed, so it cannot mix.
pub(crate) fn check(roster: &Roster, files: &[LoadedFile]) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for instance in &roster.instances {
        let Some((module, actor)) = instance.actor.split_once("::") else {
            out.push(actor_unqualified(&instance.actor, instance.actor_span));
            continue;
        };
        let declared = |pick: fn(&LoadedFile) -> &Vec<String>| {
            files.iter().any(|f| {
                matches!(f.kind, LoadedKind::Module { is_header: false })
                    && f.module_name() == Some(module)
                    && pick(f).iter().any(|a| a == actor)
            })
        };
        if !declared(|f| &f.actors) {
            out.push(actor_absent(&instance.actor, instance.actor_span));
            continue;
        }
        // PLACED (#43) = declared here AND registering. A receive-less roster
        // row is TRANSIENT — it holds no field, keeps the acquiring start and
        // the releasing kill — so it does not mix and is not refused.
        if !declared(|f| &f.registered_actors) {
            continue;
        }
        if let Some(d) = mix(instance, files) {
            out.push(d);
        }
    }
    out
}

/// **E0762** for one roster line, or `None` if nothing spawns its actor.
///
/// The FIRST conflicting site in closure order is the one named — files are
/// held in `FileId` order and sites in source order, so the diagnostic is a
/// function of the program's text and not of a hash walk.
fn mix(instance: &Instance, files: &[LoadedFile]) -> Option<Diagnostic> {
    let (file, site) = files.iter().find_map(|f| {
        f.spawn_sites
            .iter()
            .find(|s| s.target == instance.actor)
            .map(|s| (f, s))
    })?;
    let module = file.module_name().unwrap_or("?");
    let (line, _) = ck_diag::line_col(&file.written_src, site.span.start.0);
    Some(rostered_and_spawned(instance, module, line, site))
}

/// **E0762** — a rostered actor type is also dynamically spawned.
///
/// The **PROOF family** code (owner ruling #15; E0760 the footprint door,
/// E0761 the unplaceable instance) because the fact is a proof fact: the
/// program's composed footprint is a maximum only while every instance's region
/// has exactly one origin. Mix the two origins and one actor type carries two
/// kills' worth of obligation with one kill emitted, so the acquired bytes are
/// unaccounted — CLAUDE.md §1's "a bound the compiler cannot discharge is a
/// compile ERROR", one level up from a single instance's Σ.
///
/// The body hands the author BOTH conflicting lines and BOTH lawful fixes (the
/// fix-line style ratified at #36): the roster line to delete, spelled as it
/// was written, and the spawn site to delete, named by its module and line.
/// Neither is "the" fix — which instance the program wants is the author's
/// call, and a diagnostic that picked one would be guessing.
///
/// Anchored at the ROSTER LINE, not at the spawn site: the roster line is the
/// app's own `instances` (the spawn may be the stdlib shell's), it is the line
/// that made the placement promise, and it is where E0607 and E0761 already
/// anchor — one position for every refusal a roster line earns.
///
/// **This code is an interim door and is scheduled to die** — see the module
/// header's TRAJECTORY note: sizes S3 retires or generalizes it once every
/// actor is placed.
fn rostered_and_spawned(
    instance: &Instance,
    module: &str,
    line: u32,
    site: &SpawnSite,
) -> Diagnostic {
    Diagnostic::error(
        "E0762",
        format!(
            "`{actor}` is declared in `instances` AND spawned dynamically, and an actor type \
             cannot be both. A declared instance's region is a FIELD of the program plex, so \
             this actor's `stop` deregisters and releases nothing (owner ruling #43) — and a \
             dynamically spawned instance takes that same `stop`, so the region its `spawn` \
             ACQUIRED is never released. Two lawful shapes, and this is neither.\n\n\
             The roster line, in `config`'s `instances`:\n\n    (| {actor}, {count} |)\n\n\
             The spawn, in module `{module}` at line {line}:\n\n    {surface}::<{actor}>\n\n\
             Delete the roster line and let every instance be spawned, or delete the spawn and \
             reach the declared instance through the roster (owner ruling #48)",
            actor = instance.actor,
            count = instance.count,
            surface = site.surface,
        ),
        instance.actor_span,
    )
}

/// **E0607** — the roster names an actor no page in the closure declares.
///
/// This is a §1 obligation, not a nicety. The roster's promise is that a
/// declared instance's memory exists before anything runs; an instance whose
/// actor does not exist has no size to compose into the program's footprint, so
/// the bound cannot be discharged — and "a bound the compiler cannot discharge
/// is a compile ERROR" (`CLAUDE.md` §1).
///
/// Without it the mistake survives all the way to codegen, where the expanded
/// `Ghost::ck_start(…)` lands as an unresolved call and reports itself as
/// `unsupported Floor IR form` against a span in GENERATED text — a diagnostic
/// about the compiler's own output, pointing at a line the author never wrote.
fn actor_absent(actor: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0607",
        format!(
            "`instances` declares instances of `{actor}`, but no `actor {tail}` is declared \
             in module `{head}` anywhere in this build's closure. A roster line reserves an \
             actor's memory before the program starts, so an actor that does not exist has no \
             size to reserve. Check the spelling, or add the module to `deps`",
            head = actor.split("::").next().unwrap_or(actor),
            tail = actor.rsplit("::").next().unwrap_or(actor),
        ),
        span,
    )
}

/// **E0607** — a roster line naming an actor by a bare, unqualified path.
fn actor_unqualified(actor: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0607",
        format!(
            "`instances` names `{actor}` with no module. A roster line names an actor the \
             same way every other site does — module-qualified, as `Spawn::spawn::<Mod::Ty>` \
             pins it. Write `{actor}::{actor}` if `{actor}` is both the module and the actor"
        ),
        span,
    )
}

#[cfg(test)]
mod tests;
