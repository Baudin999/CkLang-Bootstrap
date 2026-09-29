//! The **prepared body** — a resolved HIR [`Body`] with every per-call
//! derivation already made, so the bounded evaluator ([`crate::bounded_eval`])
//! reads and derives nothing.
//!
//! The law (owner, 2026-08-10): *a resolved body is prepared exactly once, when
//! the provider that owns it is built; evaluation reads the prepared form and
//! derives nothing.* It applies to EVERY body in [`crate::ConstEvalBodies`] —
//! there is no per-fn, per-claim or per-name path here, only one linear walk of
//! an already-lowered arena.
//!
//! What the walk settles, once, per expression:
//!
//! * a `Call` / `MethodCall`'s callee — a construction head, or the callee fn's
//!   **provider slot** (an array index, so evaluation does no map lookup at
//!   all), carrying the scalar its turbofish names;
//! * a `Lit`'s [`Value`], decoded from its source span (so the source text
//!   leaves the hot path entirely);
//! * a literal pattern's [`Value`] and a variant arm's head, keyed by span;
//! * the body's `LocalId` high-water mark, so a call frame is one `Vec` of
//!   known length.
//!
//! It is **not** a second checker: it never consults a type table, never
//! re-resolves a name, and never looks at anything the lowering pass and the
//! provider's settled side-tables have not already decided.

use std::collections::HashMap;

use ck_hir::{Body, ExprId, ExprKind, FnId, LocalId, Pattern, PatternKind, Stmt, StmtKind, TypeId};
use ck_span::Span;

use crate::bounded_eval_model::{
    CallScalar, EvalError, LeafOp, Value, classify_literal_text, construction_head, fn_of,
    parse_lit, span_text,
};

/// One callee slot's contents: whichever of the floor-leaf opcode and the
/// prepared body that fn owns. Both are settled at prepare time, so the
/// evaluator's dispatch is one array index and two `Option` tests — never a map
/// lookup, and never sensitive to the order the provider was filled in.
///
/// A fn holding both folds by its opcode first, exactly as the string-keyed
/// dispatch it replaces did.
#[derive(Debug, Default)]
pub(crate) struct Entry {
    /// The floor opcode this fn IS, if it is a leaf.
    pub(crate) op: Option<LeafOp>,
    /// The prepared body this fn HAS, if it is interpretable.
    pub(crate) body: Option<PreparedBody>,
}

/// A callee, resolved once. A `Call`'s callee expression and a `MethodCall`'s
/// settled impl target both land here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Callee {
    /// A construction callee — a `data` variant or a `newtype` constructor —
    /// keyed on the resolution SHAPE alone (the one generic construction law).
    Construct(TypeId),
    /// A resolved callee fn, as its **provider slot**: the index of the entry
    /// holding that fn's leaf opcode and/or prepared body. `scalar` is the
    /// scalar a floor-leaf call runs at, settled by the provider, and `None`
    /// for every other call.
    Fn {
        /// The callee's provider-entry index.
        slot: u32,
        /// The callee itself, which a refusing leaf names.
        fn_id: FnId,
        /// The call's scalar, if the provider settled one: its byte width moves
        /// a `load`/`store`, its `{ size, signed }` bounds an integer leaf.
        scalar: Option<CallScalar>,
    },
    /// No callee resolution — an indirect callee, or a `MethodCall` the checker
    /// never resolved. The evaluator errors here, before evaluating arguments.
    Unresolved,
}

/// What one expression of a prepared body carries beyond its HIR shape.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Node {
    /// Pure shape — nothing was derivable ahead of time.
    Plain,
    /// A `Lit`'s decoded value (or the decode's own failure, settled once).
    Lit(Result<Value, EvalError>),
    /// A `Call` / `MethodCall`'s resolved callee.
    Callee(Callee),
    /// A `::` coercion between two scalars: the target and the source repr
    /// the provider settled.
    Convert(CallScalar),
}

/// A [`Body`] plus the per-expression facts [`prepare_body`] settled for it.
#[derive(Debug)]
pub(crate) struct PreparedBody {
    body: Body,
    /// One entry per [`ExprId`], in arena order.
    nodes: Vec<Node>,
    /// Every literal pattern's decoded value, sorted by span (a pattern is not
    /// arena-indexed, so its own span is its key — the same key the provider's
    /// settled side-tables use).
    pattern_lits: Vec<(Span, Result<Value, EvalError>)>,
    /// Every variant arm-pattern's head type, sorted by span.
    variant_heads: Vec<(Span, TypeId)>,
    /// The body's `LocalId` high-water mark — a call frame's slot count.
    slots: usize,
    /// Each annotated `let`'s conversion, keyed by its value expression.
    slot_converts: HashMap<ExprId, CallScalar>,
}

