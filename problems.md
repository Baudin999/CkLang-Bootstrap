# The BROKEN set, in dependency order

75 cells, 12 classes (`problem_*.md`). This file is the **order the
dependencies force** — not a roadmap.

**Wave 0 opened and the count went UP, 2026-08-19: 74 → 75.**
`string_char_surface` is fixed (`String::from_chars`, pure stdlib, zero Rust),
so the one cell this document called the only authorized starting point is
closed. Landing it crossed two silent miscompiles that nothing pinned, and both
are now cells: `a_union_return_from_a_bare_tail_carries_no_tag` (a union member
crossing a `fn` return carries no tag; the caller traps on the residual `ud2`
after a clean check) and `a_bare_capitalized_match_arm_is_a_catch_all_binder`
(a bare `EmptyString ->` arm binds a local instead of testing a type, returning
7 where the source says 42). Neither belongs to any of the twelve classes. That
is the honest shape of this queue: fixing a cell is also how you find the cells
nobody had written down.

§2 of `CLAUDE.md` still governs: work happens here only when `ckc.ck` needs it.
This document does not authorize speculative work. It answers a narrower
question: *when a cell is demanded, what must already be true for fixing it to
turn it green?* Fixing a cell out of order does not fail loudly — it moves the
cell from one refusal to a different refusal, spends the effort, and leaves
`BROKEN_CELL_COUNT` exactly where it was.

## 1. The dependency edges

Only edges that are **verified against source**, with the citation. Everything
else is left unstated.

| edge | evidence |
|---|---|
| `payload_layout` → **Color ×2, TimeSpan ×2** | `Types.ck:350` folds `match c.a { Some(v) -> v, None -> 0xFF }`; `Types.ck:529-530` does it four times. Debt #71 makes the captures record carry `Option<Int>`, a payload union constructed and destructured. |
| `tuples` → **Geo** | `Types.ck:467` — `from_literal(g: (\| lat: Float, latd: Char, lon: Float, lond: Char \|))` takes a named tuple AND builds one: `Geo((\| signed(…), signed(…) \|))`. |
| `tuples` → **`list_fn_zip`** | `List.ck` — `zip(other, c) -> List<Tuple<Int, Int>, n>`. The result element is a positional tuple in a list, which is `positional_tuple_list_element_index_read`. |
| `size_generics` → **`list_fn_reduce`** | `List.ck:275`, `let mut acc: Acc = init` with `Acc` a method-level param. `mut_lower.rs:140-205` admits three binder shapes (record frame, list descriptor, `Int` word); an unstamped `Acc` is none of them. |
| `closures` + `size_generics` → **`all`, `any`, `sum`** | `List.ck:264,268,292` — all three are `Foldable::reduce(…, lambda, c)`. They inherit both of `reduce`'s walls. |
| `collection_construction` → **`map`, `filter`, `reverse`, `zip`** | `List.ck:150-164` — the library's own comment: every producer is written recursively "because the right way is unwritable". |

**Edges that do NOT exist**, and are worth knowing because they let work run in
parallel:

- `list_cons_match_arm` and `list_rest_binder_narrows_the_bound` depend on
  nothing. Both are isolated probes.
- `unchecked_type_positions` depends on nothing. It is NOT "pure front end",
  though: seven of its nine cells are type-stage, but `list_index_below_zero`
  is the constant-fold path and `record_literal_field_order_is_lost_crossing_a_fn`
  is `lower_record_ctor` planning a frame from the literal's field order. The
  two cells that return a wrong number are the two outside the type stage.
- `orphan_surface_forms` depends on nothing. A parser arm and an emission.
- `reverse` and `zip` are BOTH free of closures: neither takes an `Fn`
  (`List.ck:147`, `List.ck:288`). `reverse` is still the right first producer,
  but for a narrower reason than "the only one without a closure". It is the
  only one of the four that needs nothing *beyond* the producer form. `zip`
  wants the positional tuple element as well.
