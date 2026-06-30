# F1 — Floor IR scaffold

| | |
|---|---|
| **Phase** | Foundation — lowering pipeline |
| **Order** | 1 |
| **Status** | ✅ landed — `ck_lower` crate, `floor_ir` types + `lower_body`, two goldens (see [`00-lowering.md`](00-lowering.md)) |
| **Depends on** | — (first lowering slice) |
| **Front-end prerequisite** | N6 (HIR body lowering, landed) + TY2 (synthesis-only typing, landed); R1 quality gate (architecture rules) |
| **Landed-mechanics doc** | `00-lowering.md` (written when this slice lands) |

The first lowering slice: stand up the [Floor IR](README.md#the-floor-ir) and a stub `HIR → Floor IR` pass that walks a literal-returning function body. Part of the [lowering pipeline](README.md).

## Goal

1. **Floor IR types.** A new crate `ck_lower` introduces `floor_ir::Body`, `floor_ir::Expr`, `floor_ir::Stmt`, mirroring [`ck_hir::Body`](../../../src/rust/crates/ck_hir/src/expr.rs) shape-for-shape. The two IRs are deliberately near-identical at F1; later slices add the *desugarings* that justify the separate IR (defer-wrapping at F5/F6, match decision trees at F3-bindings, closure capture lowering at F4-calls, monomorphization at TY/effect interleave).
2. **The lowering pass.** `lower_body(hir: &hir::Body, types: &TypeckResults) -> floor_ir::Body` walks the HIR root and produces a structurally-equivalent Floor IR `Body`. At F1, this is a near-identity transformation: `Lit → Lit`, `Block → Block`, etc. Spans transfer node-for-node so error reporting blames source.
3. **Floor IR side-tables.** Like `TypeckResults` for the type checker, lowering writes per-node info into side-tables (initially: source span, computed type). Floor IR nodes stay immutable after the pass; downstream passes (F2's Cranelift emit) read the side-tables.
4. **The lowering crate's place in `EXPECTED_GRAPH`.** `ck_lower` depends on `ck_hir`, `ck_types`, `ck_span`. Registered in `crates/ck_driver/tests/architecture.rs` per the R1 quality gate.

## Gating fixture

`literal_returns.cktest` — `fn answer() -> Int { 42 }` lowers to a Floor IR `Body` whose root is an `Expr::Lit(Lit::Int)` with the source span of `42`. The side-table records `Int` against that node. No diagnostic, no behavior — just "the IR exists and walks the body without losing information."

A second fixture, `literal_arith.cktest`, exercises `fn five() -> Int { 2 + 3 }` lowering to a `Expr::BinaryOp` whose operands are `Lit::Int` nodes, preserving spans. Still pre-Cranelift; this is purely the IR pass.

Goldens under `tests/lowering/`, mirroring `tests/resolve/`.

## Scope

- **In:** the `floor_ir` module (types + builder); the `lower_body` pass for the F1 frame (Lit, BinaryOp, UnaryOp, Block, Ref, Call, Unsupported — exactly what HIR currently has); the side-tables (span + type); the `EXPECTED_GRAPH` registration; the two gating fixtures.
- **Out:** any *desugaring* — match decision trees (F3-bindings), defer wrapping (F5-unhappy or F6-raise), closure capture (F4-calls), monomorphization (TY-driven, interleaved). F1 establishes the *pass*; later slices fill it in.
- **Out:** Cranelift integration — F2 takes the Floor IR and emits a binary. F1 stops at "Floor IR exists."

## Blocked on

Nothing on the design — Floor IR's shape mirrors HIR's, which is landed. The pass is a recursive walk, the simplest a typed IR allows.

## Locked stance

- **Floor IR is a separate IR**, not a mutable in-place transformation of HIR. HIR stays immutable after `ck_resolve` produces it; the type checker writes to its side-table; the lowering writes a fresh tree. This preserves the "two trees coexist" pattern ([[project_owned_hir_lowering]] but extended one stage further): CST = what we wrote, HIR = how it resolves, Floor IR = how it lowers, Cranelift IR = how it runs. Each tree has a stable consumer.
- **The pass is per-function, parallelizable.** Same property as the type checker. No global state, no cross-function dependencies at F1.
- **Span propagation is invariant.** Every Floor IR node carries the source span of the HIR node it lowered from. Synthesized nodes (added by later desugarings) inherit the span of their nearest source ancestor.

## Open

- **Floor IR side-table shape.** F1 stores span + type. Later slices may add: monomorphization key, closure capture indices, decision-tree shape. Decide per-slice as they arise.
- **`ck_lower` vs reusing `ck_eval`.** The existing `ck_eval` crate (tree-walker) is being retired. F1 could land alongside it (introduce `ck_lower`, keep `ck_eval` until F2 fully replaces it) or replace it in one move (delete `ck_eval`, land `ck_lower`). The first is safer; the second is cleaner. Pick at landing time based on what the test corpus needs.