impl PreparedBody {
    /// The underlying lowered body (the shape the evaluator still walks).
    pub(crate) fn body(&self) -> &Body {
        &self.body
    }

    /// The prepared fact for expression `id`.
    pub(crate) fn node(&self, id: ExprId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    /// The literal-pattern value settled at `span`.
    pub(crate) fn pattern_lit(&self, span: Span) -> Option<&Result<Value, EvalError>> {
        let i = self
            .pattern_lits
            .binary_search_by_key(&span, |&(s, _)| s)
            .ok()?;
        Some(&self.pattern_lits[i].1)
    }

    /// The variant head settled for the arm pattern at `span`.
    pub(crate) fn variant_head(&self, span: Span) -> Option<TypeId> {
        let i = self
            .variant_heads
            .binary_search_by_key(&span, |&(s, _)| s)
            .ok()?;
        Some(self.variant_heads[i].1)
    }

    /// The call frame's slot count.
    pub(crate) fn slots(&self) -> usize {
        self.slots
    }

    /// The conversion the annotated `let` whose value is `value` applies.
    pub(crate) fn slot_convert(&self, value: ExprId) -> Option<CallScalar> {
        self.slot_converts.get(&value).copied()
    }
}

/// The fn → provider-slot assignment. A slot is a callee's *identity*: it is
/// handed out on first mention, and the provider fills in whichever of the leaf
/// opcode / prepared body that fn turns out to own — so preparation is
/// insensitive to the order bodies and opcodes were captured in.
#[derive(Debug, Default)]
pub(crate) struct SlotTable {
    by_fn: HashMap<FnId, u32>,
    next: u32,
}

impl SlotTable {
    /// `fn_id`'s slot, allocating one if this is its first mention.
    pub(crate) fn slot_of(&mut self, fn_id: FnId) -> u32 {
        let fresh = self.next;
        let slot = *self.by_fn.entry(fn_id).or_insert(fresh);
        if slot == fresh {
            self.next += 1;
        }
        slot
    }

    /// `fn_id`'s slot, if one was allocated.
    pub(crate) fn get(&self, fn_id: FnId) -> Option<u32> {
        self.by_fn.get(&fn_id).copied()
    }

    /// The number of slots handed out.
    pub(crate) fn len(&self) -> usize {
        self.next as usize
    }
}

/// The settled per-fn side-tables one body is prepared against — the facts the
/// type checker recorded that the HIR itself does not carry.
#[derive(Clone, Copy, Default)]
pub(crate) struct BodyFacts<'a> {
    /// Each `MethodCall`'s resolved impl target.
    pub(crate) targets: Option<&'a HashMap<ExprId, FnId>>,
    /// Each floor-leaf `Call`'s scalar, and each `::` coercion's target.
    pub(crate) scalars: Option<&'a HashMap<ExprId, CallScalar>>,
    /// Each annotated `let`'s conversion, keyed by its value expression.
    pub(crate) slot_scalars: Option<&'a HashMap<ExprId, CallScalar>>,
    /// Each variant arm-pattern's head type.
    pub(crate) heads: Option<&'a HashMap<Span, TypeId>>,
}

/// Prepare `body` (lowered from `src`) against its settled `facts`, allocating
/// callee slots in `slots`. One linear pass over the arena plus one over the
/// patterns it holds; nothing is re-resolved and nothing is re-checked.
pub(crate) fn prepare_body(
    body: Body,
    src: &str,
    facts: BodyFacts<'_>,
    slots: &mut SlotTable,
) -> PreparedBody {
    let mut nodes = Vec::with_capacity(body.iter().count());
    let mut pattern_lits = Vec::new();
    let mut variant_heads = Vec::new();
    let mut high = 0u32;
    // The arena is dense and in allocation order, so the walk's own index IS the
    // `ExprId` — no cast, no lookup.
    for (id, expr) in (0u32..).map(ExprId).zip(body.iter()) {
        nodes.push(match &expr.kind {
            ExprKind::Lit(kind) => Node::Lit(parse_lit(*kind, span_text(src, expr.span))),
            ExprKind::Call { callee, .. } => {
                let scalar = facts.scalars.and_then(|r| r.get(&id)).copied();
                Node::Callee(call_callee(&body, *callee, scalar, slots))
            }
            ExprKind::MethodCall { .. } => Node::Callee(method_callee(facts.targets, id, slots)),
            ExprKind::Coerce { .. } => facts
                .scalars
                .and_then(|r| r.get(&id))
                .copied()
                .map_or(Node::Plain, Node::Convert),
            ExprKind::Ref(ck_hir::Resolution::Local(local)) => {
                high = high.max(local.0 + 1);
                Node::Plain
            }
            ExprKind::Block { stmts, .. } => {
                prepare_stmts(
                    stmts,
                    src,
                    facts,
                    &mut pattern_lits,
                    &mut variant_heads,
                    &mut high,
                );
                Node::Plain
            }
            ExprKind::Match { arms, .. } => {
                for arm in arms {
                    prepare_pattern(
                        &arm.pattern,
                        src,
                        facts,
                        &mut pattern_lits,
                        &mut variant_heads,
                        &mut high,
                    );
                }
                Node::Plain
            }
            _ => Node::Plain,
        });
    }
    pattern_lits.sort_by_key(|&(s, _)| s);
    variant_heads.sort_by_key(|&(s, _)| s);
    PreparedBody {
        body,
        nodes,
        pattern_lits,
        variant_heads,
        slots: high as usize,
        slot_converts: facts.slot_scalars.cloned().unwrap_or_default(),
    }
}

