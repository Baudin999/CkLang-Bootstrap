# The BROKEN set, in dependency order

77 cells across 12 classes (`problem_*.md`). This file answers one question:
when a cell is demanded, what must already be true for fixing it to turn it
green?

It does not authorize work. `CLAUDE.md` §2 governs that, and it says work
happens here only when `ckc.ck` needs it. Dependency order picks the sequence
once a cell is demanded. It never supplies the demand.

Fixing a cell out of order does not fail loudly. It moves the cell from one
refusal to a different refusal, spends the effort, and leaves
`BROKEN_CELL_COUNT` where it was.

## 1. The waves

Waves are ordered. Within a wave, order is free.

| wave | class | cells | after |
|---|---|---|---|
| 0 | orphan forms + composed-but-unimplemented | 5 | 72 |
| 1 | unchecked type positions + the composed `Error` field | 10 | 62 |
| 2 | payload layout | 11 | 51 |
| 3 | tuples | 5 | 46 |
| 4 | literal claims | 7 | 39 |
| 5 | size generics + the two `size_of` impls | 5 | 34 |
| 6 | closures | 5 | 29 |
| 7 | collection construction | 6 | 23 |
| 8 | aggregate layout + actor desugar | 13 | 10 |
| 9 | self-declared syntax | 6 | 4 |
| n/a | unclassed | 4 | 0 |

Three things the arithmetic hides.

A wave's cells do not all go green when that wave's fix lands. Wave 7's
slot-write clears one of its six by itself; the other three producers wait on
Waves 3 and 6.

The "after" column assumes every wave runs, and §2 does not authorize that.
`string_char_surface` was the one cell on record as blocking `ckc.ck`, and it
closed on 2026-08-19. Nothing in the remaining 77 carries a demand. These are
ordered, not scheduled.

Closing a cell finds cells. Two of the 77 exist because `String::from_chars`
could not be landed without walking into them, and neither belongs to any of
the twelve classes. Expect the count to drift up as well as down.

The four unclassed cells: `a_union_return_from_a_bare_tail_carries_no_tag` and
`a_bare_capitalized_match_arm_is_a_catch_all_binder` (both 2026-08-19, both
found by landing `from_chars`), `string_chars_view_has_no_method` (nothing
anywhere promises `chars`, so it is a plain absence rather than a broken
promise), and `collection_at_on_a_string_does_not_lower` (it carries an
`Option<u8>` but stops at `lower: MissingVariantTag`, where the same call on a
`List` stops at `lower: PayloadLayout`, so a payload-layout fix cannot be
assumed to clear it).

## 2. Wave 0, read end to end

Five cells. Nothing blocks them and they block nothing, which is the only claim
this wave now makes. The header used to promise "hours each" as well. Five
read-only investigations on 2026-08-20, each required to cite source rather
than repeat a class file, found that three of the five are not.

| cell | cost | where the fix lives |
|---|---|---|
| `collection_len_on_a_string_does_not_lower` | hours | `List.ck`. Respell `c.len` as `c.value.len` and drop the bound from the signatures, the shape its own working twin fifteen lines up already uses. |
| `list_size_field` | hours | `ck_lower/src/lower/record_lower.rs`. The bound's `ConstValue` sits in the receiver's type, one map lookup from the lowerer. Probe it BEFORE `is_rep_read`, or a one-word-rep newtype hands back its own word as `b.n`. |
| `unit_literal_in_argument` | hours | `ck_parser/src/expr.rs`, one arm in the `else` of the lambda check. Not a desugar to `{ }`: an empty block is Unit-valued only where the pipeline may produce no value, so that route trades E0048 for `codegen: Unsupported`. |
| `explicit_return_statement` | slice | `ck_lower`. The IR has blocks and jumps and already terminates mid-body for raise propagation. What is missing is the concept of a diverged path, and three merge sites assume it cannot happen. The builder panics rather than refuses when one does. |
| `string_index_read_does_not_lower` | slice | `ck_types/src/check_lit.rs` first, then `ck_lower`. `synth_index_at` returns the first non-`Value` type argument, and `String<size>` has none, so `s[i]` types as `Unknown` rather than `u8`. That is why it checks clean. The element type does not exist before the lowering question is even asked. |

