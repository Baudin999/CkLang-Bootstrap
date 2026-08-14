//! Driver settlement of the §2a desugar's **type + width seats**
//! (`ck_load::desugar::{TypeSeat, WidthSeat}`) — the payload law's mark
//! channel (`plan_actor_state.md` §4/§8, payload slice).
//!
//! Each mark points at a `TypeRef` WRITTEN on the same generated page (a
//! parameter annotation — never a name probe); this pass finds that CST node
//! and lifts it through the one ordinary type-resolution law
//! (`ck_types::lift_required_type_ref`):
//!
//! - a **type seat** becomes a `ck_types::SeatTypes` row (expr span → `Ty`)
//!   the checker records at synthesis — the enqueue's `m` seated `usize`, the
//!   delivery's `mp` seated at the receive row's message type;
//! - a **width seat** becomes a `ck_lower::SeatFacts` const row (expr span →
//!   the message's ABI byte width off the shared layout table,
//!   `record_abi::build_abi_layouts`) — the block sizing surface text cannot
//!   spell (`sizeof` is the arena fold and refuses String-bearing records).
//!
//! A message type with no layout row is a real, spanned diagnostic — never a
//! silent zero-width copy.
//!
//! The provider forwarders' **instance seats** settle here too, into the same
//! const table: each `0::usize` id placeholder becomes the actor's roster
//! position (owner ruling #38), which is a fact of `Program.ck` and therefore
//! unspellable on the page the placeholder is written on. A placeholder whose
//! roster does not bind exactly one registered instance is left alone — that
//! program is refused at the call site (E0504/E0505) and never links.

use std::collections::HashMap;

use ck_diag::Diagnostic;
use ck_hir::Interner;
use ck_load::LoadedProject;
use ck_span::Span;
use ck_syntax::{SyntaxNode, TypeRef, child_nodes};
use ck_types::{SeatTypes, Ty};

use ck_resolve::LinkedProject;

use super::Tables;

/// Resolve every desugared page's type + width seats against the linked
/// closure. Returns the checker-visible seat table, the span → byte-width map
/// the lowering's `SeatFacts` merge, and any honesty diagnostics.
pub(crate) fn resolve_desugar_seats(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    tables: &Tables,
    interner: &mut Interner,
) -> (SeatTypes, HashMap<Span, u32>, Vec<Diagnostic>) {
    let mut seat_types = SeatTypes::new();
    let mut widths: HashMap<Span, u32> = HashMap::new();
    let mut diags = Vec::new();
    let mut layouts = None;
    let instances = crate::instances::ProviderInstances::build(loaded);
    for f in loaded.module_files() {
        // The provider forwarders' instance ids — one roster position per
        // provider actor, written into every placeholder its forwarders carry.
        if !f.actor_provides.is_empty()
            && let Some(module) = f.module_name()
        {
            for p in &f.actor_provides {
                let Some(ck_load::InstanceBinding::Bound(id)) =
                    instances.by_actor(module, &p.actor).map(|r| r.binding)
                else {
                    continue;
                };
                for seat in &p.instance_seats {
                    let lo = u32::try_from(seat.0).unwrap_or(u32::MAX);
                    let hi = u32::try_from(seat.1).unwrap_or(u32::MAX);
                    widths.insert(
                        Span::new(f.file, ck_span::BytePos(lo), ck_span::BytePos(hi)),
                        id,
                    );
                }
            }
        }
        if f.type_seats.is_empty() && f.width_seats.is_empty() {
            continue;
        }
        let Some(scope) = f
            .module_name()
            .and_then(|m| linked.modules.module(interner.intern(m)))
            .and_then(|id| linked.modules.scope(id))
        else {
            continue;
        };
        let span = |r: (usize, usize)| {
            Span::new(
                f.file,
                ck_span::BytePos(u32::try_from(r.0).unwrap_or(u32::MAX)),
                ck_span::BytePos(u32::try_from(r.1).unwrap_or(u32::MAX)),
            )
        };
        for seat in &f.type_seats {
            let Some(ty) = lift_at(&f.tree, &f.src, span(seat.type_ref), scope, interner) else {
                continue;
            };
            seat_types.insert(span(seat.expr), ty);
        }
        for seat in &f.width_seats {
            let Some(ty) = lift_at(&f.tree, &f.src, span(seat.type_ref), scope, interner) else {
                continue;
            };
            // The shared value-type ABI table (records + mixed-union frames),
            // built once on first need over the SAME rows codegen crosses by.
            let rows = layouts
                .get_or_insert_with(|| super::record_abi::build_abi_layouts(interner, tables));
            // WORD-GRANULAR (the ring's copy law): `ck_put` stages whole
            // words, so a sub-word tail (`ActorRef`'s one `u8`) rounds UP to
            // the next word — the block reserves it, the copy over-reads the
            // source frame's padding harmlessly, and the delivered record
            // reads its fields at their own byte offsets.
            let width = match &ty {
                Ty::Nominal { id, .. } => rows.get(id).map(|l| l.size.div_ceil(8) * 8),
                _ => None,
            };
            match width {
                Some(w) => {
                    widths.insert(span(seat.expr), w);
                }
                None => diags.push(Diagnostic::error(
                    "E0307",
                    "this message type has no calculable value layout — the payload law \
                     (copy-in at enqueue) needs the record's shared ABI row"
                        .to_owned(),
                    span(seat.type_ref),
                )),
            }
        }
    }
    (seat_types, widths, diags)
}

