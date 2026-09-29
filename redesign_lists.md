# Redesign lists

`ckc` implements "a list" several times over. Three sources decide an
element's layout, three paths lower an index read (one of them guarded),
`len` lives in three places, and a list reserves three different amounts.
The paths agree only on the value, two words `(position, len)` from
`Types.ck:93`. The result is a stream of one-off failures and a class of
silent wrong answers. This plan consolidates onto one representation, one
receiver and one store, then deletes the rest.

Source: the collections review of 2026-09-29. Its probes ran on a binary
built before `634e05c5`, so a phase re-measures before it trusts one.

## How this file works

One phase is one commit, with `./scripts/test.sh` green. When a phase lands,
its section is deleted and one line goes under Done: the number, the name,
what actually landed, and the short hash. Numbers never change; gaps are
correct. What a phase teaches about a later one is written into that later
phase, not into the Done line.

A phase that finds a silent wrong answer pins it as a cell that arrives WORKS
in the same commit. `BROKEN_CELL_COUNT` only goes down.

## Done

## Rulings

Each is forced by the Laws unless marked OWNER. The owner may veto any of
them; a veto rewrites the phases that cite it.

| # | question | ruling | forced by |
|---|---|---|---|
| R1 | how much a list reserves | its type's `size` × stride, everywhere: literal, `let`, `let mut`, field, state, payload | Law 4, declared == actual; the sizer (`arena_size/calc.rs:284`) and ch.3 already say N |
| R2 | where a mutable list's `len` lives | in memory, word 1 of the descriptor, like a mutable record's fields | Law 2, one store for local, field, state and payload |
| R3 | `let ys = xs` of a `let mut` list | a copy into `ys`'s own reservation | Law 4, a write to `xs` showing through immutable `ys` is a quiet lie |
| R4 | the type of `len` and of an index | `usize` for both; an integer literal coerces into the index slot; a negative index cannot be written | Law 4, the guard stops reading a signed index as unsigned |
| R5 | what a String is | a list of `byte` on the one path; raw `List((| p, l |))`/`String((| … |))` construction only in stdlib units, guarded `len ≤ size` | Law 2, one path; Law 4, `Types.ck:238` narrows without a check today |
| R6 | what `for` walks | any collection value, bounded by its type's `size`; a range with a run-time endpoint stays refused | Law 1 |
| R7 | `++` | reserves `sa + sb` from the result type, copies `len × stride`, never calls `mmap` | Law 1, `Alloc::os_acquire` in `Prelude.ck:552` is unpriced memory |
| R8 | appending | OWNER. Today `xs[xs.len()] with mut v`. Phase 13 asks | |
| R9 | Map and Set | not before lists are one path. Phase 14 asks | |

## Quality bar, for every phase

- One mechanism per act. A phase that adds a path without deleting the one it
  replaces is not done.
- Dead code goes in the phase that makes it dead.
- File and function caps hold (`architecture` target, R4); split, never
  allow-list.
- Every behavioural claim in `docs/` touched by the phase is re-marked in the
  same commit, with a fixture.
- `CELL_COUNT` and `BROKEN_CELL_COUNT` move with a dated paragraph in
  `ck_driver/tests/capability/ledger.rs`.

## 1. Dispatch sees the element type

The only class of defect that type-checks and answers a wrong number. The
coherence key is the head constructor only, so the `List<Int, n>` impls serve
`List<byte>` at a hard-coded stride of 8: `Sliceable::drop(1, xs)` on
`List<byte, 16>` then `d[0]` answers 9, not 2; `a ++ b` on two `List<byte, 2>`
then `c[3]` answers 0, not 4. Independent of every other phase.

- [ ] `ck_types` `coherence_key.rs`: the key carries the element type argument.
- [ ] `ck_types` `impl_conformance.rs:271`: compare type arguments whenever the
      impl states them, not only when both sides carry them.
- [ ] `Types.ck:42`: `trait Collection` gains its element parameter, so
      `impl Collection<List<Int, n>, Int>` stops putting `Int` in the `size`
      slot. Update every impl and call site.
- [ ] `List.ck:133-138`, `Prelude.ck:552`: stride-free methods become generic
      over the element; stride-dependent ones get one impl per element type,
      or refuse at coherence when none exists. No hard-coded 8.
- [ ] New cells, WORKS: drop on bytes answers 2, concat on bytes answers 4.
      `collection_len_on_a_non_int_element_list` stays green.
- [ ] `./scripts/test.sh` green.

## 2. The index bound folds both ways

