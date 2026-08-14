//! **Placement** — where each declared roster instance lives (owner ruling
//! #43, 2026-08-14).
//!
//! > To send to an actor you must know where its mailbox is; in the finished
//! > language the compiler placed every slot, so a declared roster instance's
//! > location is a NUMBER THE COMPILER KNOWS.
//!
//! # The roster is a record; this file folds the record law over it
//!
//! `Program.ck` declares the instances and the program is the plex holding
//! them, so an instance's address is what a field's address always is: **Σ of
//! the sizes of everything declared before it**. There is no placement
//! arithmetic here beyond that running total, and no second size law: an
//! instance's own size is the SAME per-actor Σ `ckc sizes` and `--mem` already
//! report — [`ck_types::arena_size_with_mailbox`] over the §2a-desugared actor
//! record plus [`super::seat_resolve::actor_mailbox`]'s ring — which is
//! `CLAUDE.md` §4's law spelled once:
//!
//! ```text
//! actor_size  = header + sizeof(state) + Σ concurrency(R) × block_size(R)
//! offset(k)   = Σ over j < k of actor_size(j)
//! plex bytes  = Σ over every placed instance          (§4's program_size)
//! ```
//!
//! It is exactly the pair of numbers the generated `ck_start` used to hand
//! `Floor::mmap` (`sizeof::<T>() + ck_mbbytes()`), read off the driver's own
//! settlement rather than re-derived — so the field the compiler places and the
//! region the actor initializes are the same bytes by construction, not by
//! agreement between two folds.
//!
//! # The key is the roster-position id, not a second numbering
//!
//! Each placeholder the boot expansion wrote carries its instance's
//! roster-position id (owner ruling #38 — the DI key), and the offsets are
//! accumulated in that same `Roster::instance_ids` order. A transient row
//! (receive-less: it never registers, and its region ends with its own `spawn`)
//! consumes neither an id nor a field.
//!
//! # An unplaceable instance is a diagnostic, never a number
//!
//! A declared instance whose Σ carries an unbounded component has no field —
//! and `CLAUDE.md` §1 rule 1 is that a bound the compiler cannot discharge is a
//! compile ERROR. **E0761** reports it at the roster line that declared it.

use std::collections::{HashMap, HashSet};

use ck_diag::Diagnostic;
use ck_hir::{Interner, ItemRef};
use ck_load::LoadedProject;
use ck_lower::PlexField;
use ck_resolve::LinkedProject;
use ck_span::Span;
use ck_types::{InternerLayout, Ty, arena_size_with_mailbox};

use super::Tables;

/// The whole program's placement: one row per placed instance, in roster
/// order, and the plex's own Σ.
///
/// Every number here is DERIVED (owner ruling #25): the rows are folded, and
/// [`plex_bytes`](Self::plex_bytes) is their sum. Nothing is asserted, and a
/// program that declares no registered instance produces the empty default —
/// no plex, no symbol, a byte-identical binary (owner ruling #34's opt-in law).
#[derive(Debug, Default, Clone)]
pub(crate) struct ProgramPlex {
    /// One row per placed instance, in `Roster::instance_ids` order.
    pub(crate) instances: Vec<PlacedInstance>,
}

/// One declared instance as a FIELD of the program plex.
#[derive(Debug, Clone)]
pub(crate) struct PlacedInstance {
    /// The roster path (`Worker::Worker`) — how `Program.ck` named it.
    pub(crate) path: String,
    /// Its roster-position id (owner ruling #38) — the placeholder's key.
    pub(crate) id: u32,
    /// Its byte offset in the plex: Σ of the sizes declared before it.
    pub(crate) offset: u64,
    /// Its own Σ: the actor record's fold plus its mailbox ring.
    pub(crate) bytes: u64,
}

impl ProgramPlex {
    /// The plex's byte total — Σ over the rows, never a stored constant.
    pub(crate) fn plex_bytes(&self) -> u64 {
        self.instances.iter().map(|i| i.bytes).sum()
    }

    /// Whether the program placed anything at all.
    pub(crate) fn is_empty(&self) -> bool {
        self.instances.is_empty()
    }
}

