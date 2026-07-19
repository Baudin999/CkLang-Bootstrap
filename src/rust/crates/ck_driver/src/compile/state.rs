//! **Actor-STATE bootstrap** (`MA3c-2a`, plan.md row 14c) — the driver half
//! of the state-region law: an actor's `state { field: T = default, … }`
//! block becomes REAL persistent storage at the BASE of the actor's arena
//! bump space, so `MA3c-2b`'s kernel + Scheduler actor can compose (the
//! Scheduler's `spawn` stores a tick handle into state; its `receive<Tick>`
//! reads it — `docs/decisions/decisions-scheduler-model.md` · "The scheduler is an actor").
//!
//! **The layout law** (the per-dispatch watermark law's substrate): one word
//! per field at bytes `16, 24, …` of the actor's arena region — right after
//! `Arena.ck`'s two header words (word 0 cursor, word 1 capacity), in
//! declaration order. The spawn-side init **reserves** the block by writing
//! the cursor to `16 + 8·n` before the user's `spawn` body runs — a direct
//! cursor write over the landed `Arena.ck` header law rather than an
//! `Arena::alloc` call (install just set the cursor to 16, so the state
//! block IS the first carve; a call would add a may-raise edge to a
//! reservation that cannot fail by construction). The cursor after init is
//! therefore exactly the **post-state watermark** `MA3c-2b`'s per-dispatch
//! arena reset rewinds to: state below, per-message transients above.
//!
//! **How each body reaches the region** (no new intrinsic, the floor ISA
//! stays pinned): a `spawn` body reads the **current-arena cell**
//! (`Load(arena cell)` — `Supervisor::run` adopted the region before
//! dispatching the behavior; the FS5-Arena alloc retarget does the same
//! read), and a hoisted `receive` handler reads its **first ABI word** (the
//! `MA3c-1` two-word `(state_region, msg_word)` ABI — the kernel passes the
//! actor's arena region base; until then the gate's probe does). Both hand
//! the SAME value — the arena region base — so one offset law covers both.
//!
//! **The wrapper behavior**: an actor WITH state hoists its user `spawn`
//! body as an ordinary emitted user fn (`ck_spawn_body`) and the dispatched
//! behavior becomes a driver-synthesized wrapper — reserve, store each
//! field's default, call the spawn body ([`state_init_behavior`]). The
//! wrapper adds no post-call raise check after the spawn-body call: the call
//! is in tail position with no defers and no further work, so a pending
//! raise propagates to `Supervisor::dispatch`'s existing check unchanged. An
//! actor WITHOUT state keeps the exact pre-slice shape (behavior = the
//! lowered spawn body; every existing golden byte-identical).
//!
//! **Honest bootstrap frame** (each a real spanned [`LowerError`], never a
//! guess): a field type outside one word ([`LowerError::StateWidth`] — `Int`
//! / `i64` / by-name `Region`; MA4's codec widens), a default outside an
//! `Int` literal ([`LowerError::StateDefault`] — MA4's state codec).

use ck_hir::{FnId, Interner, ItemRef, LocalId, ModuleScope, Resolution};
use ck_lower::floor_ir::{
    Body, BodyBuilder, ConstVal, ExprKind, LetBinding, Stmt, StmtKind, Terminator,
};
use ck_lower::layout::ValueRepr;
use ck_lower::{LowerError, StateFacts, StateRegion, arena_cell};
use ck_resolve::ResolvedBody;
use ck_span::Span;
use ck_syntax::ActorDecl;
use ck_types::{Ty, lift_required_type_ref};

use super::CompileError;

/// The first state field's byte offset — just past `Arena.ck`'s two header
/// words (word 0 cursor, word 1 capacity; bump space from byte 16).
const STATE_BASE: u32 = 16;

/// One word per bootstrap state field.
const WORD: u32 = 8;

/// One validated `state` field: its name-token span (the resolver's
/// item-scope local anchor), its byte offset within the actor's arena
/// region, and its folded `Int`-literal default.
pub(super) struct StateField {
    /// The field's name-token span — the span its item-scope local binds at.
    pub(super) name_span: Span,
    /// The field's byte offset within the actor's arena region.
    pub(super) offset: u32,
    /// The spawn-init default, folded from the mandatory `= <Int literal>`.
    pub(super) default: i64,
}