/// Find the `TypeRef` node at `target` in `tree` (end-anchored — the desugar's
/// byte range is exact at the closing byte) and lift it in `scope`.
fn lift_at(
    tree: &SyntaxNode,
    src: &str,
    target: Span,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
) -> Option<Ty> {
    let node = find_type_node(tree, target)?;
    let tr = TypeRef::from_node(node)?;
    Some(ck_types::lift_required_type_ref(
        tr,
        src,
        scope,
        interner,
        &[],
    ))
}

/// Depth-first search for a `TypeRef`-viable node whose span end-matches
/// `target` (leading trivia may widen a node's start; the end is exact).
fn find_type_node(node: &SyntaxNode, target: Span) -> Option<&SyntaxNode> {
    if node.span.end == target.end && TypeRef::from_node(node).is_some() {
        return Some(node);
    }
    for child in child_nodes(node) {
        if child.span.start.to_usize() <= target.start.to_usize()
            && child.span.end.to_usize() >= target.end.to_usize()
            && let Some(found) = find_type_node(child, target)
        {
            return Some(found);
        }
    }
    None
}

/// Build the per-body [`ck_lower::SeatFacts`] for a fn lowered out of `file` —
/// the §2a-generated `impl Actor<T>` region seats (`plan_actor_state.md`
/// §5/§6; `ck_load::desugar`). Byte ranges become spans in `file`'s id; the
/// binder locals resolve by span against THIS body's local table, so a fact
/// belonging to another body simply misses (natural per-body scoping). Empty
/// for every ordinary file/body.
pub(crate) fn seat_facts_for(
    file: &ck_load::LoadedFile,
    resolved_body: &ck_resolve::ResolvedBody,
    tables: &Tables,
) -> ck_lower::SeatFacts {
    let seat_widths = &tables.seat_consts;
    let mut out = ck_lower::SeatFacts::new();
    let span = |r: (usize, usize)| {
        Span::new(
            file.file,
            ck_span::BytePos(u32::try_from(r.0).unwrap_or(u32::MAX)),
            ck_span::BytePos(u32::try_from(r.1).unwrap_or(u32::MAX)),
        )
    };
    let local_at = |s: Span| {
        resolved_body
            .locals
            .iter()
            .position(|l| l.span == s)
            .map(|i| ck_hir::LocalId(u32::try_from(i).unwrap_or(u32::MAX)))
    };
    for seat in &file.seats {
        if let Some(region) = local_at(span(seat.region_binder)) {
            out.insert_seated(span(seat.literal), region);
        }
    }
    for rel in &file.releases {
        if let Some(recv) = local_at(span(rel.receiver_binder)) {
            out.insert_release(span(rel.call), recv);
        }
    }
    // The const seats are span-global (driver-resolved once per closure,
    // `resolve_desugar_seats`); a fact belonging to another body simply misses,
    // the same per-body scoping the binder facts above get for free.
    let consts = file.width_seats.iter().map(|ws| ws.expr).chain(
        file.actor_provides
            .iter()
            .flat_map(|p| p.instance_seats.iter().copied()),
    );
    for range in consts {
        let s = span(range);
        if let Some(&value) = seat_widths.get(&s) {
            out.insert_const(s, value);
        }
    }
    // The PLACEMENT seats (owner ruling #43): span-global like the const
    // seats, and settled by the same driver pass — a fact belonging to another
    // body simply misses.
    let placements = file.plex_seats.iter().map(|s| s.expr).chain(
        file.actor_provides
            .iter()
            .flat_map(|p| p.placement_seats.iter().copied()),
    );
    for range in placements {
        let s = span(range);
        if let Some(&field) = tables.plex_seats.get(&s) {
            out.insert_plex(s, field);
        }
    }
    // The PROVIDER CELL (owner ruling #37(b)): which local of this body is the
    // actor receiver a stateful provider operation resolves its instance
    // through, and which operations need it. The receiver marks are the
    // desugar's own (`ck_load::desugar::members::receiver_param`) and scope
    // themselves per body exactly as the binder seats above do — a mark that
    // belongs to another fn resolves to no local here.
    if let Some(cell) = file
        .receiver_binders
        .iter()
        .find_map(|b| local_at(span(*b)))
    {
        out.set_cell(cell);
    }
    for &op in &tables.cell_ops {
        out.insert_cell_op(op);
    }
    out
}