/// Fold the record-offset law over the declared roster, and settle every
/// placement placeholder the boot expansion wrote.
///
/// Returns the plex (for the footprint report), the span → field table the
/// lowering's `SeatFacts` merge, and any **E0761** refusals.
pub(crate) fn resolve(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    tables: &Tables,
    seat_widths: &HashMap<Span, u32>,
    interner: &mut Interner,
) -> (ProgramPlex, HashMap<Span, PlexField>, Vec<Diagnostic>) {
    let mut fields = HashMap::new();
    let mut diags = Vec::new();
    // Nothing declared, or nothing placed: no plex, no symbol, no change.
    if loaded.roster.is_empty() || loaded.files.iter().all(|f| f.plex_seats.is_empty()) {
        return (ProgramPlex::default(), fields, diags);
    }
    // Which actors register — the SAME closure-wide fact the boot expansion
    // read when it chose `ck_start_at` over `ck_start`, so the two agree about
    // which rows have fields by construction.
    let registered: HashSet<String> = loaded
        .module_files()
        .filter_map(|f| {
            f.module_name()
                .map(|m| (m.to_owned(), &f.registered_actors))
        })
        .flat_map(|(m, actors)| actors.iter().map(move |a| format!("{m}::{a}")))
        .collect();
    // The ROOT the shell's own text starts (owner ruling #47), before the
    // roster and therefore before every declared row — roster position 0.
    let root: Option<&str> = loaded.files.iter().find_map(|f| f.root_start.as_deref());
    let declared: Vec<(&str, u32)> = root
        .into_iter()
        .map(|p| (p, ck_load::PlexSeat::ROOT))
        .chain(
            loaded
                .roster
                .instance_ids(|a| registered.contains(a))
                .into_iter()
                .filter_map(|(a, id)| id.map(|id| (a, id))),
        )
        .collect();
    let sizes = actor_sizes(loaded, linked, tables, seat_widths, interner, root);

    let mut plex = ProgramPlex::default();
    let mut offset = 0u64;
    for &(path, id) in &declared {
        // `actor_sizes` holds only a path it could BOUND, so a miss is the
        // unbounded case — the refusal below, never a guessed offset.
        let Some(&bytes) = sizes.get(path) else {
            continue;
        };
        plex.instances.push(PlacedInstance {
            path: path.to_owned(),
            id,
            offset,
            bytes,
        });
        offset = offset.saturating_add(bytes);
    }
    let plex_bytes = u32::try_from(plex.plex_bytes()).unwrap_or(u32::MAX);
    settle(
        loaded,
        &plex,
        &declared,
        plex_bytes,
        &mut fields,
        &mut diags,
    );
    (plex, fields, diags)
}

/// Settle every placement placeholder in the closure against the folded plex —
/// the boot's, keyed by roster-position id, and the provider forwarders',
/// keyed by the actor their page declares.
fn settle(
    loaded: &LoadedProject,
    plex: &ProgramPlex,
    declared: &[(&str, u32)],
    plex_bytes: u32,
    fields: &mut HashMap<Span, PlexField>,
    diags: &mut Vec<Diagnostic>,
) {
    let by_id: HashMap<u32, u32> = plex
        .instances
        .iter()
        .map(|i| (i.id, u32::try_from(i.offset).unwrap_or(u32::MAX)))
        .collect();
    for f in loaded.module_files() {
        let span = |r: (usize, usize)| {
            Span::new(
                f.file,
                ck_span::BytePos(u32::try_from(r.0).unwrap_or(u32::MAX)),
                ck_span::BytePos(u32::try_from(r.1).unwrap_or(u32::MAX)),
            )
        };
        // The BOOT's placements — one per declared start, keyed by its id.
        for seat in &f.plex_seats {
            let Some(&offset) = by_id.get(&seat.instance) else {
                // No field: the declared instance's own Σ was unbounded.
                let path = declared
                    .iter()
                    .find(|(_, id)| *id == seat.instance)
                    .map(|(p, _)| *p);
                if let Some(d) = path.and_then(|p| unplaceable(loaded, p)) {
                    diags.push(d);
                }
                continue;
            };
            fields.insert(span(seat.expr), PlexField { offset, plex_bytes });
        }
        // The provider FORWARDERS' two addresses (owner rulings #37(b)/#43/#47):
        // a stateful provider operation resolves to the actor's ONE declared
        // instance, through the ROOT Supervisor's registry — and both are
        // fields of this same plex, so both placeholders settle here. An actor
        // with no placement is left alone; the program's own refusal
        // (E0504/E0505/E0508/E0761) is the report.
        let Some(module) = f.module_name() else {
            continue;
        };
        for p in &f.actor_provides {
            let path = format!("{module}::{}", p.actor);
            let Some(offset) = plex
                .instances
                .iter()
                .find(|i| i.path == path)
                .map(|i| u32::try_from(i.offset).unwrap_or(u32::MAX))
            else {
                continue;
            };
            for seat in &p.placement_seats {
                fields.insert(span(*seat), PlexField { offset, plex_bytes });
            }
            // The root's own field — position 0, so its offset is the Σ of
            // nothing. It is looked up rather than written as a zero: the
            // number is the fold's, not this pass's.
            let Some(root) = plex
                .instances
                .iter()
                .find(|i| i.id == ck_load::PlexSeat::ROOT)
                .map(|i| u32::try_from(i.offset).unwrap_or(u32::MAX))
            else {
                continue;
            };
            for seat in &p.sup_seats {
                fields.insert(
                    span(*seat),
                    PlexField {
                        offset: root,
                        plex_bytes,
                    },
                );
            }
        }
    }
}

