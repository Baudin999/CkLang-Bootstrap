# 00 — Lowering: landed mechanics

What the lowering pipeline actually is in the Rust bootstrap, updated as each
`F*` slice lands. The design rationale lives in [README.md](README.md) and the
per-slice spec files; this file records the shipped shape.

## F1 — Floor IR scaffold (landed)

The `ck_lower` crate stands up the **Floor IR** and the near-identity
`HIR → Floor IR` pass. It depends on `ck_hir`, `ck_types`, `ck_span`
(registered in `EXPECTED_GRAPH`, slot between `ck_load` and `ck_parser`);
`unsafe_code` is forbidden.

### The `floor_ir` types (`crates/ck_lower/src/floor_ir.rs`)

A fresh owned tree, structurally independent of the HIR (its own `ExprId`
arena), mirroring `ck_hir`'s expression shapes for the current front-end frame:

- `Expr { kind: ExprKind, span: Span }` — the projection invariant: every node
  carries the source span of the HIR node it lowered from.
- `ExprKind`: `Lit`, `Ref`, `Call`, `BinaryOp`, `UnaryOp`, `Record`,
  `FieldAccess`, `Block`, `Unsupported`. Any HIR form outside this frame
  (`match`, `with`, lists, method access, type tests) lowers to a single spanned
  `Unsupported` — the tree stays total, nothing is silently dropped.
  - `Record { fields: Vec<FieldInit> }` / `FieldAccess { receiver, field_name }`
    (slice **P2.2**): record construction + field projection. The HIR head `ty`
    is dropped — codegen computes the **static frame layout** (record size = sum
    of field sizes, compile-time offsets, `docs/impl/memory-model/arenas.md`)
    from the field order + each value's width. `FieldInit { name, value }` keeps
    only what codegen reads: the name (to match a projection to its slot) and the
    value. Emit lives in `ck_lower::codegen::record` (build into a stack slot
    reached by a base pointer, arena-placeable later; project by loading at the
    field's offset).
- `Stmt { kind: StmtKind, span: Span }` with `StmtKind`: `Let`, `Expr`,
  `Return`, `Unsupported` (the HIR's raise-handling `catch` lowers to
  `Unsupported` for now).
- `Body { exprs, root, types }` plus `BodyBuilder`. The leaf payload enums
  (`Lit`, `BinOp`, `UnOp`, `Resolution`) are re-exported from `ck_hir` rather
  than re-declared — they carry no lowering decision.

The Floor IR is a **separate** tree, not an in-place mutation of the HIR; the
HIR stays immutable.

### The `lower_body` pass (`crates/ck_lower/src/lower.rs`)

`lower_body(hir: &ck_hir::Body, types: &ck_types::TypeckResults) -> floor_ir::Body`
— a per-function, parallelizable recursive walk from `hir.root()`, with **no
global state** and **no desugaring** (`Lit → Lit`, `Block → Block`,
`BinaryOp → BinaryOp`, …). Children are lowered first, then the parent is
allocated, so ids exist before they are referenced.

A fn body's HIR root is always its `Block` (the resolver's invariant), and F1
does **not** unwrap it — unwrapping would be a desugar, which is out of scope —
so a literal-returning body lowers to a `Block` whose *tail* is the literal.

### Side-tables (mirroring `TypeckResults`)

Two per-node side-tables, both written during the walk:

- **source span** — rides on each `Expr` / `Stmt` node (the projection
  invariant), copied node-for-node from the HIR.
- **computed type** — copied from the input `TypeckResults` into the Floor IR
  body's own `types` map, re-keyed to the freshly-allocated Floor IR `ExprId`,
  read back via `Body::type_of`. In the real pipeline `TypeckResults` is total,
  so every lowered node carries a type.

### Goldens (`crates/ck_lower/tests/lowering.rs`)

Two `#[test]` fixtures build the typed HIR a real front-end run would produce
(the by-hand `BodyBuilder` style `ck_hir`'s own unit tests use) and assert the
Floor IR projection:

- `literal_returns` — `fn answer() -> Int { 42 }`: the root `Block`'s tail is
  `Lit::Int` with the source span of `42` preserved, and `Int` recorded in the
  type side-table.
- `literal_arith` — `fn five() -> Int { 2 + 3 }`: the root `Block`'s tail is a
  `BinaryOp` (`Add`) over two `Lit::Int` operands, spans preserved node-for-node
  and `Int` recorded on every node.

### Out of scope (later slices)

No Cranelift, no object emit, no running — F2 takes the Floor IR and emits a
binary. No desugarings (match decision trees, defer-wrapping, closure capture,
monomorphization). F1 stops at "the IR exists and walks the body losslessly."