`unit_literal_in_argument` is the cheapest cell on the board and the one to do
LAST, because nothing asks for it. Whoever writes it inherits a decision:
`Ty::Unit` already crosses a `fn` boundary as a one-pointer word (`abi_types`
has no `Unit` arm and falls through) while `ret_types` gives it an empty return
list. The two disagree today and nothing exercises the disagreement, because no
landed program declares a `Unit`-typed parameter. Pick which one is right and
say so in the commit.

Four cells left Wave 0 on 2026-08-20.

`string_ord_is_composed_but_never_implemented` is fixed. `impl Ord<String<n>>`
is in `Prelude.ck`, four methods over a private `str_cmp`, zero Rust changed.

`list_size_of` and `string_size_of` moved to Wave 5. They were filed as "two
impl blocks, both bodies are `= size`", and `= size` is unwritable:
`resolve_impl_bodies` pushes one frame per method and it holds the method's
parameters, so neither the trait's parameter nor the head's is in body scope.
The `= c.size` route needs the bound in the method signature, which is
`monomorphize: NoInstantiation`, and would then stop where `list_size_field`
stops. No impl in the 43-unit stdlib reads a head-bound parameter as a value.
`Ord` landed the same day because its four methods take no size parameter at
all.

`composes_error_does_not_accept_its_required_hint` moved behind Wave 1. Its
fix looks like one line, a roster fallback in `resolve_trait_name`, and that
line would paint the cell green over a value stored at offset 0 of a frame
whose declared ABI row has zero slots. The fixture is exactly the shape that
hides it: nothing reads the value and nothing crosses a `fn` boundary. The cell
needs the `lower_record_ctor` fix that
`record_literal_field_order_is_lost_crossing_a_fn` owns, a repr for
`cause: Error or NoCause`, and injection machinery for `site` that exists
nowhere in `src/rust/`.

## 3. The dependency edges

Only edges verified against source, with the citation. Everything else is left
unstated.

| edge | evidence |
|---|---|
| `payload_layout` → Color ×2, TimeSpan ×2 | `Types.ck:350` folds `match c.a { Some(v) -> v, None -> 0xFF }`; `Types.ck:529-530` does it four times. Debt #71 makes the captures record carry `Option<Int>`, a payload union constructed and destructured. |
| `tuples` → Geo | `Types.ck:467`, `from_literal(g: (\| lat: Float, latd: Char, lon: Float, lond: Char \|))` takes a named tuple and builds one: `Geo((\| signed(…), signed(…) \|))`. |
| `tuples` → `list_fn_zip` | `List.ck`, `zip(other, c) -> List<Tuple<Int, Int>, n>`. The result element is a positional tuple in a list, which is `positional_tuple_list_element_index_read`. |
| `size_generics` → `list_fn_reduce` | `List.ck:275`, `let mut acc: Acc = init` with `Acc` a method-level param. `mut_lower.rs:140-205` admits three binder shapes (record frame, list descriptor, `Int` word); an unstamped `Acc` is none of them. |
| `closures` + `size_generics` → `all`, `any`, `sum` | `List.ck:264,268,292`, all three are `Foldable::reduce(…, lambda, c)`. They inherit both of `reduce`'s walls. |
| `collection_construction` → `map`, `filter`, `reverse`, `zip` | `List.ck:150-164`, the library's own comment: every producer is written recursively "because the right way is unwritable". |

Edges that do not exist, which is worth knowing because it lets work run in
parallel.

`list_cons_match_arm` and `list_rest_binder_narrows_the_bound` depend on
nothing. Both are isolated probes.