- `datetime_literal_does_not_lex` needs claim-composition in the lexer, not
  payload layout. Its fold carries no `Option`, so it is the SECOND independent
  cell in the literal class, not a blocked one. §2 below used to say there was
  only one; that was wrong.

- **No cell of `collection_construction` sits behind `payload_layout`.** None of
  the six touches a payload-carrying union. `filter` returns `List<Int, n>`
  (`List.ck:244`), not an `Option`, and `find` is a cell OF the payload class
  rather than one gated by it. Both class files carried this error until
  2026-08-19 and both are corrected.

## 2. Your proposed order, and where it breaks

> literals → tuples → unchecked type positions → collection construction → closures

The instinct behind it is right — start where a CkLang author actually stands,
in the value-shaped surface. Two of the five hold. Three do not:

**`literals` first — blocked.** Four of its seven cells (Color ×2, TimeSpan ×2)
fold through `Option`. Land debt #71 first and those four move from
`codegen: Unsupported` to `lower: PayloadLayout`. Real progress, zero ratchet.
A fifth (Geo) is blocked on tuples, which you correctly placed *after* it.
**Two** of the seven are independent, not one:
`timespan_multi_group_literal_does_not_lex` (an `inner_match` fault that drops
a capture's trailing unit char) and `datetime_literal_does_not_lex` (a capture
naming another CLAIM, which is lexer work and carries no `Option`). Both can be
taken from Wave 0 onward. Only the multi-group cell folds through `Option`
afterwards.

**`tuples` second — correct, and it should be earlier.** It unblocks Geo and
`list_fn_zip` in two other classes. Move it up.

**`unchecked type positions` third — too late.** This is the only class where
the compiler *accepts* bad programs, including two live miscompiles
(`record_literal_field_order_is_lost_crossing_a_fn` returns `1` where the
source says `41`). Every wave after it is work done on top of a compiler that
lies about ordinary records. It also has no dependencies, so nothing is gained
by waiting. Move it up.

**`collection construction` before `closures` — inverted for 2 of 4.** `map`
and `filter` take `Fn` parameters, so the producer form alone leaves them on
the closure wall. `reverse` and `zip` take no `Fn`, but `zip` builds a
positional tuple element and waits on Wave 3 instead. That leaves `reverse` as
the one cell the producer form clears by itself, and the right first cell of
that class.

## 3. The order the dependencies force

Waves are ordered. Within a wave, order is free.

### Wave 0 — unblocked, hours each · 8 cells left · 75 → 67

`problem_orphan_surface_forms.md` (2) + `problem_composed_but_unimplemented.md`
(6). One of the original nine, `string_char_surface`, is closed.

Nothing blocks these and they block nothing. Five of the eight are a parser arm
or a stdlib edit.

