//! Gating goldens for the **`FS7a`/`FS7b` supervisor special forms**
//! (`supervisor_lower`): an armed [`SupervisorFacts`] desugars the four
//! `Supervisor` intrinsic calls at the call site — `dispatch(behavior)` into
//! LC7's `CallIndirect` (plus the LC10 post-call raise check),
//! `adopt(region)` / `evict()` into a `Store` on the current-arena cell
//! (the arena cell's [`ExprKind::CellBase`]), `raise_word(offset)` into a
//! `Load` of one raise-cell word (the raise cell's [`ExprKind::CellBase`],
//! `FS7b`) — while the inert
//! default leaves every call an ordinary `Call` (the pre-slice honest shape
//! codegen then rejects).

use ck_hir::{Body, BodyBuilder, ExprKind as HirExprKind, FnId, ItemRef, LocalId, Resolution};
use ck_span::{BytePos, FileId, Span};
use ck_types::TypeckResults;

use ck_lower::floor_ir::{ExprKind, StmtKind};
use ck_lower::{
    ArenaFacts, GenericStamps, ListMethods, RaiseFacts, SupervisorFacts, VariantFacts,
    lower_body_full,
};

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

/// The wired special-form ids the driver would locate in the live stdlib.
const DISPATCH: FnId = FnId(10);
const ADOPT: FnId = FnId(11);
const EVICT: FnId = FnId(12);
const RAISE_WORD: FnId = FnId(13);

/// The armed table under test — the four wired special-form ids.
fn armed() -> SupervisorFacts {
    SupervisorFacts::armed(DISPATCH, ADOPT, EVICT, RAISE_WORD)
}

/// `{ dispatch(behavior); }` — a call to the dispatch form with the behavior
/// handle in `LocalId(0)` (the `run` parameter).
fn dispatch_call_hir() -> Body {
    let mut b = BodyBuilder::new();
    let callee = b.alloc(
        HirExprKind::Ref(Resolution::Item(ItemRef::Fn(DISPATCH))),
        span(2, 10),
    );
    let arg = b.alloc(
        HirExprKind::Ref(Resolution::Local(LocalId(0))),
        span(11, 19),
    );
    let call = b.alloc(
        HirExprKind::Call {
            callee,
            args: vec![arg],
        },
        span(2, 20),
    );
    let block = b.alloc(
        HirExprKind::Block {
            stmts: vec![ck_hir::Stmt {
                kind: ck_hir::StmtKind::Expr(call),
                span: span(2, 21),
            }],
            tail: None,
        },
        span(0, 23),
    );
    b.finish(block)
}

fn lower(hir: &Body, facts: SupervisorFacts) -> ck_lower::floor_ir::Body {
    lower_src(hir, facts, "{ dispatch(behavior); }")
}

fn lower_src(hir: &Body, facts: SupervisorFacts, src: &str) -> ck_lower::floor_ir::Body {
    try_lower_src(hir, facts, src).expect("lowers")
}

fn try_lower_src(
    hir: &Body,
    facts: SupervisorFacts,
    src: &str,
) -> Result<ck_lower::floor_ir::Body, ck_lower::LowerError> {
    lower_body_full(
        hir,
        &TypeckResults::default(),
        src,
        ListMethods::default(),
        &[],
        &VariantFacts::default(),
        &ck_lower::layout::RecordLayouts::default(),
        (None, None),
        &GenericStamps::default(),
        &ck_lower::MethodImpls::default(),
        &RaiseFacts::default(),
        ArenaFacts::default(),
        facts,
        ck_lower::TestFacts::default(),
        ck_lower::LoopFacts::default(),
        &ck_lower::StateFacts::default(),
        ck_lower::SchedulerFacts::default(),
    )
}

/// Armed: `dispatch(behavior)` desugars to a `CallIndirect` on the lowered
/// handle under the no-arg `Unit` signature, followed by the post-call raise
/// check (a behavior may raise) — and no ordinary `Call` survives.
#[test]
fn armed_dispatch_desugars_to_call_indirect_with_post_call_check() {
    let hir = dispatch_call_hir();

    let floor = lower(&hir, armed());

    let indirect = floor
        .iter()
        .find_map(|e| match &e.kind {
            ExprKind::CallIndirect { sig, args, .. } => Some((sig.clone(), args.len())),
            _ => None,
        })
        .expect("an armed dispatch lowers to CallIndirect");
    assert!(
        indirect.0.params.is_empty() && indirect.0.ret.is_none() && indirect.1 == 0,
        "the hoisted behavior's ABI is the no-arg Unit signature"
    );
    assert!(
        !floor
            .iter()
            .any(|e| matches!(e.kind, ExprKind::Call { .. })),
        "no ordinary Call survives the desugar"
    );
    // The post-call raise check touched the raise cell (LC10's shape).
    assert!(
        floor.iter().any(|e| matches!(&e.kind, ExprKind::CellBase { symbol, .. } if *symbol == ck_lower::raise_cell::SYMBOL)),
        "dispatch carries the sanctioned post-call raise check"
    );
    assert!(
        floor.iter().all(|e| e.span.start < e.span.end),
        "projection: every desugared node stays spanned"
    );
}

/// Inert (the default): the call stays an ordinary `Call` — nothing desugars
/// when the closure ships no live `Supervisor.ck` (the pre-armed probes).
#[test]
fn inert_facts_leave_the_call_an_ordinary_call() {
    let hir = dispatch_call_hir();

    let floor = lower(&hir, SupervisorFacts::default());

    assert!(
        floor
            .iter()
            .any(|e| matches!(e.kind, ExprKind::Call { .. })),
        "the inert table keeps the ordinary Call"
    );
    assert!(
        !floor
            .iter()
            .any(|e| matches!(e.kind, ExprKind::CallIndirect { .. })),
        "nothing desugars without the driver's facts"
    );
}