`unchecked_type_positions` depends on nothing, and it is not "pure front end"
either. Seven of its nine cells are type-stage, but `list_index_below_zero` is
the constant-fold path and `record_literal_field_order_is_lost_crossing_a_fn`
is `lower_record_ctor` planning a frame from the literal's field order. The two
cells that return a wrong number are the two outside the type stage.

`orphan_surface_forms` depends on nothing. A parser arm and an emission.

`reverse` and `zip` both take no `Fn` (`List.ck:147`, `List.ck:288`), so
neither waits on closures. `reverse` is still the right first producer, for a
narrower reason than "the only one without a closure": it is the only one of
the four that needs nothing beyond the producer form. `zip` wants the
positional tuple element as well.

`datetime_literal_does_not_lex` needs claim-composition in the lexer, not
payload layout. Its fold carries no `Option`, so it is the second independent
cell in the literal class rather than a blocked one.

No cell of `collection_construction` sits behind `payload_layout`. None of the
six touches a payload-carrying union. `filter` returns `List<Int, n>`
(`List.ck:244`), and `find` is a cell OF the payload class rather than one
gated by it.

`collection_len_on_a_string_does_not_lower` and
`string_index_read_does_not_lower` are not one fix. See §5, correction 5.

## 4. Notes on the individual waves

**Wave 1, `problem_unchecked_type_positions.md`.** First because it is the only
class where the compiler is wrong rather than incomplete, and because
everything downstream is built on it. `record_literal_field_order_is_lost_
crossing_a_fn` returns 1 where the source says 41. Order inside: the
record-literal field-order miscompile, the negative index, name-resolve type
positions, `assignable` on `let`, then `T::M`.

Two warnings. `list_index_below_zero` sits in the second slot, and `CLAUDE.md`
§2 names that exact cell as the worked example of NOT fixing it here: "the
bootstrap is wrong, the self-hosted compiler is already right, nobody touched
Rust. That is the policy working, not debt being tolerated." Its position here
is a statement about dependencies. It is not a licence.

And expect the count to move up in this wave as well as down. Making the front
end refuse what it used to accept turns `runs:` outcomes into diagnostics in
other cells. Every such cell was recording a lie, so re-pinning it is the gate
working, and `BROKEN_CELL_COUNT` may need a veto-and-raise in that commit.

**Wave 2, `problem_payload_layout.md`.** The largest class, and it gates four
literal cells on top of its own eleven, the widest reach on the board. The fix
is one representation: a tag word plus a payload region sized to the widest
variant, registered in `value_repr_of_ty` so `mut_lower.rs` accepts it as a
fourth binder shape (`mut_lower.rs:140-205` admits exactly three today). Read
`ck_lower/src/layout/union.rs` first. The tagged frame is already written there
and already reachable, but only for structural `Ty::Union` arms; `ty_repr`
never routes a nominal `data` union to it. Start at
`grammar_form_set_payload_union_does_not_lower`, the mechanism naked, no
library, no `Option`.

**Wave 3, `problem_tuples.md`.** Unblocks Geo in Wave 4 and `list_fn_zip` in
Wave 7.