**`string_char_surface` was the start, and it is DONE (2026-08-19).** It was
the ONE cell anywhere in the twelve class files marked as blocking `ckc.ck`
(`problem_composed_but_unimplemented.md`: "Only cell in the class that BLOCKS
`ckc.ck`; a self-hosted lexer needs it"). Under `CLAUDE.md` §2 that was the only
fact authorizing work at all. Dependency order picks the sequence once a cell is
demanded; it never supplies the demand. **With this cell closed, no cell in the
remaining 75 is on record as blocking `ckc.ck`**, so §2's demand rule now binds
on every one of them: the next fix waits for the CkLang repo to hit it. The read
half of the surface (`p.chars()`, E0728) is the natural next demand and has no
cell of its own yet.

Wave 0's other 8 cells are unchanged and remain unblocked.
`unit_literal_in_argument` is the cheapest cell on the board, needing nothing
but a parser production, and by the same rule it is the Wave 0 cell to do LAST,
because nothing asks for it.

> **Risk, flagged not resolved:** `impl Sized<List<T, n>, n>`'s body is
> `= size`, reading a head-bound type parameter as a value. That may be the
> same unstamped-parameter problem as Wave 5. Probe it before committing to the
> two `size_of` cells; if it is blocked, they move to Wave 5 and Wave 0 becomes
> 7 cells.

### Wave 1 — correctness · 9 cells · 65 → 56

`problem_unchecked_type_positions.md`.

First because it is the only class where the compiler is *wrong* rather than
incomplete, and because everything downstream is built on it. Order inside:
the record-literal field-order miscompile, then the negative index, then
name-resolve type positions, then `assignable` on `let`, then `T::M`.

> **The second slot is `list_index_below_zero`, and `CLAUDE.md` §2 names that
> exact cell as the worked example of NOT fixing it here**: "the bootstrap is
> wrong, the self-hosted compiler is already right, nobody touched Rust. That is
> the policy working, not debt being tolerated." Its position in this list is a
> statement about dependencies only. Do not read it as a licence. The cell moves
> when `ckc.ck` demands it and not before.

> Expect the count to move **up** here as well as down. Making the front end
> refuse what it used to accept will turn `runs:` outcomes into diagnostics in
> other cells. Every such cell was recording a lie; re-pinning it is the gate
> working, and `BROKEN_CELL_COUNT` may legitimately need a veto-and-raise in
> that commit.

### Wave 2 — the keystone · 11 cells · 56 → 45

`problem_payload_layout.md`.

The largest class, and it gates 4 literal cells on top of its own 11.
Corrected 2026-08-19: this used to read "4 literal cells and 2 list folds",
which double-counted `list_fn_find` (a cell OF this class) and wrongly claimed
`list_fn_filter` (a producer that never sees an `Option`). Eleven plus four is
still the widest reach on the board; it is just not fifteen plus two.

The fix is one representation, a tag word plus a payload region sized to the
widest variant, registered in `value_repr_of_ty` so `mut_lower.rs` accepts it
as a fourth binder shape (`mut_lower.rs:140-205` admits exactly three today).
Read `ck_lower/src/layout/union.rs` first. The tagged frame is already written
there and already reachable, but only for structural `Ty::Union` arms;
`ty_repr` never routes a nominal `data` union to it. See "What one fix clears"
in the class file. Start at `grammar_form_set_payload_union_does_not_lower`,
the mechanism naked, no library, no `Option`.

### Wave 3 — tuples · 5 cells · 45 → 40

`problem_tuples.md`. Unblocks Geo (Wave 4) and `list_fn_zip` (Wave 7).

### Wave 4 — literals · 7 cells · 40 → 33

`problem_literal_claims.md`. Now unblocked in both directions: Color and
TimeSpan by Wave 2, Geo by Wave 3. Debt #71 is 4 of the 7.

### Wave 5 — the stamp · 3 cells · 33 → 30

`problem_size_generics.md`. Needed by `reduce`, and therefore by `all` / `any`
/ `sum` in Wave 6. Start at `const_generic_fn_call`.

### Wave 6 — closures · 5 cells · 30 → 25

`problem_closures.md`. `list_fn_type_spelling` is the feature alone, in five
lines of CkLang.

### Wave 7 — building collections · 6 cells · 25 → 19

`problem_collection_construction.md`. Land the **slot-write** (form (a) in that
file), not the cons-pattern workaround. The library's own comment argues the
recursive form is O(n²) and wrong. `reverse` first, because it is the only one
of the four producers that the slot-write clears on its own. `map` and `filter`
still want Wave 6's closure; `zip` still wants Wave 3's tuple element. Form (a)
by itself moves this wave 25 → 24, not 25 → 19. The other three go green when
their own wave lands, which is why this wave sits after both.

The two isolated probes (`list_cons_match_arm`,
`list_rest_binder_narrows_the_bound`) have no dependencies and can be taken any
time from Wave 0 onward.

### Wave 8 — independent lanes · 13 cells · 19 → 6

`problem_aggregate_layout.md` (6) + `problem_actor_desugar.md` (7). Neither
blocks nor is blocked by the waves above; both are internally unordered. Two
here are worth pulling forward if anything in them is demanded early:

- `record_nested_field_path_store_does_not_lower` — the D1 lane's named flip
  target, with a working selfhost implementation to copy.
- `a_floor_load_in_a_test_fn_body_does_not_lower` — a violation of owner ruling
  #41, not a feature gap. One form, two entries, two answers.

### Wave 9 — design, not implementation · 6 cells · 6 → 0

`problem_self_declared_syntax.md`. Four of six need a decision before they need
code, and §2's demand rule bites hardest here. The exception is
`grammar_trait_const_makes_any_impl_a_literal_claim` — a real bug (any trait
`const` is read as a literal claim) that gates the whole grammar rung and can
be fixed whenever it is demanded.

## 4. Summary

| wave | class | cells | after |
|---|---|---|---|
| 0 | orphan forms + composed-but-unimplemented | 8 | 67 |
| 1 | unchecked type positions | 9 | 58 |
| 2 | payload layout | 11 | 47 |
| 3 | tuples | 5 | 42 |
| 4 | literal claims | 7 | 35 |
| 5 | size generics | 3 | 32 |
| 6 | closures | 5 | 27 |
| 7 | collection construction | 6 | 21 |
| 8 | aggregate layout + actor desugar | 13 | 8 |
| 9 | self-declared syntax | 6 | 2 |
| — | unclassed: the two union defects found on 2026-08-19 | 2 | 0 |

The arithmetic is a dependency ledger, not a forecast. `BROKEN_CELL_COUNT`
ratchets down only in the commit that earns it, and Wave 1 may raise it first.

Two things the table cannot show. A wave's cells do not all go green when that
wave's fix lands: Wave 7's slot-write clears one of its six on its own, and the
other three producers wait on Waves 3 and 6. And the "after" column assumes
every wave runs, which §2 of `CLAUDE.md` does not authorize. The one cell that
was on record as blocking `ckc.ck` (`string_char_surface`, Wave 0) is now fixed,
so **nothing in the remaining 75 carries a demand**. They are ordered here, not
scheduled, and the ordering is worth exactly as much as the next defect
`ckc.ck` hits.

A third thing the table cannot show, learned by running Wave 0: closing a cell
finds cells. Two of the current 75 were written on 2026-08-19 because
`String::from_chars` could not be landed without walking into them, and neither
is in any class file. Expect the arithmetic to drift upward as well as down.

## 5. What was corrected, 2026-08-19

This file was reviewed against source and four claims did not survive.

1. **The `payload_layout` → `list_fn_filter`, `list_fn_find` edge is deleted.**
   `list_fn_find` is one of payload layout's own eleven cells, so counting it as
   a dependent counted it twice. `list_fn_filter` returns `List<Int, n>`
   (`List.ck:244`) and neither it nor `filter_ints` (`List.ck:178-184`) mentions
   `Option`; it is a producer, gated by the producer form and its `Fn`. The
   lines the edge cited, `List.ck:205` and `:211`, are `contains` and
   `index_of`, roughly 39 lines short of the real `filter` and `find` at 244 and
   246. `problem_payload_layout.md` and `problem_collection_construction.md`
   both carried the same error and are corrected too.
2. **Two of the seven literal cells are independent, not one.**
   `datetime_literal_does_not_lex` is lexer work with no `Option` in it, which
   §1 already said and §2 contradicted.
3. **`unchecked_type_positions` is not "pure front end".** Its two live
   miscompiles are the two cells outside the type stage, in the constant-fold
   path and in `lower_record_ctor`.
4. **`reverse` is not the only closure-free producer.** `zip` takes no `Fn`
   either; it waits on tuples instead.

Also corrected: `Types.ck:528` → `:529-530`, `List.ck:274` → `:275`,
`timespan_multi_group` → `timespan_multi_group_literal_does_not_lex`,
`impl Sized<List<Int, n>, n>` → `impl Sized<List<T, n>, n>`.

The one claim that was doubted and held: `mut_lower.rs` really does admit
exactly three binder shapes (`:140-205`, record frame / list descriptor / `Int`
word), so "a fourth binder shape" is right.
