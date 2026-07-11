# slice_function_calls.md — the runbook for slice 5 (function calls)

The orchestrate-ready implementation plan for **plan.md slice 5**. There is no
leaf for this slice; the law it realizes is `plan_values_02.md` §4/§4a (the
value-type ABI). This file is the *how* — file-anchored. Paths are relative to
`src/rust/crates/`.

## Goal

A bounded POD crosses a `fn` boundary **by value, as its ordered word sequence**
(Cranelift multi-value), strict-in / strict-out. Selection is on **shape/width,
never a type name**. A scalar is the one-word degenerate case.

**The load-bearing model (owner, 2026-07-10): functions have a stack; only actors
have `state`/arena.** So a `fn`'s parameters, locals, and returns live on the
machine stack and cross **by value** — there are **no pointers in the C sense**,
no bump allocator, no heap, no borrowing/lifetimes (the lifetime *is* the stack).
A `String`'s two words `(position, len)` travel by value like any other word pair;
the `position` is a **region-relative offset** (the `plan_values_02` §4 rebase
law), not a machine address. The register-vs-return-area spill for a wide POD is
**Cranelift's own machine-ABI concern**, invisible to CkLang — so there is no
language-level pointer and no arena spill to build.

## Owner decisions — resolved (do not re-open)

1. **Return convention: Cranelift multi-value, by value. The arena-frame-pointer
   return path is DELETED**, not preserved. Today mixed-union returns are copied
   into the arena and returned as one base pointer (`ck_driver/src/user_fns.rs:407–411`,
   `lower_union_return`); that is the C-pointer antipattern this slice refutes.
2. **No language-level word ceiling / no arena spill.** Cranelift's multi-value ABI
   handles the register-vs-return-area split at the machine level. CkLang stays
   pointer-free.
3. **Nested records flatten fully** into the ordered word sequence (recurse through
   nested record fields), not one level.

## Depends on

- **Slice 4 (values_02)** — hard. Consumes the record→word-sequence layout law
  (`RecordLayout` at `ck_lower/src/layout.rs:301`, `FieldSlot` at `:288`,
  `plan_record_fields` at `:459`) and the bounded-POD / `2^k` bucket. **Not**
  dependent on the trait/operator slices (6–7): the multi-value ABI needs no trait
  dispatch and adds no floor leaf.

## What already exists (do not rebuild — no name-keyed arm to kill)

The multi-value machinery is already generic and shape-driven, gated only to ≤2
words:
- `ck_codegen/src/user_fn.rs:141` `user_fn_signature` already loops
  `abi_types(ty)?` → one `AbiParam` per word; `ret_types` (`:131`) likewise.
- `bind_params` (`:273`) walks a cursor over each param's `abi_types(...).len()`.
- `ck_codegen/src/value.rs:435` `emit_arg` flattens an argument to an ordered
  `Vec<Value>`; call sites `emit_user_call` (`user_fn.rs:297`) /
  `emit_user_call_value` (`:319`) collect one flat `arg_vals`.
- Selection is already on `Ty` variant / `ScalarTy` tag / `ValueRepr`, **never on a
  type name** — there is no `match type_name` in the ABI path to delete. (The one
  nearby name-keyed arm, `str_abi_word` on `"of_str"`/`"str_len"` at `call.rs:226`/
  `:243`, is a condemned String-selector intrinsic owned by **slice 1**, not here.)

## ADD to the `.ck` spec files

**Nothing.** This is a pure Cranelift-ABI/codegen slice — no floor leaf, no
intrinsic, no stdlib. (`plan_values_02` §4a: "No value type lowers through a
bridge… no intrinsic, no runtime helper, no floor leaf.")

## Steps (ordered, anchored)

- **Step 1 — one generic shape→word-list law.** Give `ValueRepr`
  (`ck_lower/src/layout.rs:230`, `word_count` at `:267` tops out at 2) a
  `Record(Rc<RecordLayout>)` case, or add `layout::abi_words(ty) -> Vec<ClifRepr>`
  that flattens a `RecordLayout` in field order, **recursing on nested records**.
  Extend `repr_types` (`ck_codegen/src/value.rs:50`) with the matching arm mapping
  each field slot to its `clif_type`. **One law — no per-record-name arm.**
- **Step 2 — ABI consumes the law; delete the single-word nominal assumption.** In
  `abi_types` (`ck_codegen/src/user_fn.rs:90`), replace the `Ty::Nominal { .. } =>
  Ok(vec![pointer])` blanket (`:119`) and the `other => Err(... "outside the
  S1/FS4 frame")` (`:120`) with: resolve the nominal's `RecordLayout` and return
  its ordered word list. `user_fn_signature` / `bind_params` / `ret_types` need
  **no change** — they already iterate `abi_types(...)`.
- **Step 3 — return side accepts a word list.** `emit_user_call_value`
  (`user_fn.rs:319`, single-result assertion `[value] => Ok(*value)` at `:334`) and
  the `ReturnMode::ValueWord` path (`:255`): collect `fb.inst_results(call)` into
  the caller's word list; the `Return` lowering pushes each word.
- **Step 4 — DELETE the arena-frame-pointer return path (the subtraction).**
  `ck_driver/src/user_fns.rs`: the multi-word-return refusal (`:297–304`),
  `is_scalar_return`'s blanket `Ty::Nominal | Ty::Unknown => true` (`:395`/`:398`),
  and `lower_union_return` (`:407–411`). A multi-word POD now returns by value;
  the blanket refusal and the copy-to-arena base-pointer both die.
- **Step 5 — DELETE the defensive frame-boundary comments** at `user_fn.rs:88`/
  `:120` that assert "records are NOT in the S1/FS4 frame" — the receipts of the old
  ceiling (`plan_execution.md` strict-subtraction).

## KILL (Rust shrink)

`user_fn.rs:119–122` (`Ty::Nominal => vec![pointer]` blanket + `other => Err`);
`user_fns.rs:297–304` (multi-word-return refusal); `is_scalar_return`'s blanket
Nominal/Unknown arm (`:398`); `lower_union_return` (`:407–411`). Net: the ABI
collapses to one shape→word-list law; **no new type-name/surface branch is added.**

## Arch-test / done-gate (error-level, three layers)

1. **Unit test** beside `user_fn.rs:354`
   (`scalar_params_cross_as_their_genuine_cranelift_width`): a multi-field POD's
   `abi_types`/`ret_types` == its `RecordLayout` field reprs, in order.
2. **Corpus run**: a `fn` taking **and returning** a 2+-word record by value,
   round-tripped, run end-to-end in the `ck` container.
3. **Forbidden-branch** (per `plan_execution.md` §4): assert the ABI path
   (`user_fn.rs` / `value.rs`) contains **no string-literal type-name match** —
   selection stays on shape/width. Add to `ck_driver/tests/architecture/main.rs`.
4. Watch the `ck_codegen` file-LoC cap (`main.rs:490`, currently 594) and fn-LoC
   cap (`:515`, 72): expanding `abi_types` may trip them — **ratchet, never exempt**.

## Definition of done (per `plan_execution.md` §6)

Steps 1–5 land; the 692-test suite is green; the arena-frame-pointer return path is
gone (dead-code gate green); the forbidden-branch arch-test is present and passing.