/// The actor's validated state layout, in declaration order. Empty for an
/// actor with no `state` block (or an empty one) — every path then keeps its
/// exact pre-slice shape.
pub(super) struct StateLayout {
    /// The fields, in declaration order (`fields[i]` lives at `16 + 8·i`).
    pub(super) fields: Vec<StateField>,
}

impl StateLayout {
    /// Whether the actor declares no state — the pre-slice shapes apply.
    pub(super) fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// The **post-state watermark**: the cursor value the spawn-side init
    /// writes (and the value `MA3c-2b`'s per-dispatch reset rewinds to) —
    /// the byte just past the last state word.
    pub(super) fn watermark(&self) -> u32 {
        STATE_BASE + WORD * u32::try_from(self.fields.len()).unwrap_or(0)
    }
}

/// Read + validate the actor's `state` block for lowering: one word per
/// field (`Int` / `i64`, or the by-name floor handle `Region` — the `MA3b`
/// width-fallback precedent), an `Int`-literal default. Malformed fields
/// (no name / type / value) were already parser-diagnosed and the closure
/// gate stops before emit, so hitting one here is a defensive error.
///
/// # Errors
/// [`CompileError`] wrapping [`LowerError::StateWidth`] /
/// [`LowerError::StateDefault`] for a field outside the bootstrap frame.
pub(super) fn read_state_layout(
    actor: ActorDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Result<StateLayout, CompileError> {
    let mut fields = Vec::new();
    let Some(state) = actor.state_block() else {
        return Ok(StateLayout { fields });
    };
    for (i, field) in state.fields().enumerate() {
        let (Some(name), Some(tref), Some(value)) = (field.name(), field.ty(), field.value())
        else {
            return Err(CompileError::Codegen(
                "ckc: a malformed actor `state` field survived the front-end gate".into(),
            ));
        };
        let ty = lift_required_type_ref(tref, src, scope, interner, &[]);
        if !rides_one_state_word(&ty, interner) {
            return Err(super::lowering_failed(&LowerError::StateWidth(
                tref.node().span,
            )));
        }
        let Some(default) = int_literal(value, src) else {
            return Err(super::lowering_failed(&LowerError::StateDefault(
                value.span,
            )));
        };
        fields.push(StateField {
            name_span: name.span,
            offset: STATE_BASE + WORD * u32::try_from(i).unwrap_or(0),
            default,
        });
    }
    Ok(StateLayout { fields })
}

/// Whether a state field's declared type rides ONE word of the state region
/// this slice: an `Int`/`i64` value, or the floor's `Region` — recognized by
/// its **checked type**, never by source text. Cross-module type-position
/// resolution (the nominal-roster landing) now lifts `Region` (declared in
/// `Floor.ckh`) to its canonical nominal in every module, so the old
/// `== "Region"` floor-drift tell is gone: [`is_floor_region`] answers by id.
fn rides_one_state_word(ty: &Ty, interner: &ck_hir::Interner) -> bool {
    ck_types::is_word_int_ty(ty, interner) || is_floor_region(ty, interner)
}

/// Whether `ty` is the floor's `Region` record, recognized by its canonical
/// nominal [`TypeId`] (the project-global roster) rather than by raw source
/// text. Because it follows the roster, a `type MyRegion = Region` binding that
/// resolves to that id is honored — the old `== "Region"` text probe missed it.
/// The `"Region"` here is a forward roster lookup (the sanctioned resolution
/// path `lift_scope_head` itself takes), not a probe on a resolved name.
pub(super) fn is_floor_region(ty: &Ty, interner: &ck_hir::Interner) -> bool {
    let Ty::Nominal { id, .. } = ty else {
        return false;
    };
    interner
        .symbol("Region")
        .and_then(|sym| interner.nominal_id(sym))
        == Some(*id)
}

/// Fold a state default that is a plain `Int` literal, else `None` (the
/// honest [`LowerError::StateDefault`] frame — richer defaults are MA4's).
fn int_literal(value: &ck_syntax::SyntaxNode, src: &str) -> Option<i64> {
    (value.kind == ck_lex::SyntaxKind::Literal)
        .then(|| span_text(src, value.span).trim().parse::<i64>().ok())
        .flatten()
}

/// The source text under `span` (empty for an out-of-range span).
fn span_text(src: &str, span: Span) -> &str {
    src.get(span.start.to_usize()..span.end.to_usize())
        .unwrap_or("")
}

/// The armed [`StateFacts`] for one slot body: each field's item-scope
/// [`LocalId`] (located by its name-token span in the body's local table —
/// the same span-keyed pairing the type seeds use) mapped to its offset,
/// plus how this body reaches the region base.
pub(super) fn state_facts_for(
    layout: &StateLayout,
    resolved: &ResolvedBody,
    region: StateRegion,
) -> StateFacts {
    if layout.is_empty() {
        return StateFacts::new();
    }
    let offsets = layout
        .fields
        .iter()
        .filter_map(|f| {
            resolved
                .locals
                .iter()
                .position(|l| l.span == f.name_span)
                .map(|i| (LocalId(u32::try_from(i).unwrap_or(u32::MAX)), f.offset))
        })
        .collect();
    StateFacts::armed(region, offsets)
}

/// The driver-synthesized **wrapper behavior** for an actor WITH state (see
/// the module docs): bind the region base off the current-arena cell, write
/// the cursor to the post-state watermark (the reservation), store each
/// field's default at its offset (declaration order), then call the hoisted
/// user `spawn` body (`None` for an empty/absent `spawn` — init only).
/// Every node carries a real source span (the projection invariant): the
/// per-field stores carry their field's name span, everything else `span`
/// (the spawn body's, or the actor's).
pub(super) fn state_init_behavior(
    layout: &StateLayout,
    spawn_body: Option<FnId>,
    span: Span,
) -> Body {
    let mut b = BodyBuilder::new(span);
    let entry = b.entry();
    // base = Load(arena cell) — Supervisor::run adopted the region already.
    let slot = b.cell_base(arena_cell::SYMBOL, arena_cell::SIZE, span);
    let base_load = b.alloc(
        ExprKind::Load {
            addr: slot,
            offset: 0,
            repr: ValueRepr::Int,
        },
        span,
    );
    let base = LocalId(0);
    b.push_stmt(
        entry,
        Stmt {
            kind: StmtKind::Let {
                binding: LetBinding::Simple(Some(base)),
                value: base_load,
            },
            span,
        },
    );
    // The reservation: cursor ← the post-state watermark. Install just set
    // the cursor to 16, so the state block is the first carve by
    // construction — a direct header write, no may-raise edge.
    let mark = b.alloc(
        ExprKind::Const(ConstVal::int_word(i64::from(layout.watermark()))),
        span,
    );
    push_store(&mut b, entry, base, 0, mark, span);
    // Defaults, in declaration order.
    for field in &layout.fields {
        let v = b.alloc(
            ExprKind::Const(ConstVal::int_word(field.default)),
            field.name_span,
        );
        push_store(&mut b, entry, base, field.offset, v, field.name_span);
    }
    // The user's spawn body — an ordinary emitted user fn. Tail position,
    // no defers here: a pending raise propagates to dispatch's check.
    if let Some(fn_id) = spawn_body {
        let callee = b.alloc(ExprKind::Ref(Resolution::Item(ItemRef::Fn(fn_id))), span);
        let call = b.alloc(
            ExprKind::Call {
                callee,
                args: vec![],
            },
            span,
        );
        b.push_stmt(
            entry,
            Stmt {
                kind: StmtKind::Expr(call),
                span,
            },
        );
    }
    b.terminate(entry, Terminator::Return(None));
    b.finish()
}

/// Push `Store(Ref(base), offset, value)` as an effect statement onto
/// `block` — the [`BodyBuilder`] twin of the pass's `push_store`.
/// `pub(super)` since `MA3c-2b`: the kernel wrapper ([`super::kernel`])
/// composes the same init stores before its kernel tail.
pub(super) fn push_store(
    b: &mut BodyBuilder,
    block: ck_lower::floor_ir::BlockId,
    base: LocalId,
    offset: u32,
    value: ck_lower::floor_ir::ExprId,
    span: Span,
) {
    let addr = b.alloc(ExprKind::Ref(Resolution::Local(base)), span);
    let store = b.alloc(
        ExprKind::Store {
            addr,
            offset,
            value,
        },
        span,
    );
    b.push_stmt(
        block,
        Stmt {
            kind: StmtKind::Expr(store),
            span,
        },
    );
}
