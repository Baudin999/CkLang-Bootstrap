# Handoff — CkLang root re-architecture (`wip_v2`)

A transition document for the next agent picking up the "root goes live" work.
State as of commit `2a2f6b4`.

## The four questions, answered

### 1. Can we parse `Floor.ck`?
**Yes, fully, except `fn tick`.** `Floor.ck` is *live* in the corpus today (commit
`2a2f6b4`): the scalar leaves, `usize`/`Region`/`Handle`, memory ops, syscalls, and
every `intrinsic.<op>` body parse, type-check, and *emit* — verified by a
`floor_arith` program calling `Floor::iadd/imul/isub/ineg` that returns 42. The one
hole is `fn tick(handler, interval)` — the **untyped `handler`** parameter
(E0032/E0019); it is commented out in the live copy, pending `Function<Ret>`.

### 2. How far is `Types.ck`?
**Not started; it does not parse.** Authored at repo root, never injected. A parse
check today fails on:
- **const-params** `<size: Size>`,
- the locked **same-name-by-arity** rule (`newtype String<size>` + `type String =
  String<64>` → E0304 duplicate),
- **newtype-alias-to-tuple-with-`composes`** (`= (| … |) composes …` → E0013),
- **trait/impl** surface (E0046).

These are values+traits-slice features. `Types.ck` is effectively downstream of the
whole value/trait tier.

### 3. Why `Alloc.ck` before `Types.ck`?
Because `plan.md` orders Alloc (slice 3) before values/Types (slice 4), on the
premise "Alloc depends only on Floor." **That premise is wrong.** `Alloc.ck` needs
cross-module construction, the `Region` record ABI, and the tuple ABI — all
Types/values/module-system machinery. The error was following the plan's root-first
merge past this inversion. **Types + the three foundations should precede Alloc.**

### 4. The module system (settled direction from the owner, 2026-07-11)
- **`import`** — cross-module use of **public** items only (those exposed through the
  `.ckh` header). This is what lets `mod Alloc` construct `Floor`'s `Region`.
  "Cross-module construction is an unsolved gap" was wrong — it is `import`.
- **`open A::B`** — resolves/opens a namespace. **Namespaces map to folder
  structure**: `/A/B/{mod Foo}` → after `open A::B`, every mod in `A::B` is usable.
- **Tuple lowering should never have been deferred** — it is a foundation, not a
  `TupleUnsupported` stub.
- This module-system design is **not in the docs yet**; it should land in the
  appropriate `plan_*`/`docs` (soll) before it is built, not just here.

## Commits on `wip_v2` (in order)

| commit | what | trust |
|---|---|---|
| `c0d0fa2` | drop `dead_code = "deny"` (temporary, owner-sanctioned; **re-enable + sweep after slice 8**) | ok |
| `c72b829` | four grammar forms: attr-block newtype, alias newtype, enumerated `where`, opcode-in-body | ok |
| `8415d62` | LeafRepr foundation (inert) — **committed on `cargo build` alone; was RED on arch R3/R4** | distrust |
| `9b9e66c` | repaired R3/R4 (split `leaf.rs`, extracted `alloc_newtype`) | ok |
| `0e12311` | Stage G: `Tuple (| |)` structural type + `= expr` fn body — **tuple *lowering* deferred as `TupleUnsupported`; must be completed** | partial |
| `2a2f6b4` | Stage A1: `Floor.ck` live; intrinsics keyed off the **body opcode** via a `Format` strategy enum; end-to-end `floor_arith` test | ok |

## Shortcuts & their debt
- **`dead_code` gate off** — the automated forcing gate is disabled; manual
  grep-verification substitutes. Re-enable + sweep after slice 8. Real weakening
  meanwhile.