/// `{ adopt(region); evict(); }` — the two cell-form calls, the region handle
/// in `LocalId(0)`.
fn adopt_evict_hir() -> Body {
    let mut b = BodyBuilder::new();
    let adopt_callee = b.alloc(
        HirExprKind::Ref(Resolution::Item(ItemRef::Fn(ADOPT))),
        span(2, 7),
    );
    let region = b.alloc(HirExprKind::Ref(Resolution::Local(LocalId(0))), span(8, 14));
    let adopt_call = b.alloc(
        HirExprKind::Call {
            callee: adopt_callee,
            args: vec![region],
        },
        span(2, 15),
    );
    let evict_callee = b.alloc(
        HirExprKind::Ref(Resolution::Item(ItemRef::Fn(EVICT))),
        span(17, 22),
    );
    let evict_call = b.alloc(
        HirExprKind::Call {
            callee: evict_callee,
            args: vec![],
        },
        span(17, 24),
    );
    let block = b.alloc(
        HirExprKind::Block {
            stmts: vec![
                ck_hir::Stmt {
                    kind: ck_hir::StmtKind::Expr(adopt_call),
                    span: span(2, 16),
                },
                ck_hir::Stmt {
                    kind: ck_hir::StmtKind::Expr(evict_call),
                    span: span(17, 25),
                },
            ],
            tail: None,
        },
        span(0, 27),
    );
    b.finish(block)
}

/// Armed: `adopt(region)` / `evict()` each desugar to one `Store` at offset 0
/// on the current-arena cell (`CellBase`) — adopt stores the lowered region
/// handle, evict a zero.
#[test]
fn armed_adopt_and_evict_store_the_arena_cell() {
    let hir = adopt_evict_hir();

    let floor = lower(&hir, armed());

    let stores: Vec<_> = floor
        .blocks()
        .iter()
        .flat_map(|blk| &blk.stmts)
        .filter_map(|s| match &s.kind {
            StmtKind::Expr(e) => match &floor.expr(*e).kind {
                ExprKind::Store {
                    addr,
                    offset: 0,
                    value,
                } if matches!(&floor.expr(*addr).kind, ExprKind::CellBase { symbol, .. } if *symbol == ck_lower::arena_cell::SYMBOL) => Some(*value),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let [adopt_value, evict_value] = stores.as_slice() else {
        panic!("adopt + evict each lower to one arena-cell store, got {stores:?}");
    };
    assert!(
        matches!(
            floor.expr(*adopt_value).kind,
            ExprKind::Ref(Resolution::Local(LocalId(0)))
        ),
        "adopt stores the lowered region handle"
    );
    assert!(
        matches!(
            &floor.expr(*evict_value).kind,
            ExprKind::Const(ck_lower::floor_ir::ConstVal::Int { bits: 0, .. })
        ),
        "evict stores a zero (clears the cell)"
    );
}

/// `{ raise_word(<offset>) }` — the `FS7b` value form: the offset literal's
/// span points at the digits in `src`, exactly as the real surface lowers.
fn raise_word_call_hir(arg: HirExprKind, arg_span: Span) -> Body {
    let mut b = BodyBuilder::new();
    let callee = b.alloc(
        HirExprKind::Ref(Resolution::Item(ItemRef::Fn(RAISE_WORD))),
        span(2, 12),
    );
    let arg = b.alloc(arg, arg_span);
    let call = b.alloc(
        HirExprKind::Call {
            callee,
            args: vec![arg],
        },
        span(2, 16),
    );
    let block = b.alloc(
        HirExprKind::Block {
            stmts: vec![],
            tail: Some(call),
        },
        span(0, 18),
    );
    b.finish(block)
}

/// Armed: `raise_word(40)` desugars to a `Load` of the raise cell
/// (the raise cell's [`ExprKind::CellBase`]) at the literal offset — a value, no ordinary
/// `Call`, no store.
#[test]
fn armed_raise_word_loads_the_raise_cell_word() {
    let hir = raise_word_call_hir(HirExprKind::Lit(ck_hir::Lit::Int), span(13, 15));

    let floor = lower_src(&hir, armed(), "{ raise_word(40) }");

    let offset = floor
        .iter()
        .find_map(|e| match &e.kind {
            ExprKind::Load { addr, offset, .. }
                if matches!(&floor.expr(*addr).kind, ExprKind::CellBase { symbol, .. } if *symbol == ck_lower::raise_cell::SYMBOL) =>
            {
                Some(*offset)
            }
            _ => None,
        })
        .expect("an armed raise_word lowers to a raise-cell load");
    assert_eq!(offset, 40, "the load reads the literal cell offset");
    assert!(
        !floor
            .iter()
            .any(|e| matches!(e.kind, ExprKind::Call { .. })),
        "no ordinary Call survives the desugar"
    );
    assert!(
        floor.iter().all(|e| e.span.start < e.span.end),
        "projection: every desugared node stays spanned"
    );
}

/// A computed (non-literal) offset is an honest shape error — the cell is
/// never addressed dynamically.
#[test]
fn raise_word_rejects_a_non_literal_offset() {
    let hir = raise_word_call_hir(
        HirExprKind::Ref(Resolution::Local(LocalId(0))),
        span(13, 15),
    );

    let err = try_lower_src(&hir, armed(), "{ raise_word(xx) }")
        .expect_err("a computed cell offset must not lower");
    assert!(
        matches!(err, ck_lower::LowerError::SupervisorShape(_)),
        "the honest shape error names the supervisor form, got {err:?}"
    );
}
