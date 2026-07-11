# slice_operators.md — the runbook for slice 7 (operators + the parser engine)

The orchestrate-ready implementation plan for **plan.md slice 7**. Its law is
[`plan_operators.md`](plan_operators.md). This slice **also owns the parser-engine
rework** (owner kept it here, not split out). Paths relative to
`src/rust/crates/`.

## Goal — nothing about an operator lives in Rust

The operator **symbol set, precedence, and trait binding** all come from
`Operators.ck` (there is **no associativity** — owner 2026-07-11). Rust keeps only
the generic Pratt loop and a content-free
"which characters can form an operator glyph" lexical class. The parser is
**already** a Pratt precedence-climbing engine (`ck_parser/src/expr.rs:133`
`parse_expr(min_bp)`) — this is **table-extraction, not an engine rewrite**.

## Owner decision — resolved (the bootstrap: content-driven, 4-phase)

**Pipeline order (owner, 2026-07-10): lex → parse operators → parse the rest →
run.**

1. **Lex** everything (incl. `Operators.ck`) into tokens. Operator glyphs are
   tokenized by **maximal-munch over a fixed punctuation character class** — `++`
   is one glyph-run token, `+ +` is two — with **no precedence and no validity
   judgment**. The character class is lexical mechanism (like "a digit forms a
   number"), **not** operator content.
2. **Parse operators** — read `Operators.ck`'s `operator` declarations with the
   fixed declaration grammar (their headers use no user operators; bodies are plain
   `Trait.method(a, b)` calls — nothing circular), building the table
   `glyph → { fixity, precedence, trait-method }` (no associativity).
3. **Parse the rest** — the Pratt engine runs fed by that table. A glyph-run with
   **no declaration** (`^`) is a hard parse error.
4. **Run** — resolve → lower → codegen unchanged.

**Recorded consequence (a real tokenization edge, for the corpus tests):**
maximal-munch means `a +-b` written tight is the glyph-run `+-` and errors; `a + -b`
with a space adds `-b` to `a` (unary minus). Fixed-operator-set languages dodge
this; a content-driven set inherits it. Not a defect — a documented edge.

## Owner decisions — recorded (confirm before the relevant step)

1. **`&&` / `||` — RESOLVED: declared in `Operators.ck` with an `if` BODY, no trait
   and no desugar-tag** (matching root `Operators.ck:189-197` and `plan_operators.md`
   §4). Their body is literally `if a then b else false` / `if a then true else b`, so
   they desugar to an ordinary `if` expression and **lower through the normal
   `if`-lowering** (a `Branch` + merge block) — short-circuit falls out because an `if`
   evaluates only its taken branch. This means there is **no Rust carve-out at all**:
   `hir::BinOp` is eliminated **entirely** (including `AndAnd`/`OrOr`), and
   `lower_short_circuit` (`binop_lower.rs:73`) **dies too** — the `if`-lowering
   supersedes it. (This replaces the earlier "keep `lower_short_circuit`, shrink
   `BinOp` to `AndAnd`/`OrOr`" recommendation, which contradicted the leaf.)
2. **`infix`/`prefix`/`postfix` + field labels (`precedence`/`trait`) — keyword vs
   contextual identifier** (RESOLVED: **contextual**, owner 2026-07-11 — the reserved
   surface is deliberately minimal; there is no `associativity`/`left`/`right`/`none`
   to reserve, so only `precedence` and `trait` remain). Reserving
   them may break existing corpus identifiers; **contextual** (only
   special inside an `operator` decl) to keep the reserved surface minimal.

## Depends on

- **Slice 6 (traits)** — hard. The desugar target is `impl Add<Int> = Floor.iadd`
  with coherence-unique `(Trait, T)` resolution. `plan_traits` §5 states the
  `binop_lower` arms die *in this slice*, once slice 6 has landed the impls.
- **Slice 1 (intrinsics)** — the impl bodies bottom out in `Floor.*`.
- **`trait:` witness-param generics** (Step 5) — confirm the traits slice delivers
  the witness-parameter/trait-dispatch machinery the `operator` body and the
  operator's genericity over `T` need; it does not exist in resolve today.

## Current state (anchored)

- **Pratt engine (keep):** `parse_expr(min_bp)` at `expr.rs:133`.
- **Hard-coded table content to MOVE to `Operators.ck`:** `infix_binding_power()`
  (`expr.rs:647–670`, e.g. `Star|Slash|Percent => (50,51)`, `Plus|Minus => (40,41)`),
  `infix_node_kind()` (`:696`), the prefix/tier constants `NEG_BP`/`BANG_BP`/
  `NOT_BP`/`TYPE_TEST_BP`/`WITH_BP` (`:645`, `:673–687`), prefix dispatch in
  `parse_primary` (`:284–289`).
- **`operator` is NOT a keyword and the decl does not parse today** — absent from
  `ck_lex/src/keywords.rs`; no `Operator` `SyntaxKind`; no top-level dispatch arm
  (`ck_parser/src/lib.rs:333–353`); no `operator_decl.rs`. Entirely new surface.
- **`Operators.ck` is authored** (all infix/prefix decls present) but referenced by
  **no** Rust — a pure spec today. Nothing to *add*; it must be *loaded and
  consumed*.
- **The arms that die:** `lower_binary_expr` (`binop_lower.rs:36`), `lower_binary`
  (`:176`), the `folded` match (`:206–219`), `scalar_binop` (`:344`), helpers
  `is_int_typed`/`is_string_typed`/`is_scalar_typed`/`distinct_scalar_cmp_ty`/
  `float_operand_ty` (`:233–309`); `bin_op_of_token` + `lower_binary` in
  `ck_resolve/src/lower/operators.rs:18`,`:79`; the transitional
  `ExprKind::BinaryOp` codegen arm at `ck_codegen/src/value.rs:159` (+ `assert.rs:104`);
  `hir::BinOp` (`ck_hir/src/expr.rs:71`) is **deleted entirely — `AndAnd`/`OrOr`
  included** (`&&`/`||` become `if`-body operators, `plan_operators.md` §4/§5).
- **Also dies:** `lower_short_circuit` (`binop_lower.rs:73`, dispatched at `:49`) —
  the `&&`/`||` operator bodies desugar to ordinary `if`s and lower through the normal
  `if`-lowering, so the special short-circuit arm is superseded (decision 1).

## Steps (ordered, anchored)

- **Step 1 — lexer.** Add `operator` (and contextual `infix`/`prefix`/`postfix` +
  the field labels — owner decision 2) to `ck_lex/src/keywords.rs`; add
  `SyntaxKind::Operator` (+ `OperatorDecl`, `OperatorFixity` nodes). Ensure operator
  glyphs tokenize by **maximal-munch over the fixed punctuation class** (content-free).
- **Step 2 — parser decl.** New `ck_parser/src/operator_decl.rs` + a dispatch arm in
  `parse_top_level_items` (`lib.rs:333`), modeled on `trait_decl.rs`/`fn_decl.rs`.
  Parse the labeled block, params, `-> Ret`, and the `= trait.method(...)` body.
- **Step 3 — the operator-table settle + phase order (the crux).** After lexing,
  parse `Operators.ck` with the fixed decl grammar, derive
  `glyph → { fixity, precedence, trait-method }` (no associativity), and thread it
  into `parse_expr`, **replacing** `infix_binding_power`/`infix_node_kind`/the prefix
  constants (`expr.rs:645–701`). `l_bp`/`r_bp` are computed from `precedence` **alone**
  — **every** infix operator gets equal binding power on both sides, so a
  same-precedence chain refuses re-entry and is a parse error (the §2 no-associativity
  rule, universal). Undeclared glyph-run → parse error.
- **Step 4 — resolve/desugar.** Redirect an operator application to its trait method
  (`trait.method(a, b)`), resolving the unique `(Trait, T)` impl — replacing
  `bin_op_of_token`/`lower_binary` (`ck_resolve/src/lower/operators.rs`). Uses the
  witness-param mechanism from slice 6.
- **Step 5 — KILL the arms.** Delete the `binop_lower.rs` arms (`:176–358`), the
  helpers above, **and `lower_short_circuit` (`:73`)**; **delete `hir::BinOp`
  entirely — `AndAnd`/`OrOr` included** (`ck_hir/src/expr.rs:71`), since `&&`/`||` are
  now `if`-body operators (Step 4 desugars them to `if` expressions); delete the
  `value.rs:159` transitional arm and `assert.rs:104`. The dead-code gate forces the
  tail.

## Arch-tests (mandatory, error-level — none exist today)

1. **§6.1 — no hard-coded operator in the compiler.** No operator symbol/precedence
   table in `ck_parser`, and **no `hir::BinOp` arm at all** in `ck_lower` — **no
   allow-list, not even `AndAnd`/`OrOr`**: `&&`/`||` reach machine code through an
   `if` (`plan_operators.md` §4/§6.1), so the whole enum is gone. A surviving
   `BinOp::Add =>` *or* `BinOp::AndAnd =>` is a build failure.
2. **§6.2 — no `operator` decl enumerates operand types** (operand-set is emergent,
   `plan_operators` §3a).

## Conformance corpus (`.ck` / `.cktest` goldens, `plan_operators` §7)

Positive rows asserting the exact `Floor` leaf each operator reaches; negative rows:
`"a" + "b"` (String is not `Add`), `u8 + u16` (strict boundary), `a == b == c`
(`none`-assoc parse error), and **delete the `+` declaration → `1 + 2` is a
lex/parse error** (proves the symbol set is content-driven).

## Definition of done (per `plan_execution.md` §6)

Operators resolve only through `Operators.ck` + trait impls; no operator precedence
or symbol lives in Rust; the `binop_lower` arms and the arithmetic `BinOp` variants
are gone (dead-code gate green); both arch-tests present and passing; the
conformance corpus (incl. the delete-the-decl negative) is green; the 692-test
suite is green.