/// Every PLACEABLE actor's own Σ, keyed by the path that named it — the
/// per-actor fold `ckc sizes` composes, run once per closure actor.
///
/// Two kinds of path name one: a `Program.ck` roster line, and the shell's own
/// root turbofish (owner ruling #47 — the root is an actor and nothing is
/// special, so it is folded by exactly this Σ and not by a second one).
///
/// A path whose fold carries an unbounded component is ABSENT rather than
/// approximated; the caller turns that absence into **E0761**.
fn actor_sizes<'a>(
    loaded: &'a LoadedProject,
    linked: &LinkedProject,
    tables: &Tables,
    seat_widths: &HashMap<Span, u32>,
    interner: &mut Interner,
    root: Option<&'a str>,
) -> HashMap<&'a str, u64> {
    // Phase 1 — everything that interns: each placeable actor's record id and
    // its mailbox fold, keyed by the path that named it.
    let mut rows: Vec<(&str, ck_hir::TypeId, ck_types::Mailbox, bool)> = Vec::new();
    for f in loaded.module_files() {
        let Some(module) = f.module_name() else {
            continue;
        };
        let scope = linked
            .modules
            .module(interner.intern(module))
            .and_then(|id| linked.modules.scope(id));
        let Some(scope) = scope else { continue };
        // Each of this page's registered actors under the path `Program.ck`
        // spells it, plus the ROOT when this page declares it — one loop, one
        // fold, the paths borrowed from the text that wrote them.
        let named = f
            .registered_actors
            .iter()
            .filter_map(|a| Some((a.as_str(), roster_path(loaded, module, a)?)))
            .chain(
                root.filter(|p| p.split("::").next() == Some(module))
                    .and_then(|p| Some((p.split("::").nth(1)?, p))),
            );
        for (actor, path) in named {
            let Some(ItemRef::Type(record_id)) =
                scope.lookup(interner.intern(actor)).map(|e| e.item)
            else {
                continue;
            };
            let mb = super::seat_resolve::actor_mailbox(f, seat_widths);
            rows.push((path, record_id, mb.mailbox, mb.unbounded.is_empty()));
        }
    }
    // Phase 2 — one layout, one fold (the interner is immutable from here).
    let list_id = super::sizing::list_type_id(interner);
    let layout = InternerLayout::new(
        interner,
        &tables.field_types,
        &tables.payload_types,
        list_id,
    );
    let mut out = HashMap::new();
    for (path, record_id, mailbox, mailbox_bounded) in rows {
        let record_ty = Ty::nominal(record_id, Vec::new());
        let arena = arena_size_with_mailbox(&[record_ty], &[], mailbox, &layout);
        if arena.is_bounded() && mailbox_bounded {
            out.insert(path, arena.bounded_bytes());
        }
    }
    out
}

/// The roster line's own spelling of `module::actor`, borrowed from
/// `Program.ck`'s parsed rows so the returned key can outlive the fold.
/// `None` when the roster declares no such actor — it is then not placed.
fn roster_path<'a>(loaded: &'a LoadedProject, module: &str, actor: &str) -> Option<&'a str> {
    let want = format!("{module}::{actor}");
    loaded
        .roster
        .instances
        .iter()
        .map(|i| i.actor.as_str())
        .find(|p| *p == want)
}

/// **E0761** — a declared instance whose footprint the compiler cannot bound,
/// so it has no field to be placed in.
///
/// A roster line's whole promise is that this actor's memory exists before the
/// program starts (`CLAUDE.md` §1 rule 1: a bound the compiler cannot discharge
/// is a compile ERROR, never a runtime check). The refusal is anchored at the
/// line that made the promise.
fn unplaceable(loaded: &LoadedProject, path: &str) -> Option<Diagnostic> {
    let row = loaded.roster.instances.iter().find(|i| i.actor == path)?;
    Some(Diagnostic::error(
        "E0761",
        format!(
            "`{path}` has no calculable footprint, so the compiler cannot place its declared \
             instances. A `Program.ck` line reserves an actor's memory before the program \
             starts, and that reservation is a NUMBER: bound every state field and every \
             message type of this actor (`ckc sizes` names the unbounded ones), or remove \
             the line"
        ),
        row.actor_span,
    ))
}