- **`8415d62` red commit** — process failure (built, didn't test). Lesson applied
  since: verify **exit code + arch R1–R4** on every commit. **Re-verify any "green"
  with full `cargo test --workspace` exit code.**
- **Tuple lowering deferred** (`TupleUnsupported`) — should be completed.
- **Two intrinsic mechanisms coexist** — new opcode membership (Floor.ck) + old
  `(module,op)` `is_registered_intrinsic` (Memory/Sys). Must collapse to one when
  Memory/Sys die.
- **Held-alias ratchet** — `Int`/`Float`/`Size` (+`String`/`EmptyString`) kept as
  residual `Ty::Primitive`; the collapse is deliberately partial; `Ty::Primitive`
  not deleted.
- **`Floor.tick` omitted** from the live corpus copy (injected ≠ authored).
- **`Convert` (ireduce/sextend/uextend)** emitter is an honest `Unsupported` — needs
  the values-slice second turbofish.
- **16-leaf shadow** — `primitive_from_name` (`lift.rs:270`) still maps scalar names
  to `Ty::Primitive`; a scaffold for Stage B, not final.

## Honest review — solid vs. expedient
- **Solid & worth keeping:** the `Format` strategy emitter (`ck_codegen/src/format.rs`)
  — opcode-format-driven, no name→opcode table, exercised end-to-end. The grammar
  layer (four forms + tuple + `= expr`). The LeafRepr law (`ck_hir`
  `register_leaf`/`well_known_scalar`/`leaf_repr` + resolve hook) — the one generic
  scalar law, ready for Stage B.
- **Expedient, wants sharpening:** tuple *lowering* (deferred → complete it); the
  coexisting dual intrinsic mechanisms (unify); the `Floor.X`-dot-vs-`Floor::X`-path
  mismatch — **the authored `.ck` files use `.` for module members, but only `::`
  resolves today** (dot = field access, E0301). Reconcile as part of the
  module-system work.

## Remaining work — corrected order
1. **Doc the module system** (`import` public/header; `open A::B` folder-namespace)
   into the soll.
2. **Foundations:** complete **tuple lowering** (positional word-sequence +
   multi-value ABI); **`import`/`open`**; the **two-word `Region` record ABI** (fields
   through syscalls/`handle_at`/`load`/`store`).
3. **`Types.ck` live** (before Alloc): const-params, same-name-by-arity `String`,
   alias-to-tuple+`composes`, transparent `Int`≡`i64` alias expansion.
4. **Stage B — `Ty::Primitive` collapse:** 16 leaves → nominals via LeafRepr; with
   Types live, `Int`/`Float`/`Size` collapse too → full `Ty::Primitive` deletion
   (remove the shadow).
5. **Stage A2:** `Alloc.ck` live (now that `import` + record/tuple ABI exist); delete
   `Memory.ck`/`Sys.ck`; shrink `is_registered_intrinsic` to the condemned compounds;
   rewire callers.
6. **Stage C:** three error-level arch-tests (`intrinsic.*` confined to `Floor.ck`;
   registry closed 1:1 + allow-list; closed leaf set).
7. **After slice 8:** re-enable `dead_code = "deny"` + sweep.

## Anchors for the next agent
- Grammar accessors: `NewtypeDecl::{is_leaf,leaf_size,leaf_signed,leaf_float,alias_target}`,
  `FnDecl::{intrinsic_opcode_span,intrinsic_arg_list,body}` (`ck_syntax`).
- Scalar law: interner `LeafRepr`/`register_leaf`/`well_known_scalar`/`leaf_repr`/`is_leaf`
  (`ck_hir/src/leaf.rs`) + resolve hook `alloc_newtype` (`ck_resolve/src/lib.rs`).
- Emitter: `ck_codegen/src/format.rs` (`Format` strategy, `classify(op)`);
  `emit_machine_op` (`call.rs`), `syscall_by_opcode`/`is_machine_opcode` (`resolution.rs`).
- Collapse targets: `Ty::Primitive` (`ck_types/src/ty.rs:23`), `primitive_from_name`/shadow
  (`lift.rs:270`), `Primitive` enum (`primitive.rs`), by-name codegen
  `ScalarTy::from_primitive`/`::clif` (`ck_lower/src/layout.rs:151`/`:180`).
- Intrinsic registry: `is_registered_intrinsic` (`ck_resolve/src/intrinsics.rs:43`) —
  currently coexists (opcode membership + Memory/Sys names).
- Finding: `Floor.X` (dot) → E0301; only `Floor::X` resolves as a module member.

## State
Clean tree at `2a2f6b4`, verified green: `cargo fmt --check` ✓ · `cargo clippy
--all-targets -- -D warnings` 0 ✓ · `cargo test --workspace` exit 0 ✓ · arch R1–R4 ✓.
`dead_code = "deny"` is temporarily off (re-enable after slice 8).

Pick-up order: **foundations → Types → collapse → Alloc → arch-tests**.