/// A direct `Call`'s callee: a construction head (by resolution SHAPE), else
/// the callee fn's slot, else unresolved (an indirect callee).
fn call_callee(
    body: &Body,
    callee: ExprId,
    scalar: Option<CallScalar>,
    slots: &mut SlotTable,
) -> Callee {
    if let ExprKind::Ref(res) = &body.expr(callee).kind
        && let Some(ty) = construction_head(*res)
    {
        return Callee::Construct(ty);
    }
    match fn_of(body, callee) {
        Ok(f) => Callee::Fn {
            slot: slots.slot_of(f),
            fn_id: f,
            scalar,
        },
        Err(_) => Callee::Unresolved,
    }
}

/// A `MethodCall`'s callee: the impl target the checker settled for this call,
/// as a slot; unresolved when the checker settled none.
fn method_callee(
    targets: Option<&HashMap<ExprId, FnId>>,
    id: ExprId,
    slots: &mut SlotTable,
) -> Callee {
    match targets.and_then(|t| t.get(&id)) {
        Some(&target) => Callee::Fn {
            slot: slots.slot_of(target),
            fn_id: target,
            scalar: None,
        },
        None => Callee::Unresolved,
    }
}

/// Prepare the patterns a block's `let` statements bind.
fn prepare_stmts(
    stmts: &[Stmt],
    src: &str,
    facts: BodyFacts<'_>,
    lits: &mut Vec<(Span, Result<Value, EvalError>)>,
    heads: &mut Vec<(Span, TypeId)>,
    high: &mut u32,
) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Let { pattern, .. } => {
                prepare_pattern(pattern, src, facts, lits, heads, high);
            }
            StmtKind::Trap {
                binder: Some(local),
                ..
            } => *high = (*high).max(local.0 + 1),
            _ => {}
        }
    }
}

/// Prepare one pattern and its sub-patterns: decode a literal pattern's value
/// from its span, carry a variant arm's settled head, and raise the local
/// high-water mark for every binder.
fn prepare_pattern(
    pat: &Pattern,
    src: &str,
    facts: BodyFacts<'_>,
    lits: &mut Vec<(Span, Result<Value, EvalError>)>,
    heads: &mut Vec<(Span, TypeId)>,
    high: &mut u32,
) {
    if let Some(local) = binder(&pat.kind) {
        *high = (*high).max(local.0 + 1);
    }
    match &pat.kind {
        PatternKind::Literal => {
            let text = span_text(src, pat.span);
            lits.push((pat.span, parse_lit(classify_literal_text(text), text)));
        }
        PatternKind::Variant { subpatterns } => {
            if let Some(&ty) = facts.heads.and_then(|h| h.get(&pat.span)) {
                heads.push((pat.span, ty));
            }
            for sub in subpatterns {
                prepare_pattern(sub, src, facts, lits, heads, high);
            }
        }
        PatternKind::List { elements } => {
            for sub in elements {
                prepare_pattern(sub, src, facts, lits, heads, high);
            }
        }
        _ => {}
    }
}

/// The local one pattern's own head binds (its sub-patterns are walked
/// separately).
fn binder(kind: &PatternKind) -> Option<LocalId> {
    match kind {
        PatternKind::Binder(local) => Some(*local),
        PatternKind::TypeAssert { binder } | PatternKind::Rest { binder } => *binder,
        _ => None,
    }
}
