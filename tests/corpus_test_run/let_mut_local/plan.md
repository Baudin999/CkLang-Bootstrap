# plan.md — retire `let_mut_local/trap.md`

Turn this app from *declares-gaps* into *compiles + runs clean, asserted by a
run-gate*, then delete `trap.md`. Three slices, **zero new floor intrinsics**
(ISA leaf count unchanged — mutation is the existing `Load`/`Store` `Memory`
ops), **no ownership pass** (fenced arenas + no heap ⇒ a `let mut` scalar/POD is
sound by construction; the only check is the mutability flag in Slice 1).

Crate paths are relative to `src/rust/crates/`.

## The frame

A mutable binding is a **cell**: a base address + an offset. `with mut` =
`Store`, a read = `Load`. An actor `state` field is the `(region, field-offset)`
case; a `let mut` local is the `(local, 0)` case. This *generalizes* the one
existing store/load path — it deletes the "only state fields are mutable"
special case rather than adding a second one.

## Slice 1 — the `let mut` binding form (front-end)

`mut` is already a keyword (`SyntaxKind::Mut`). Wire the form through:

- `ck_parser/src/stmt.rs` · `parse_let_stmt`: after `let`, optionally consume a
  `Mut` token before the pattern; record it on the `LetStmt` node. (This retires
  the E0053/E0054/E0048/E0055/E0048 cascade `trap.md` currently declares.)
- `ck_hir`: the local binding carries `mutable: bool` (default `false`).
- `ck_types`: `with mut <expr>` on a `let mut` local reuses the state-field
  check verbatim — declared type checks the value, result `Unit`, existing E0702
  family. **Free negative gate:** `with mut` on a non-`mut` local is the
  compile error `syntax.md` already promises — falls out of the flag, no extra
  code.

## Slice 2 — the mutable-local cell (lowering)

`ck_lower/src/lower/state_lower.rs` already has the whole path — `state_region_addr`
even has a `StateRegion::Local(local)` arm (`local_ref`). Only the target
resolver is state-field-only:

- Give a `let mut` local an **addressable** frame slot (a memory cell, not a
  reused SSA value — the one real subtlety; `LocalSlots`/`local_words`/`local_ref`
  already exist to hang it on).
- Generalize `state_field_offset` → resolve any mutable lvalue to `(base,
  offset)`: state field → `(region, field-offset)`; `let mut` local →
  `(local_ref, 0)`.
- Route mut-local reads through `lower_state_field_read` (offset 0) and `with
  mut` through `lower_with_mut`'s existing `Store`.
- Delete the local arm of `LowerError::WithMutTarget`
  (`ck_lower/src/lower/error.rs`) — it becomes reachable-and-handled. No new
  Floor IR node, no intrinsic.

## Slice 3 — make it observable, then delete trap.md

Rewrite `Main.ck` to return the value (exit code == 6 — no Int→String formatter
needed, retiring `trap.md` gap 3):

```
fn main() -> Int {
  let mut i: Int = 3;
  i with mut 6;
  i
}
```

- Add `ck_driver/tests/let_mut_local_run.rs` (clone of `let_int_run.rs`):
  assert exit `6` + the freestanding properties (`nm -u` empty, no libc/`ck_rt`,
  low KB).
- **Delete `trap.md`.** `corpus_apps_match_their_trap_md` then requires this app
  to compile clean; the new run-gate asserts behavior — the ratchet the corpus
  README prescribes when a `trap.md` empties.

## Done when

`grep -r let_mut_local tests/corpus` has no `trap.md`; `let_mut_local_run.rs`
green (exit 6, freestanding); all four gates green, zero warnings;
`floor_isa.rs` row count **unchanged**.