Small and independent. E0756 reads only decimal literals
(`check_lit.rs:282-298`), so `xs[k]` with a const `k` past the bound and
`xs[0 - 1]` are not refused.

- [ ] `check_lit.rs`: E0756 goes through `known_int` (`known_value.rs:43`) and
      refuses below zero as well as at or past `size`.
- [ ] `list_index_below_zero` becomes WORKS at `typecheck: E0756`;
      `BROKEN_CELL_COUNT` − 1. New cell: a const index past the bound.
- [ ] `docs/03-types.md`: the claim citing `list_index_below_zero` as delivered
      becomes true; check its wording.
- [ ] `./scripts/test.sh` green.

## 3. The element layout comes from the type

`plan_shape` (`list_lower.rs:241`, `:381`) takes the layout from the first
literal element, and `bind_list_local` (`list_slot.rs:326`) overwrites the
type's seed (`seed_lists`, `list_lower.rs:430`) with it. So `[]` has no layout
and `let mut xs: List<Int, 4> = []; xs[0] with mut 40;` stops at
`lower: ListLayout`. Applies R1.

- [ ] `list_lower.rs`, `list_slot.rs`: the layout is `seed_lists`' answer from
      the declared type, always. Delete `ListShape::Empty` and the first-element
      planning.
- [ ] `lower_list_buffer` (`list_lower.rs:224`) reserves `size × stride` for
      every list binding (R1), not the literal's element count (`:244`).
- [ ] `list_index_into_an_empty_literal` → `runs: 101`;
      `positional_tuple_list_element_index_read` and
      `let_mut_list_local_from_a_call_does_not_lower`: re-measure and move.
      New cell: empty `let mut` then append then read back.
- [ ] `sizes_pin` and `frame_reconcile` targets re-pinned where R1 moves a
      frame, each pin change named in the commit.
- [ ] `./scripts/test.sh` green.

## 4. One index receiver, chosen by type

`index_receiver` (`list_slot.rs:130`) accepts only a literal or a bare local.
Every other receiver (call result, record field, nested list, message
payload, actor state) falls to the transitional `ExprKind::Index`
(`list_slot.rs:108`) and codegen `list.rs:91/333`, which has no length guard
and no wired regions, so it can only fail. Needs phase 3.

- [ ] `list_slot.rs`: the receiver is any expression of collection type; one
      `lower_element_read` for all of them, with the length guard.
- [ ] Delete `codegen/list.rs`, `ListMethods`, `ListMutate`, the mock list
      header, `emit_list_buffer`, `emit_append`, and the six
      `ListMethods::default()` driver sites.
- [ ] `list_as_record_field` → WORKS. New cells: `make()[1]`, `g.xs[2]`,
      `xss[1][0]`, `m.xs[1]` in a receive, each with a read past `len` that
      raises.
- [ ] `./scripts/test.sh` green.

## 5. A mutable list's `len` lives in memory

The hidden register key (`declare_mut_list`, `list_len.rs:46`) works for a
`let mut` local and nowhere else, so a list in a record field, actor state or
payload cannot grow, and `with mut` accepts only `local[i]`, `local.f` and
`local` (`mut_lower.rs:273-320`). Applies R2. Needs phase 4.

- [ ] The descriptor's `len` word is the one store: `let mut` locals keep it in
      the frame, like a mutable record's fields.
- [ ] `mut_lower.rs`: `with mut` accepts any place path ending in a list slot
      or a list, classified by type.
- [ ] Delete the register key in `list_len.rs` and `mut_list_value` (`:72`).
- [ ] `list_local_whole_value_rebind_does_not_lower`,
      `record_list_element_store_does_not_lower` → WORKS. New cells: append to
      actor state across two messages, append to a record field.
- [ ] `./scripts/test.sh` green.

## 6. A whole-value read of a mutable list copies

`let ys = xs` over a `let mut` list re-composes the descriptor over the same
buffer, so `xs[0] with mut 40; ys[0]` answers 40. A tail view does the same.
Applies R3. Needs phase 5.

- [ ] A whole-value read of a `let mut` list into a new binding copies
      `len × stride` into the binding's own reservation; `ckc sizes` prices it.
- [ ] `list_view_shares_the_buffer`: its rationale says a list is immutable;
      rewrite it to the rule (views of immutable lists share, reads of mutable
      ones copy).
- [ ] New cells, WORKS: `let ys = xs` then write then `ys[0]` is the old value;
      the same through a tail view.
- [ ] `./scripts/test.sh` green.

## 7. `for` walks any collection

