# Redesign lists, and the generics under them

`ckc` implements "a list" several times over. Three sources decide an
element's layout, three paths lower an index read (one of them guarded),
`len` lives in three places, and a list reserves three different amounts.
The paths agree only on the value, two words `(position, len)` from
`Types.ck:93`. The result is a stream of one-off failures and a class of
silent wrong answers. This plan consolidates onto one representation, one
receiver and one store, then deletes the rest.

A great list needs generics that work, and they do not: stamping per type
works through one channel only, a free fn called with a turbofish. Method
calls, effect operations, generic layouts, lambdas and list patterns were
never wired. The G phases fix that underneath the list phases.

Sources: the collections review and the generics review of 2026-09-29, and
what phase 1's first attempt measured. The reviews' probes ran on a binary
built before `634e05c5`, so a phase re-measures before it trusts one.

## Order

Phases run in this order, one at a time, each merged before the next starts:

R1, G0, G1, G2, G5a, G8, R2, 1, G3, 3, 4, 5, G4, 6, 7, G5b, G6, G7, 8, 9, 10, 15,
11, 12, 13, 14, I1.

G5a comes before 1 because phase 1's element-generic impls (R10) need the
method channel to stamp. G3 needs 1's type-argument key. G4 is the law of
phase 5 applied to every frame-shaped value. G7 needs 4 and 6.

## How this file works

One phase is one commit, with `./scripts/test.sh` green. When a phase lands,
its section is deleted and one line goes under Done: the number, the name,
what actually landed, and the short hash. Numbers never change; gaps are
correct. What a phase teaches about a later one is written into that later
phase, not into the Done line.

A phase that finds a silent wrong answer pins it as a cell that arrives WORKS
in the same commit. `BROKEN_CELL_COUNT` only goes down.

## Done

- [x] **2. The index bound folds both ways.** E0756 folds the index through `known_int`, so a const, arithmetic or a negative index is refused below zero and at or past `size`; the literal-only reader is deleted. `6789b424`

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
| R8 | appending | decided at phase 13 from the Laws, after 10 lands | |
| R9 | Map and Set | decided at phase 14, after lists are one path | |
| R10 | how one list method serves every element | element-generic impl heads, `impl<T> Collection<List<T, n>, T>`, stamped per element with the stride folded to a literal; a generic-element row and a concrete row for one trait and head are E0709 together, so a probe hits at most one row | Law 1, a hand-written stride per element is a number nobody proved; replaces ch.7 "No blanket impls" for element types (owner, 2026-09-29) |
| R11 | do arguments pin type parameters | yes, one direction: parameter types unify against argument types, never against the result; the turbofish stays for result-only parameters | Law 2, trait methods already pin from operands (owner, 2026-09-29; reverses `plan.md` §5) |
| R12 | what a `Fn` parameter is | a stamp-key slot: the argument is a named fn or a lambda capturing only compile-time names; `f(x)` in a stamp is a direct call | ch.7 "No dynamic dispatch"; Law 5, a bounded call tree has no pointer calls |
| R13 | `<n: Size>` on a fn | refused at typecheck; a size comes from a parameter's `.size` or a `Size` parameter | Law 2; ch.5 already says there are no size binders on a fn |
| R14 | a list pattern's rest binder | `rest` is `List<T, N - fixed>`; E0702 against `List<T, N>` is correct | Law 4, `.size` must not lie |

## Quality bar, for every phase

- One mechanism per act. A phase that adds a path without deleting the one it
  replaces is not done.
- Dead code goes in the phase that makes it dead.
- File and function caps hold (`architecture` target, R4); split, never
  allow-list.
- Every behavioural claim in `docs/` touched by the phase is re-marked in the
  same commit, with a fixture.
- If the cpu-guard hook blocks the rotating-mask recipe, run exactly the
  fallback command the hook prints.
- `CELL_COUNT` and `BROKEN_CELL_COUNT` move with a dated paragraph in
  `ck_driver/tests/capability/ledger.rs`.

## 1. Dispatch sees the element type

The only class of defect that type-checks and answers a wrong number.
Re-measured at `cc886cf0` on a fresh build: `drop(1)` and `tail` on
`List<byte, 16>` answer 0 for 2; `a ++ b` on two `List<byte, 2>` answers 0 for
4; `drop(1)` on `List<P, 4>` of `P { a, b }` reads `d[0].a` as 10, the
neighbouring field. Every element that is not 8 bytes is hit. Needs G5a.

