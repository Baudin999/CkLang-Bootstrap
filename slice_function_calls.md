# slice_function_calls.md — the runbook for slice 5 (function calls)

The orchestrate-ready implementation plan for **plan.md slice 5**. There is no
leaf for this slice; the law it realizes is `plan_values_02.md` §4/§4a (the
value-type ABI). This file is the *how* — file-anchored. Paths are relative to
`src/rust/crates/`.

**REVISED 2026-07-16 (owner-approved).** The original runbook's "what already
exists" section was measured false in dispatch: records do **not** flatten to
word lists anywhere today — they cross the `fn` boundary as one frame
base-pointer word. The slice is therefore **split in two sub-slices, landed
back-to-back** (FC-a records, FC-b unions), and the steps below are rewritten
from the measured state. The values-V4 slice (`String<N>` collapse) rides
**after FC-a** — its `(position, len)` rep needs FC-a's generic word-list law.

## Goal

A bounded POD crosses a `fn` boundary **by value, as its ordered word sequence**
(Cranelift multi-value), strict-in / strict-out. Selection is on **shape/width,
never a type name**. A scalar is the one-word degenerate case.

**The load-bearing model (owner, 2026-07-10): functions have a stack; only actors
have `state`/arena.** A `fn`'s parameters, locals, and returns cross **by value**
— no language-level pointers, no borrowing (the lifetime *is* the stack). The
register-vs-return-area spill for a wide POD is **Cranelift's own machine-ABI
concern**, invisible to CkLang.

## Owner decisions — resolved (do not re-open)

1. **Return convention: Cranelift multi-value, by value. The arena-copy return
   path (`lower_union_return`) is DELETED** (in FC-b), not preserved — the
   C-pointer antipattern this slice refutes.
2. **No language-level word ceiling / no arena spill.** Cranelift handles the
   register-vs-return-area split at the machine level.
3. **Nested records flatten fully** into the ordered word sequence (recurse
   through nested record fields), not one level.
4. **(2026-07-16) Boundary pack/unpack, not a record-local rework.** Inside a
   body a record local keeps today's representation — a frame base pointer, with
   projections lowering to `Load(Ref(base), offset)` (`record_lower.rs`). That
   base pointer is a lowering-internal machine artifact (a stack address),
   invisible to the language, exactly like Cranelift's own spills. Only the
   **boundary** changes: the caller flattens the frame to the field words; the
   callee repacks incoming words into a fresh frame. Reworking record locals to
   inline word lists was considered and declined — nothing in the locked law
   forces it, and its blast radius (construction, projection, `with`-update)
   buys no language-visible difference.
5. **(2026-07-16) FC-a and FC-b land back-to-back**, before values-V4. In the
   one-commit gap between them, mixed-union returns stay on the old
   `lower_union_return` arena path — an owned divergence that FC-b deletes; it
   never ships past the pair.

## Depends on

- **Slice 4 (values_02) Steps 1–4** — hard; landed. Consumes the record→word
  layout law (`RecordLayout` / `FieldSlot`, `ck_lower/src/layout.rs`) and the
  bounded-POD / `2^k` bucket. **Not** dependent on the trait/operator slices
  (6–7): the multi-value ABI needs no trait dispatch and adds no floor leaf.

## The measured state (verified 2026-07-16 — trust this over memory)

- **A record is a frame base pointer, one word.** `lower_let_binder`
  (`ck_lower/src/lower/record_lower.rs`) binds the base and sets
  `local_words.insert(local, 1)` (`:314`, `:344`; `:496` for the `with`-update
  base). The layout is tracked per-local in `record_locals`
  (`Rc<RecordLayout>`); field access lowers to `Load(Ref(base), offset)`.
- **A record call argument is that one pointer word.** `lower_call_expr`
  (`ck_lower/src/lower/payload_lower.rs:~146`) lowers args with plain
  `lower_expr`; only mixed unions get `copy_union_frame` (which itself returns
  a single arena base-pointer word). `emit_arg`/`emit_local_arg`
  (`ck_codegen/src/value.rs:~454/:512`) push a `Ref(Local)`'s words verbatim —
  a String local genuinely holds two words and flattens; a record local holds
  one pointer word.
- **`abi_types(ty, pointer, leafs)`** (`ck_codegen/src/user_fn.rs:91`) sees only
  `&ck_hir::LeafReprs` (the threaded-snapshot precedent to follow) and has the
  blanket `Ty::Nominal { .. } | Ty::Unknown => Ok(vec![pointer])` (`:119`) plus
  the `other => Err("...outside the S1/FS4 frame...")` arm (`:120–122`), with
  the "Record params are NOT in the S1/FS4 frame" comments (`:~88`, `:~118`).
- **There is no `Ty::Nominal → RecordLayout` resolver.** The closest,
  `record_plan` (`ck_driver/src/compile/raise.rs:277`), is driver-side (has
  `interner` + `field_types`), Int/String-only, and does **not** recurse into
  nested records.
- **`lower_union_return` is at `ck_lower/src/lower/payload_lower.rs:230`**
  (called from `entry.rs:~179` on every body return) — *not* in `user_fns.rs`.
  It copies the callee frame into the arena and returns one base-pointer word.
  `copy_union_words`/`union_width_of` are shared with the MA2a **argument**
  copy path (`copy_union_frame`).
- **`is_scalar_return`** (`ck_driver/src/user_fns.rs:~396`) blankets
  `Ty::Nominal | Ty::Unknown => true` and admits unions whose members are all
  bare; the multi-word-return refusal (`:~296–303`) is its only caller.
