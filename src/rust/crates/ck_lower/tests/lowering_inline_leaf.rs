//! Gating goldens for the **direct-to-instruction inline law** (`plan_traits.md`
//! §4, `plan_coherence.md` §1a): a resolved trait-method call whose coherence-
//! settled `impl` body is a single floor leaf forwarding its parameters
//! (`impl Add<i64,i64,i64> { fn add(a, b) = Floor::iadd(a, b) }`) lowers INLINE
//! as that leaf at the call site — codegen's intrinsic-target fold then collapses
//! it to one machine op — instead of emitting a real `Call` to the one-instruction
//! impl fn (the pre-fix shape the hot sieve loops paid a `call` for on every
//! bound check).
//!
//! The decision is a pure emission choice in the pass, keyed off the driver-
//! settled [`ck_lower::MethodImpls`] inline table (the shape itself is settled by
//! `ck_types::ConstEvalBodies::inline_leaf`, gated there): with the inline leaf
//! recorded, the emitted `Call` targets the LEAF and no reference to the impl fn
//! survives; without it, the ordinary via-trait `Call` to the impl fn stands.

use ck_hir::{
    Body, BodyBuilder, ExprKind as HirExprKind, FnId, ItemRef, LocalId, Resolution, Symbol,
};
use ck_span::{BytePos, FileId, Span};
use ck_types::TypeckResults;

use ck_lower::floor_ir::ExprKind;
use ck_lower::{
    ArenaFacts, GenericStamps, ListMethods, MethodImpls, RaiseFacts, SchedulerFacts,
    SupervisorFacts, VariantFacts, lower_body_full,
};

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

/// The impl method the operator resolved to (the one-instruction `add` impl) and
/// the floor leaf its body forwards to (`Floor::iadd`) — the two ids the driver
/// would mint / register in a real compile.
const IMPL_FN: FnId = FnId(40);
const LEAF_FN: FnId = FnId(41);

/// The method-name token span the [`MethodImpls`] table keys off (globally unique
/// in a closure — the driver's key discipline).
fn method_span() -> Span {
    span(2, 5)
}

/// `{ a.add(b) }` — a resolved binary-operator method call: receiver `a`
/// (`LocalId(0)`), one argument `b` (`LocalId(1)`), method-name token at
/// [`method_span`]. The desugared shape every glyph operator reaches since
/// operators-B2.
fn add_call_hir() -> Body {
    let mut b = BodyBuilder::new();
    let receiver = b.alloc(HirExprKind::Ref(Resolution::Local(LocalId(0))), span(0, 1));
    let arg = b.alloc(HirExprKind::Ref(Resolution::Local(LocalId(1))), span(6, 7));
    let call = b.alloc(
        HirExprKind::MethodCall {
            receiver,
            method: Symbol(1),
            method_span: method_span(),
            args: vec![arg],
        },
        span(0, 8),
    );
    let block = b.alloc(
        HirExprKind::Block {
            stmts: Vec::new(),
            tail: Some(call),
        },
        span(0, 10),
    );
    b.finish(block)
}

/// The dispatch table with only the impl settled (no inline shape) — the
/// ordinary via-trait channel.
fn dispatch_only() -> MethodImpls {
    let mut t = MethodImpls::new();
    t.insert(method_span(), IMPL_FN);
    t
}

/// The dispatch table with the direct-to-instruction inline leaf recorded
/// alongside the impl — the shape the driver settles for a one-leaf primitive
/// impl.
fn dispatch_inline() -> MethodImpls {
    let mut t = dispatch_only();
    t.insert_inline(method_span(), LEAF_FN);
    t
}

fn try_lower(hir: &Body, method_impls: &MethodImpls) -> ck_lower::floor_ir::Body {
    lower_body_full(
        hir,
        &TypeckResults::default(),
        "{ a.add(b) }",
        ListMethods::default(),
        &[],
        &VariantFacts::default(),
        &ck_lower::layout::RecordLayouts::default(),
        (None, None),
        &GenericStamps::default(),
        method_impls,
        &RaiseFacts::default(),
        ArenaFacts::default(),
        SupervisorFacts::default(),
        ck_lower::TestFacts::default(),
        ck_lower::LoopFacts::default(),
        &ck_lower::StateFacts::default(),
        SchedulerFacts::default(),
    )
    .expect("the resolved method call lowers")
}

/// Whether the lowered body calls `target` directly (a `Call` whose callee `Ref`
/// resolves to it).
fn calls(floor: &ck_lower::floor_ir::Body, target: FnId) -> bool {
    floor.iter().any(|e| match &e.kind {
        ExprKind::Call { callee, .. } => matches!(
            floor.expr(*callee).kind,
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(f))) if f == target
        ),
        _ => false,
    })
}

/// Whether any reference to `target` survives anywhere in the lowered body.
fn references(floor: &ck_lower::floor_ir::Body, target: FnId) -> bool {
    floor.iter().any(|e| {
        matches!(
            e.kind,
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(f))) if f == target
        )
    })
}

/// With the inline leaf settled, the resolved `a.add(b)` emits the LEAF directly
/// (codegen folds it to one `iadd`) and NO reference to the one-instruction impl
/// fn survives — the hot-loop `call` is gone.
#[test]
fn a_one_leaf_impl_inlines_to_the_leaf_at_the_call_site() {
    let floor = try_lower(&add_call_hir(), &dispatch_inline());

    assert!(
        calls(&floor, LEAF_FN),
        "the inlined call targets the floor leaf directly (codegen folds it to one op)"
    );
    assert!(
        !references(&floor, IMPL_FN),
        "no reference to the one-instruction impl fn survives the inline"
    );
}

/// Without an inline leaf (a via-trait impl — a multi-op body), the ordinary
/// monomorphized `Call` to the impl fn stands, unchanged by the inline law.
#[test]
fn a_via_trait_impl_keeps_its_ordinary_call() {
    let floor = try_lower(&add_call_hir(), &dispatch_only());

    assert!(
        calls(&floor, IMPL_FN),
        "the non-inlinable impl keeps its direct Call to the impl method"
    );
    assert!(
        !references(&floor, LEAF_FN),
        "no leaf is fabricated when the driver settled no inline shape"
    );
}