- [ ] `coherence_key.rs:84-104`: `slot_key` discriminates type arguments, not
      only `ConstValue::Tag`. `ProjectCoherenceTable::decide` and `impl_of`
      (`coherence.rs:112`, `:217`) probe with the same key.
- [ ] `impl_conformance.rs:279-284`: a bare `List` in a method signature no
      longer conforms to any `List<…>`.
- [ ] R10: element-generic impl heads (the binder list `lift/binders.rs:50`
      already reads for impl nodes), E0709 between a generic and a concrete
      row. `List.ck`'s impls become one element-generic impl per trait; the
      stride is folded per stamp. Delete the per-element duplication and the
      hard-coded 8 in `List.ck:133-138` and `Prelude.ck:552`.
- [ ] `docs/07-traits.md` "What is not here": "No blanket impls" becomes the
      R10 rule, with a fixture.
- [ ] Cells, WORKS: drop and tail on bytes answer 2, concat on bytes answers
      4, drop on records reads `a`. `collection_len_on_a_non_int_element_list`
      stays WORKS, now through the generic impl.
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
      The write guard's capacity (`MutList::capacity`, `list_len.rs`, from R1)
      is computed separately today as `bound.unwrap_or(count)` in
      `mut_lower.rs`; make it the same one number the reservation uses, read
      once off the type, and delete the fallback.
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
- [ ] A read's receiver reads `len` (`index_receiver`) before
      `lower_element_read` lowers the index, so an index expression that
      appends to the same `let mut` list is guarded against the length from
      before the append: on `let mut xs: List<Int, 4> = [40]`,
      `xs[{ xs[1] with mut 2; 1 }]` raises (exit 101) where it should read 2
      (measured at R1). R1 fixed the write path's order (index, value, `len`,
      guard; cell `list_store_evaluates_its_index_then_its_value`); the read
      needs the same: bind the index, then read `len`. Pin it with a cell.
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
- [ ] Two traits are named `Collection`: `Types.ck:42` (`<T, size: Size>`) and
      `List.ckh:77` (`<C, T>`), resolved first-declared-wins
      (`ck_hir/src/leaf.rs:328`), and a duplicate trait name across modules
      raises nothing (`ck_resolve/src/lib.rs:341`). Keep one, delete the
      other, and refuse the duplicate.
- [ ] E0756 reads the index through `known_int` (phase 2), which folds an
      operator only when its node types as the word `Int`
      (`known_value.rs:70`). Once the slot is `usize`, `xs[K - 1]` stops
      folding and E0756 goes silent on it: the fold must take the index's
      `usize` arithmetic too, one frame, not a second reader.