/// The per-actor [`ck_types::Mailbox`] for `file`'s actor (T6/T9 —
/// `ckc sizes` / `--mem`'s mailbox region), from this file's already-resolved
/// width seats — the SAME `resolve_desugar_seats` widths that feed the
/// generated `ck_blk()` (`ck_load::desugar::lifecycle`), read off the driver's
/// settlement rather than re-derived by a second route (`CLAUDE.md` — the
/// floor is closed, no second law).
///
/// The block COUNT comes from the same rows (`ck_load::MailboxSpec` — one per
/// `receive` slot, carrying the `concurrency N` the emitted text was sized
/// from), so there is exactly one source for it: the clause the author wrote.
///
/// `file.mailboxes` is empty exactly when the actor declared no `receive`
/// (`emit_runtime_fns` only runs for a receiving actor, `plan_actor_state.md`
/// §2a) — the honest zero [`ck_types::Mailbox::default`], no ring to size.
/// A seat whose width failed to resolve is impossible on a closure that
/// type-checked cleanly (`resolve_desugar_seats` raises a hard diagnostic for
/// it first, on the [`typecheck`](super::typecheck) path) but is reported
/// back as its own [`ck_types::UnboundedComponent`] rather than silently
/// under-counted, for the one caller (`--mem`) that reaches this without that
/// gate.
pub(crate) fn actor_mailbox(
    file: &ck_load::LoadedFile,
    seat_widths: &HashMap<Span, u32>,
) -> ActorMailbox {
    let mut out = ActorMailbox::default();
    if file.mailboxes.is_empty() {
        return out;
    }
    let mut terms = Vec::with_capacity(file.mailboxes.len());
    for mb in &file.mailboxes {
        let s = Span::new(
            file.file,
            ck_span::BytePos(u32::try_from(mb.width_seat.0).unwrap_or(u32::MAX)),
            ck_span::BytePos(u32::try_from(mb.width_seat.1).unwrap_or(u32::MAX)),
        );
        match seat_widths.get(&s) {
            Some(&w) => {
                terms.push((mb.message.clone(), mb.concurrency, u64::from(w)));
                out.tiers.push(mb.tier);
            }
            None => out.unbounded.push(ck_types::UnboundedComponent {
                path: format!("mailbox.{}", mb.message),
                ty: "Mailbox".to_owned(),
                reason: ck_types::UnboundedReason::UnknownType,
            }),
        }
    }
    out.mailbox = ck_types::Mailbox::from_terms(terms);
    out
}

/// One actor's mailbox facts, as [`actor_mailbox`] settles them: the sized
/// [`ck_types::Mailbox`], anything it could not size, and the per-`receive`
/// purity tier (D6/T15).
///
/// `tiers` is parallel to `mailbox.terms` **by construction** — both are pushed
/// in the same loop iteration, so a term that could not be sized takes its tier
/// out of the report with it rather than shifting every later row onto the
/// wrong handler. The tier is deliberately NOT a field of `ck_types::Mailbox`:
/// that type is the arena-size law and its terms are named byte factors, and a
/// purity tier is neither.
#[derive(Default)]
pub(crate) struct ActorMailbox {
    pub(crate) mailbox: ck_types::Mailbox,
    pub(crate) unbounded: Vec<ck_types::UnboundedComponent>,
    pub(crate) tiers: Vec<ck_load::ReceiveTier>,
}