**Wave 4, `problem_literal_claims.md`.** Unblocked in both directions once
Waves 2 and 3 land: Color and TimeSpan by Wave 2, Geo by Wave 3. Debt #71 is
four of the seven. Two of the seven never needed either wave:
`timespan_multi_group_literal_does_not_lex` (an `inner_match` fault that drops
a capture's trailing unit char) and `datetime_literal_does_not_lex` can be
taken from Wave 0 onward.

**Wave 5, `problem_size_generics.md`.** Needed by `reduce`, and therefore by
`all`, `any` and `sum` in Wave 6. Start at `const_generic_fn_call`. The two
`size_of` impls joined this wave on 2026-08-20 and need a capability no class
file lists: an impl-head binder scope in `ck_resolve` bodies.

**Wave 6, `problem_closures.md`.** `list_fn_type_spelling` is the feature
alone, in five lines of CkLang.

**Wave 7, `problem_collection_construction.md`.** Land the slot-write, form (a)
in that file, not the cons-pattern workaround. The library's own comment argues
the recursive form is O(n²) and wrong. `reverse` first, because it is the only
one of the four producers the slot-write clears on its own, so form (a) by
itself moves this wave 29 → 28. `map` and `filter` still want Wave 6's closure
and `zip` still wants Wave 3's tuple element, which is why this wave sits after
both.

**Wave 8, `problem_aggregate_layout.md` (6) + `problem_actor_desugar.md` (7).**
Neither blocks nor is blocked by the waves above, and both are internally
unordered. Two are worth pulling forward if demanded early:
`record_nested_field_path_store_does_not_lower`, the D1 lane's named flip
target with a working selfhost implementation to copy, and
`a_floor_load_in_a_test_fn_body_does_not_lower`, which is a violation of owner
ruling #41 rather than a feature gap.

**Wave 9, `problem_self_declared_syntax.md`.** Four of six need a decision
before they need code, and §2's demand rule bites hardest here. The exception
is `grammar_trait_const_makes_any_impl_a_literal_claim`, a real bug where any
trait `const` is read as a literal claim. It gates the whole grammar rung and
can be fixed whenever it is demanded.

## 5. Corrections

Every claim this file made and then lost, dated. A queue document that quietly
edits its own history is worth less than one that shows what it got wrong.

**1. The `payload_layout` → `list_fn_filter`, `list_fn_find` edge is deleted**
(2026-08-19). `list_fn_find` is one of payload layout's own eleven cells, so
counting it as a dependent counted it twice. `list_fn_filter` returns
`List<Int, n>` (`List.ck:244`) and neither it nor `filter_ints`
(`List.ck:178-184`) mentions `Option`. The lines the edge cited,
`List.ck:205` and `:211`, are `contains` and `index_of`, roughly 39 lines short
of the real `filter` and `find`. `problem_payload_layout.md` and
`problem_collection_construction.md` carried the same error and are corrected.

**2. Two of the seven literal cells are independent, not one** (2026-08-19).
`datetime_literal_does_not_lex` is lexer work with no `Option` in it.

**3. `unchecked_type_positions` is not "pure front end"** (2026-08-19). Its two
live miscompiles are the two cells outside the type stage.

**4. `reverse` is not the only closure-free producer** (2026-08-19). `zip`
takes no `Fn` either; it waits on tuples instead.

**5. "One wall, two spellings" is refuted** (2026-08-20).
`collection_len_on_a_string_does_not_lower` and
`string_index_read_does_not_lower` were filed as one fix because both print
`codegen: Unsupported`. They refuse at different sites, `record_value.rs` for
the field read and `list.rs` for the index, at different stages of cause. The
first is a stdlib respelling and the second is a front-end slice. The gate keys
on the error variant, which is why two different defects looked like one. The
true pair by refusal site is `collection_len_on_a_string` and `list_size_field`,
and even those take different fixes.

**6. Wave 0 was never nine cells of hours-each work** (2026-08-20). See §2.

**7. The wave ladder was two off** (2026-08-20). The per-wave headers counted
down from 65 while the summary table counted down from 75. The table was
updated on 2026-08-19 and the headers were not.

Also corrected: `Types.ck:528` → `:529-530`, `List.ck:274` → `:275`,
`timespan_multi_group` → `timespan_multi_group_literal_does_not_lex`,
`impl Sized<List<Int, n>, n>` → `impl Sized<List<T, n>, n>`.

One claim was doubted and held. `mut_lower.rs` really does admit exactly three
binder shapes (`:140-205`, record frame, list descriptor, `Int` word), so "a
fourth binder shape" is right.