`lower_for_list` (`loop_lower.rs:265-280`) accepts only syntactic literals, on
a comment (`:261`) that a list value carries no length, stale since the
length landed. Applies R6. Needs phase 4.

- [ ] `loop_lower.rs`: `for x in e` over any collection value, bounded by the
      type's `size`, reading through phase 4's `lower_element_read`; delete
      its own Offset+Load copy (`:335`).
- [ ] `for_over_record_list_literal` → WORKS. New cells: `for` over a local,
      over a param.
- [ ] `docs/05-control.md`, `docs/16-gaps.md`: the `for` claims are wrong
      today in both directions; rewrite them, and move or retire the
      `for_does_not_lower` fixture.
- [ ] `./scripts/test.sh` green.

## 8. `len` and an index are `usize`

`synth_index_at` (`check_lit.rs:255`) indexes any nominal type and discards
the index type (`:257`), so `xs[true]` and `g[0]` on a record type-check and
die in codegen, and `xs.len() == 3` is E0702. Applies R4.

- [ ] `check_lit.rs`: the receiver must be a collection; the index slot is
      `usize`; an integer literal coerces into it; anything else is E0702.
- [ ] `Collection::len` answers `usize` (it does) and every stdlib and corpus
      `(… .len())::Int` that fed an index goes.
- [ ] One spelling of `len`: `xs.len()` and `Collection::len(xs)` are two
      today. Pick the one the book uses, delete the other, fix the book.
- [ ] New cells: `xs[true]` and `g[0]` refused at typecheck, `xs.len() == 3`
      with a literal runs.
- [ ] `./scripts/test.sh` green.

## 9. String is a list of `byte`

Every lowering decision keys on `builder.list_id()` (`mut_lower.rs:239`,
`list_element_ty`, `seed_lists`), and `s[i]` types as `Unknown`
(`check_lit.rs:258-263`). Applies R5. Needs phases 3, 4, 8.

- [ ] String's element type is `byte`; it takes the list path by its
      representation and element type, not by name.
- [ ] Raw descriptor construction is refused outside stdlib units; inside
      them it checks `len ≤ size`. Fix `Types.ck:238`, which narrows
      `String<320>` to `String<64>` unchecked.
- [ ] `string_index_read_does_not_lower`,
      `collection_len_on_a_string_does_not_lower` → WORKS;
      `collection_at_on_a_string_does_not_lower`: re-measure.
- [ ] `docs/03-types.md` "Reading a string by byte": re-mark.
- [ ] `./scripts/test.sh` green.

## 10. `++` without `mmap`

`++` calls `Alloc::os_acquire` (`Prelude.ck:552`), which `arena_size` never
prices. Applies R7. Needs phases 3 and 5.

- [ ] The result reserves `sa + sb` from its type in the binding's frame and
      copies each operand's `len × stride`. Remove the `os_acquire` call.
- [ ] Byte and record element concat cells, WORKS; `ckc sizes` prices a concat.
- [ ] `./scripts/test.sh` green.

## 11. The examples follow

`tests/examples/compiler001` was written before these rulings and no gate
reads it.

- [ ] `compiler001`: `(… .len())::Int` goes (phase 8); name lists and emission
      re-read against phases 4 to 6.
- [ ] `./scripts/test.sh` green.

## 12. Loose ends no gate reports

- [ ] The sibling repo's `src/cklang/stdlib/Bounds.ck` needs `IndexBound` and
      its two raise functions before the next pin, or every index in `ckc.ck`
      stops at `IndexUnguarded`.
- [ ] Six uncommitted `zeroed` removals in the sibling repo's
      `tests/examples/calculator*`: owner decides commit or revert.
- [ ] `cargo test -p ck_driver --test architecture` fails R4 on
      `lower_provider_fn` (`cross_module.rs:354`, 113 lines), and
      `./scripts/test.sh` does not run it. Split the function; decide whether
      the target joins the gate.
- [ ] A raise inside a helper not in the may-raise set cannot be trapped by
      its caller (index and loop-bound raises alike). Own phase once lists
      land.

## 13. OWNER: an append verb

`xs[xs.len()] with mut v` names an index to mean "append". Options: keep it;
let `xs with mut xs ++ [v]` type-check into a same-bound slot and refuse at
run time when full; or a new verb. Nothing above waits on this.

## 14. OWNER: Map and Set

`Types.ck:94-95` declare them with no representation, literal or impl, and no
cell exists. Candidate: a sorted bounded array over the list descriptor, no
new layout, exact STEP count. Rule after phase 10.