- [ ] Under R4 `xs[0 - 1]` is a known -1 that does not fit `usize`.
      `list_index_below_zero` and `list_element_store_below_zero_refuses`
      then answer E0764 or E0756, never both: pick the one code by Law 2 and
      move the cells. `list_index_below_zero_at_run_time` passes an `Int`
      parameter as the index and becomes E0702; rewrite it or retire it with
      the `docs/03-types.md` sentence it backs ("a negative index the
      compiler does not know is past the length").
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

## 13. An append verb

`xs[xs.len()] with mut v` names an index to mean "append". Decide from the
Laws once phase 10 has settled `++`, then deliver it.

## 14. Map and Set

`Types.ck:94-95` declare them with no representation, literal or impl, and no
cell exists. Candidate: a sorted bounded array over the list descriptor, no
new layout, exact STEP count. Decide after phase 10, then deliver.

## 15. One list path, machine-enforced

Nothing stops a second list path from growing back.

- [ ] An `architecture` rule: only the list-lowering module emits list element
      loads, stores and `len` reads; a second site fails the target.
- [ ] The `architecture` target joins `./scripts/test.sh`, so the rule is a
      gate and not a hope. Every existing failure is fixed first, including
      `lower_provider_fn` (phase 12).
- [ ] `./scripts/test.sh` green.

## R1. The write guard knows the capacity

A quality review of the merged `634e05c5` found a memory-safety hole: the
write guard checks `i <= len` and never `i < N` (`list_len.rs:110-112`,
`list_slot.rs:367-372`). With a run-time index at `len == N`, `xs[N] with mut
v` appends one slot past the reservation and grows `len` to `N + 1`, so later
reads past the buffer pass `i < len`. Independent of every other phase; it
survives phase 5, which moves `len` but not what the guard compares.

- [ ] The write guard is `i <= len && i < N`, `N` from the binder's type
      (`list_bound_of_ty`); refusing raises `IndexBound::WritePastLength`.
- [ ] `grow_on_append` (`list_len.rs:163`): one `len + zext(idx == len)`
      ScalarOp instead of a three-block diamond per store.
- [ ] `list_slot.rs:370`: lower the stored value before reading `len`.
- [ ] Cells: an append in a `while` loop one past `N` raises; an append in one
      `match` arm only, then `len` read after the merge. The two
      `_is_trappable` cells match the raise's variant, so a wrong raise fails
      them.
- [ ] A `ck_lower` unit test for `IndexUnguarded`, twin of
      `while_without_the_bounds_unit_is_an_honest_error`.
- [ ] Stale names and comments: `bounds_facts` docs (`lower.rs:115`,
      `entry.rs:102`), `arena_fn` → `stdlib_fn` (`arena.rs:121`),
      `armed()`/`with_index()` (`bounds_facts.rs:44`, `:54`), "three users"
      (`list_slot.rs:7-11`), the literal `1` at `list_len.rs:182`, and one `len`
      repr for both `list_len.rs:122` and `grow_on_append`.
- [ ] `./scripts/test.sh` green.

## R2. The exact fold, cleaned

The same review of `1d5d77c7`: right design, three defects.

- [ ] `bounded_eval_model.rs:632`, `:637`: no heap allocation per arithmetic
      leaf; stack arrays. `Floor::address_at` gets its unsigned repr and the
      either-reading fallback goes, so the line-10 "never wraps" comment is
      true.
- [ ] Fold each literal once: one `Span → Result<i64, FoldRefusal>` map feeds
      both `add_fold_overflow_refusals` (`literal_lex.rs:267`) and
      `build_typed_literal_map` (`literal_claims.rs`); delete the second walker.
- [ ] `Types.ck:503`: `DataSize` folds in `u64`. E0758 names the leaf that
      overflowed, not the claimed type. Move the `datasize_literal_*` cells to
      the real `u64` edge.
- [ ] `ishl` at compile time: decide, from `Floor.ck`, whether shl is exact or
      a bit op, and make the evaluator match the binary.
- [ ] Split `bounded_eval_model.rs` (754 LOC) and `lower/error.rs` (525 LOC).
- [ ] Cells: an overflowing literal in a `test fn` under `ckc test`;
      `exact_fold_tests` gain `sdiv` by zero, unsigned `ineg`, negative shift.
- [ ] `./scripts/test.sh` green.

## I1. One integer semantics

Arithmetic has four semantics: codegen wraps (`format.rs:235`, `:245`),
`const_eval::fold_opcode` wraps and saturates (`const_eval.rs:495-497`), the
bounded evaluator is exact, `ck_resolve::fold_arith` checks. Law 2 says one.
After R2.

- [ ] Decide from the Laws what run-time overflow is (Law 4: a refusal, never a
      wrap), then route every compile-time fold through one exact fold and make
      codegen agree.
- [ ] `./scripts/test.sh` green.

## G0. The truth pass

Claims that contradict delivered behaviour, and one re-marking. Independent.

- [ ] `docs/03-types.md:548-560` teaches `fn sum<n>(…)` and `explore::<n - 1>`
      with no mark; they are refused under R13. Rewrite to the bound-free
      spelling.
- [ ] `list_fn_map`'s comment says `Fn(A) -> B` does not parse; `List.ck` says
      `++` is E0728 and a slot write is unwritable. Correct both.
- [ ] `list_rest_binder_narrows_the_bound` → WORKS at `typecheck: E0702` (R14),
      `BROKEN_CELL_COUNT` − 1.
- [ ] `./scripts/test.sh` green.

## G1. Lambdas become HIR

A lambda falls to `ExprKind::Unsupported` (`ck_resolve/src/lower/mod.rs:167`)
and types as `Ty::Unknown` (`check.rs:597`), so its body is never checked:
`apply((n: Int) => true, 32)` with `f: Fn(Int) -> Int` type-checks clean.

- [ ] `ExprKind::Lambda`, typed `Ty::Fn`, body checked against the parameter.
- [ ] Cell: the p01 program refused at typecheck, WORKS.
- [ ] `./scripts/test.sh` green.

## G2. The fn size binder is refused

`<n: Size>` on a fn draws no variable (`signature.rs:287-292`), nothing keys
or pins it (`total::<3>(xs)` is E0708 "provides 0 type arguments"), and the fn
lowers as a plain fn. Applies R13.

- [ ] Typecheck refuses a size binder on a fn, naming `.size` and `Size`
      parameters as the spelling.
- [ ] `List.ck`'s five helpers rewritten bound-free (`acc: List<Int, xs.size>`).
- [ ] `const_generic_fn_call` → WORKS as the refusal, `BROKEN_CELL_COUNT` − 1.
      Re-measure the `list_fn_*` cells.
- [ ] `./scripts/test.sh` green.

## G3. Layouts are keyed by instantiation

Payload and record layouts are keyed by `TypeId` alone (`maps.rs:236`, `:276`,
`:323`; `record_abi.rs:52-58`), so `Option<Int>`, `wrap::<Int>(42)` and a
returned `Box<Int>` are refused. Needs 1.

- [ ] Layout and ABI tables keyed by the instantiated type, reusing phase 1's
      type-argument key.
- [ ] Cells from the review's p05, p11, q12, each `runs: 42`. `list_fn_at`,
      `head`, `last` should flip; re-measure `contains`.
- [ ] `./scripts/test.sh` green.

## G4. One `let mut` store

`let mut` has three hand-coded shapes (`mut_lower.rs:147-203`); a union or an
`Option` is `MutLocalShape`. Phase 5's law for every frame-shaped value.
Needs 5.

- [ ] Any frame-shaped value is a `let mut` through the record path.
- [ ] Cells: `let mut o: Option<Int>` and `let mut` of a monomorphic union.
      Re-measure `list_fn_find`, `index_of`.
- [ ] `./scripts/test.sh` green.

## G5a. The method channel stamps

Trait and method calls resolve on the unstamped template: a `Var` receiver
gets `impl_id: None` (`method_call.rs:665`), the stamp clones it
(`stamp.rs:39`), the dispatch table skips it (`mono.rs:180`), and impl-head
instantiations are computed and dropped (`check.rs:96-118`). Across modules
the raw template is lowered (`cross_module.rs:378`).

- [ ] The stamp key carries impl-head and method-level arguments; coherence
      re-runs per stamp for symbolic receivers.
- [ ] Delete the source-text scrape in `settle_pinned_trait_calls`
      (`mono.rs:305`).
- [ ] `cross_module.rs` gets the same unstamped-template guard as
      `user_fns.rs:320-331`.
- [ ] `bounded_generic_dispatch_does_not_lower`,
      `impl_method_signature_size_param` → WORKS, `BROKEN_CELL_COUNT` − 2.
      New cells from q14 and q16. The `size_param_in_a_method_signature_refuses`
      fixture flips; `docs/05-control.md` re-marked.
- [ ] `./scripts/test.sh` green.

## G5b. Effect operations resolve before stamping

`OpDispatch` binds operations in codegen (`ck_codegen/src/resolution.rs:342`),
after LC6, so a template provider reached through dispatch is
`monomorphize: UnstampedTemplate` and an operation answering a `List` does not
lower (`tests/examples/reading_files/trap.md`).

- [ ] Operation dispatch moves into the driver before LC6.
- [ ] Cells: the `reading_files` provider shape; an operation answering a list.
- [ ] `./scripts/test.sh` green.

## G6. `Fn` parameters are stamped

Applies R12. Needs G1 and G5a.

- [ ] A `Fn` argument is a stamp-key slot; a lambda lifts to a synthetic
      `FnId`; `f(x)` in the stamp is a direct `Call`.
- [ ] `list_fn_type_spelling`, `reduce`, `sum`, `all`, `any` → WORKS.
      `fn_type_param_names_a_handler` → WORKS with its rationale rewritten;
      `fn_type_as_record_field` refused at typecheck.
- [ ] `./scripts/test.sh` green.

## G7. List patterns lower

No lowering arm for list patterns (`ck_lower/src/lower/match_test.rs:347`), so
`[v, ..rest]` and every recursive list fn stop at `UnsupportedMatch`. Needs 4
and 6.

- [ ] A list pattern lowers as a length test, a guarded element read and a
      tail view.
- [ ] `list_cons_match_arm` and a bound-free `fn rec<8>` over `[v, ..rest]`
      → WORKS. `reverse`, `map`, `filter` follow; `zip` is re-measured.
- [ ] `./scripts/test.sh` green.

## G8. Arguments pin type parameters

Free-fn calls are turbofish-only (`generic_call.rs:8`, `:59`): `id(42)` is
E0706 and E0722, two codes for one cause, while trait methods pin from
operands. Applies R11. Needs G5a.

- [ ] Parameter types unify against argument types, one direction; the
      turbofish remains for result-only parameters.
- [ ] Cell: `id(42)` runs 42. One diagnostic when nothing pins.
- [ ] `./scripts/test.sh` green.