- **`union_copy_run.rs`** (`ck_driver/tests/`) is a passing end-to-end corpus
  test of the mixed-union arena-copy return (`tests/corpus/union_copy/`).
- Return-side wiring points: `ReturnMode::ValueWord`
  (`ck_lower/src/lib.rs:~358`), `emit_user_call_value` single-result assertion
  (`ck_codegen/src/user_fn.rs:~339`).

## FC-a — records cross by value

**ADD (one generic law; zero per-name arms):**

- **A1 — the layout resolver.** Generalize the driver's `record_plan` shape
  into one generic, **recursive** `Ty::Nominal → Rc<RecordLayout>` law: any
  nominal whose `TypeId` has record fields resolves to ordered `FieldSlot`s;
  a nested record field flattens into its own fields' slots (owner decision 3);
  a leaf scalar field takes its `LeafReprs` repr. Built where `interner` +
  `field_types` live (the driver/settle layer), snapshotted into a
  **`RecordLayouts` table keyed by `TypeId`** and threaded to `ck_lower` +
  `ck_codegen` exactly as `LeafReprs` already is. Shape data keyed by
  `TypeId` — never by name.
- **A2 — `ValueRepr::Record(Rc<RecordLayout>)`** (`ck_lower/src/layout.rs`,
  `ValueRepr` at `:106`): `word_count` = the layout's flattened word total;
  `repr_types` (`ck_codegen/src/value.rs:~50`) maps each slot to its
  `clif_type`.
- **A3 — the ABI consumes the law.** `abi_types`: a `Ty::Nominal` with a
  `RecordLayouts` row returns its ordered word list; a nominal **without** a
  row (a floor handle — `Region`, `Handle<T>` — or a leaf newtype) stays one
  word as today. The `other => Err` arm and the blanket die (see KILL).
- **A4 — caller flattens.** A record-typed argument emits one `Load` per
  flattened slot off the frame base (extend `emit_arg`/`emit_local_arg` for a
  `Ref(Local)` whose local is a record: the word list, not the base).
- **A5 — callee repacks.** `bind_params`: a record param receives its N words,
  allocates a fresh frame (the same construction machinery record literals
  use), stores the words, binds the base pointer, and registers the layout in
  `record_locals` so projections work unchanged.
- **A6 — returns are symmetric.** Callee: `Return` of a record loads the slots
  and returns the word list (`ReturnMode` gains the multi-word case);
  caller: `emit_user_call_value` collects `fb.inst_results(call)` and repacks
  into a fresh frame, binding base + layout.

**KILL (grep-proven by the orchestrator):**

- `user_fn.rs:119` `Ty::Nominal { .. } | Ty::Unknown => Ok(vec![pointer])`
  blanket (replaced by the law; `Unknown`/row-less handling stays one word but
  the *record* blanket is gone) and `:120–122` `other => Err("...S1/FS4
  frame...")`.
- The `:~88`/`:~118` "records are NOT in the S1/FS4 frame" defensive comments.
- `user_fns.rs:~296–303` multi-word-return refusal + `is_scalar_return`
  (orphans entirely — the refusal is its only caller).

**Gates (error-level):**

1. **Unit test** beside `scalar_params_cross_as_their_genuine_cranelift_width`
   (`user_fn.rs:~354`): a multi-field POD's `abi_types`/`ret_types` == its
   `RecordLayout` slot reprs, in order — including one nested-record case.
2. **Corpus run**: a `fn` taking AND returning a 2+-word record by value,
   round-tripped end-to-end in the `ck` container.
3. **Forbidden-branch arch-test** (`ck_driver/tests/architecture/main.rs`): the
   ABI path (`user_fn.rs` / `value.rs`) contains no string-literal type-name
   match — selection stays on shape/width. (The condemned `str_abi_word`
   selectors at `call.rs:~226/:243` belong to slice 1 — allow-list with the
   owning-slice justification, don't delete here.)
4. **LoC caps** (`architecture/main.rs:~490` file cap 594, `:~515` fn cap 72):
   ratchet or hold; never raise silently — a cap that can only pass by being
   raised is a stop-and-report.

## FC-b — unions cross by value (lands immediately after FC-a)

**ADD:**

- **B1 — the union word law.** A mixed union's crossing shape is `tag word +
  payload words padded to the widest variant` — computed from the settled
  union facts (`variant_facts`/`union_size`, `TypeId`-keyed), snapshotted and
  threaded beside `RecordLayouts`. An all-bare union stays its one tag word.
- **B2 — both directions.** Arguments: `copy_union_frame`'s arena copy is
  replaced by the flattened word list. Returns: the callee returns the word
  list; the caller repacks into its own frame. Symmetric with FC-a.

**KILL (grep-proven):**

- `lower_union_return` (`payload_lower.rs:230`) and its `entry.rs:~179` call —
  the arena-copy return path dies.
- `copy_union_frame` + the now-orphaned `copy_union_words`/`union_width_of`
  (delete the whole dead subtree).

**Gates:** `union_copy_run.rs` + `tests/corpus/union_copy/` keep passing
**unchanged** (same observable, new mechanism — the by-value proof); the
forbidden-branch arch-test extends to ban the deleted symbols
(`banned_token_violations` walker); caps ratcheted as in FC-a.

## Definition of done (per `plan_execution.md` §6, per sub-slice)

FC-a: A1–A6 land; the 692-suite is green; the FC-a KILL-list is gone; gates
1–4 present and passing. FC-b: B1–B2 land; the union arena path is gone; the
suite (incl. `union_copy_run`) is green; the extended arch-test passes. Both
commits on `wip_v2`, back-to-back, before values-V4 dispatches.
