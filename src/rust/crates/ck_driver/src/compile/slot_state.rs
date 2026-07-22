//! The actor-`state` desugar's driver-settled facts (owner, 2026-07-21). The
//! `state { … }` block IS a `let mut state: State` record: this module settles,
//! per fn-shaped slot body (`spawn` / `despawn` / `http`), the record's frame
//! [`RecordLayout`], each field's const-folded default, and the bare
//! state-field local of that body — the [`StateBlock`] the lowering pass
//! materializes into the body's entry (`ck_lower::mut_lower::build_state_block`).
//!
//! Nothing here is actor-special machinery in the runtime: the layout is the
//! ordinary record value-type law ([`super::record_abi::value_repr_of`], the
//! same one records cross a `fn` boundary under), and the pass then treats the
//! frame as an ordinary `let mut` record. No ambient cell, no state region
//! address, no fact channel — a compile-time desugar input, nothing more.

use std::sync::Arc;

use ck_hir::{FnId, Interner, LeafRepr};
use ck_lower::StateBlock;
use ck_lower::floor_ir::ConstVal;
use ck_lower::layout::{FieldSlot, RecordLayout, ValueRepr};
use ck_resolve::ResolvedBody;
use ck_span::Span;
use ck_syntax::{ActorDecl, DeclHead, SyntaxNode, child_nodes};
use ck_types::{Ty, actor_state_seeds};

use super::Tables;

/// The state-field seeds (`(name span, declared type)`) plus the desugar
/// [`StateBlock`] for the fn-shaped slot whose `FnId` is `slot_fn`, or `None`
/// when `slot_fn` is not a state-carrying slot of any actor in `tree`. The
/// seeds type the slot body's bare state reads (LC1 + the FE gate); the block
/// drives the lowering-time frame materialization.
pub(crate) fn slot_state_block(
    tree: &SyntaxNode,
    src: &str,
    scope: &ck_hir::ModuleScope,
    slot_fn: FnId,
    resolved_body: &ResolvedBody,
    tables: &Tables,
    interner: &mut Interner,
) -> Option<(Vec<(Span, Ty)>, StateBlock)> {
    for node in child_nodes(tree) {
        let Some(DeclHead::Actor(actor)) = DeclHead::from_node(node) else {
            continue;
        };
        if !slot_belongs(actor, src, slot_fn, interner) {
            continue;
        }
        let state = actor.state_block()?;
        // The seeds are in `state.fields()` order — the same order the layout /
        // defaults / field-locals below zip against.
        let seeds = actor_state_seeds(actor, src, scope, interner);
        let mut fields = Vec::new();
        let mut defaults = Vec::new();
        let mut field_locals = Vec::new();
        let mut cursor: u32 = 0;
        for (field, (name_span, ty)) in state.fields().zip(&seeds) {
            let name_tok = field.name()?;
            let name = interner.intern(name_tok.text(src));
            let repr = super::record_abi::value_repr_of(interner, &tables.field_types, ty)?;
            let default = fold_default(src, field.value()?, &repr)?;
            let local = local_for_span(resolved_body, *name_span)?;
            let width = repr.byte_width();
            fields.push(FieldSlot {
                name,
                offset: cursor,
                repr,
            });
            cursor += width;
            defaults.push(default);
            field_locals.push((local, name));
        }
        let layout = Arc::new(RecordLayout {
            fields,
            size: cursor,
        });
        return Some((
            seeds,
            StateBlock {
                layout,
                defaults,
                field_locals,
            },
        ));
    }
    None
}

/// Whether `slot_fn` is one of `actor`'s state-carrying slots — the fn-shaped
/// `spawn` / `despawn` / `http` (matched by the `FnId` N1 minted for the slot's
/// name span) or a `receive` slot (matched by the `FnId` keyed on its `receive`
/// keyword span). A `receive` body reads and mutates `state` exactly as a
/// `spawn` body does (owner, 2026-07-22), so it materializes the same `let mut
/// state` block.
fn slot_belongs(actor: ActorDecl<'_>, src: &str, slot_fn: FnId, interner: &Interner) -> bool {
    let fn_shaped = actor
        .spawn_slots(src)
        .chain(actor.despawn_slots(src))
        .chain(actor.http_slots(src))
        .any(|slot| slot.name().and_then(|name| interner.slot_fn(name.span)) == Some(slot_fn));
    fn_shaped
        || actor
            .receive_slots()
            .any(|slot| slot.key_span().and_then(|k| interner.slot_fn(k)) == Some(slot_fn))
}

/// The [`ck_hir::LocalId`] the resolver bound at `span` in `body`'s locals — the
/// item-scope state-field local (`ck_resolve` binds each field at its name-token
/// span). A public inline of [`ck_types::check_util`]'s span→local lookup, so
/// the driver reads the field-local map without a `ck_types` re-export.
fn local_for_span(body: &ResolvedBody, span: Span) -> Option<ck_hir::LocalId> {
    body.locals
        .iter()
        .position(|l| l.span == span)
        .map(|i| ck_hir::LocalId(u32::try_from(i).expect("ck_driver: LocalId fits in u32")))
}

/// Const-fold a state field's `= default` initializer to the [`ConstVal`] its
/// slot holds. This slice folds the scalar-literal defaults the corpus uses (an
/// integer literal into an `Int` / narrow-int slot); a non-scalar or
/// non-literal default yields `None`, so the slot is not desugared and the
/// lowering reports the honest gap rather than a fabricated value.
fn fold_default(src: &str, value: &ck_syntax::SyntaxNode, repr: &ValueRepr) -> Option<ConstVal> {
    let text = src
        .get(value.span.start.0 as usize..value.span.end.0 as usize)?
        .trim();
    let leaf = match repr {
        ValueRepr::Int => LeafRepr::word_int(),
        ValueRepr::Scalar(l) if !l.float => *l,
        _ => return None,
    };
    let bits: i64 = text.parse().ok()?;
    Some(ConstVal::Int { bits, ty: leaf })
}
