# Values — records, tuples, `data`, `newtype`

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

Sizes and layout live in [sizes.md](sizes.md); the surface spellings live in
[syntax.md](syntax.md).

---

## SOLL

### The five declaration keywords

`record` · `data` · `newtype` · `type` · `trait` — one job each. `composes`
mixes in traits and nothing else.

- `record` — a product. Immutable.
- `data` — **sugar** over records plus an `or`-union: every variant desugars to
  its own record, and the union name is the `or` of those records
  (locked, general, not error-only).
  — `docs/decisions/decisions-error-and-type-model.md:223-251`
- `newtype N = R` — a new identity over a representation. Constructed `N(r)`,
  its representation read as `v.value : R`. That is the one accessor a
  world-type impl uses; there is no other. — `Types.ck:15-19`
- `type A = B` — a **transparent** alias. `Int` *is* `i64`: the same `TypeId`,
  the same type, everywhere.

### Three tuple forms, never confused

> **Two type-position spellings — never confused (owner, 2026-07-11).**
> — `plan_values_02.md:181`

| written | position | what it is |
|---|---|---|
| `Tuple<u8, usize>` | type | the **unnamed** tuple type — positional, no labels |
| `(\| a: u8, b: usize \|)` | type | the **named** tuple type — record-like, and **sealed**: never usable in a trait, not as subject, not as impl target |
| `(\| 2, 3 \|)` | expression | the tuple **literal** |

The two type forms are distinct types even over equal component lists.
Internally the named tuple is its own type carrying its `(label, type)` pairs
(owner, 2026-07-17). — `plan_values_02.md:181-198`; restated as a standing
invariant in `CLAUDE.md` §4.

Tuples are positional and heterogeneous; lists are homogeneous — a
non-uniform element is a type error. — `plan_values_02.md:170-178`

### Self-typing and coercion

Rules 1–3, unchanged from `plan_values_02.md:20-69`:

1. A literal self-types from its own text alone. No annotation ever retypes it.
2. An annotation is the type of the **slot**, never of the initializer.
3. `let x: T = e` and the coercion turbofish `e::T` are the *same* one
   coercion operation on two surfaces.

> **Owner ruling, 2026-08-13 — coercion is fit-or-error. `let x: u8 = 258`
> must NOT compile.** `258` self-types to `Int` (rule 1) and does not fit
> `u8`, so the coercion does not exist — an error, never a silent
> truncation. There is no implicit lossy conversion anywhere.
> `let s: String<64> = "hi"` is legal because the fit is proven
> (measure ≤ bound) — the shape `E0715` already enforces for containers.
>
> **Refinement (owner, same day): "scalars join the container law" is too
> weak a framing.** The law is one **general** question asked at every
> coercion site — **"does this fit?"** — never a scalar rule beside a
> container rule; scalars, containers, and every future type answer the same
> question, and none is a special case. And the lawful coercions are
> **declared, not compiler-known**: the direction is a `Coerce<From, To>`
> trait — beside `Prelude.ck`'s existing `Convert<T, U>`, which stays the
> explicit, never-implicit conversion (its own header: "NOT a coercion") —
> so a coercion is allowed only where an impl declares the `From -> To` pair
> AND the instance's fit is proven; an undeclared pair or an unproven fit is
> an error. This moves the coercion table out of the compiler and into
> CkLang source — the same law as `Literal`, `Operators.ck`, and the sizes
> plan: Rust holds mechanism, CkLang holds content.

Rules 4–6 as they now stand:

4. Coercion is fit-or-error, one general law: a coercion `From -> To` exists
   only where a `Coerce` impl declares the pair and the instance's fit is
   proven at compile time (a known scalar value within the target's range; a
   container's measure ≤ bound; every future type by the same question). An
   undeclared pair or an unproven fit is the absence of an operation, not a
   range check.
5. **A total operation never guards, never raises, never range-errors** — a
   coercion either exists (fit proven) or is refused at compile time.
   Nothing truncates silently. *(Supersedes `plan_values_02.md:20-69` rules
   5–6, the "trust the programmer" silent truncation — OVERTURNED,
   owner, 2026-08-13.)*
6. **No type has its own gate.** The fit check is one generic law derived
   from the target's declared width or bound: `bit` obeys the same law as
   `u8` and `String<n>`. There is still no per-type domain check — the
   `architecture/values.rs::v1_no_bit_domain_gate` gate keeps its meaning.

> **Follow-up rulings, 2026-08-13 (recorded via `questions.md` #27/#28,
> answered at the owner's direction).** (a) The scalar misfit **shares
> `E0715`** with the container narrow — one law, one code; the diagnostic
> body carries the fit facts in both shapes (value vs. range, measure vs.
> bound). (b) The explicit narrowing turbofish on a fit unprovable at
> compile time is **also refused** — no lossy operation exists in the
> language, implicit or explicit. The narrow is earned by proving it in
> source: `(y band 0xFF)::u8` is legal because the checker derives the value
> range of the masked result, making the coercion total under the same
> fit-or-error law. Zero exempt surfaces.

The `fn` boundary is **never** a coercion site in either direction. Argument and
return types already match, or the caller writes an explicit turbofish.
— `plan_values_02.md:62-69`

### Bounds are part of the type

Every collection carries a mandatory maximum at the type level, spelled with a
named lowercase parameter: `List<T, n: Size>`, `String<n: Size>`. `N` is a
**maximum**, not a size.

An unannotated collection literal takes the bound `bucket(measure)` = the
smallest power of two ≥ measure, floor 2. It is not semantic headroom.
— `plan_values_02.md:153-164`

`[]` is `List.Empty<T>` — an unresolved `T`, `E0713` with no slot to pin it.
`""` is `EmptyString`, a complete value with no open generic.
`String` is structurally non-empty; the empty case is its own type.
— `plan_values_02.md:199-215`

`type String = String<64>` is a **locked rule** (owner, 2026-07-11): bare
`String` resolves by arity to the default. The resolver must carry the same-name
alias and the parameterised newtype together; that *is* the rule, not a fixup.
— `Types.ck:124-129`

### Mutation

Records are immutable. `with` copies; `with mut` mutates in place and is legal
only on a `uniq` binding. `with` also performs record-shape projection
(narrowing), matched by field name, with the left operand naming the target
shape. There is no pun-shorthand construction form (locked 2026-05-22).

Per the backend lock B16, **the actor is the only mutable persistent state** —
no statics, no globals, no thread-locals, no ambient context; only actor `state`
(mutated via `with mut`), frame-local `let mut`/`Buffer`, and everything else
immutable. — `docs/decisions/decisions-backend-locks.md:38,42-97`

### Everything lowers by shape, never by name

A bounded POD lowers to a fixed ordered sequence of scalar words. There are no
pointers anywhere: every value is a `(position, length)` offset into the actor's
fenced region. A scalar leaf is an opaque `newtype` in `Floor.ck` carrying its
`{bits, signed, float}` block. — `plan_values_02.md:254-262,290-302`

Crossing an actor boundary is one copy rule: copy the bytes named by each
field's `(position, length)`; string content travels inline; positions rebase for
free at the receiver. — `plan_values_02.md:270-277`

Crossing a `fn` boundary is by value as an ordered word sequence (Cranelift
multi-value), strict in and strict out, selecting on shape and width and never
on a type name. Nested records flatten fully. A mixed union crosses as a tag word
plus payload words padded to the widest variant; an all-bare union stays one tag
word. — `slice_function_calls.md:18-46,159-162`

### World types are not special

`Color`, `Money`, `Geo`, `Date`, … are ordinary `newtype`s declared in
`Types.ck`. **They are not keywords** (owner decision) and there is no compiler
table behind them. — `plan_values_02.md:406-420`; see
[world-types.md](world-types.md).

---

## IST

### The fit-or-error ruling is SOLL only, and the old behaviour is unpinned

The 2026-08-13 coercion ruling above is a destination, not a description. No
capability cell exercises an over-range scalar narrow (`let x: u8 = 258`) in
either direction — searched 2026-08-13, nothing found. Per the matrix
discipline: probe before asserting what the compiler does today, the probe
becomes a cell, and the slice that lands the fit law moves that cell to the
refusal in the same commit.

### Gates

| rule | gate |
|---|---|
| no per-type `bit` domain gate | `architecture/values.rs::v1_no_bit_domain_gate` |
| no pin channel — literals self-type through one `coerce` entry | `architecture/values.rs::v2_no_pin_channel` |
| a parameterised type reaches the machine by id, never by a type name | `architecture/values.rs::v3_parameterized_type_reaches_machine_by_id_never_a_type_name` |
| the two turbofish surfaces stay distinct | `architecture/values.rs::v4_two_turbofish_surfaces_stay_distinct` |
| no scalar-kind width bucket | `architecture/values.rs::v5_no_scalar_kind_width_bucket` |
| a stdlib type is recognised by id, never by a name probe | `architecture/values.rs::v6_stdlib_type_recognized_by_id_never_a_name_probe` |
| the ABI path selects on shape, never a type name | `architecture/main.rs::r5_abi_path_selects_on_shape_never_a_type_name` |
| the deleted union arena-copy path stays dead | `architecture/main.rs::r6_deleted_union_arena_copy_path_stays_dead` |
| the scalar leaf set is closed, complete and Floor-confined | `architecture/primitives.rs::p1_leaf_set_is_closed_complete_and_floor_confined` |
| no by-name scalar branch in types/lower/codegen | `architecture/primitives.rs::p2_no_by_name_scalar_branch_in_types_lower_codegen` |
| `Ty::Primitive` stays dead | `architecture/primitives.rs::p3_ty_primitive_stays_dead` |

### Cells

Named tuples — `named_tuple_let_binding` · `named_tuple_let_mut_binding` ·
`named_tuple_fn_parameter` · `named_tuple_return` · `named_tuple_record_field` ·
`named_tuple_list_element` · `named_tuple_string_component` ·
`named_tuple_nested_component` · `named_tuple_match_arm_result` ·
`named_tuple_missing_component` · `named_tuple_for_binder_drops_its_labels` ·
`named_tuple_is_sealed_from_traits`.

Positional tuples — `positional_tuple_literal_self_types` ·
`positional_tuple_literal_is_heterogeneous` · `positional_tuple_arity_is_exact` ·
`positional_tuple_turbofish_pin` · `positional_tuple_fn_parameter` ·
`positional_tuple_record_field` · `positional_tuple_list_element_index_read` ·
`positional_tuple_local_annotation` · `positional_tuple_has_no_field_surface` ·
`positional_tuple_bridges_a_named_slot_by_position` ·
`positional_tuple_is_not_sealed_from_traits`.

Records — `record_let_mut_brace` · `record_let_mut_field_store` ·
`record_match_arm_result` · `record_as_list_element` ·
`record_field_after_a_list_field` · `with_mut_record_valued_expr` ·
`generic_record_literal_pinned_by_turbofish` · `generic_record_literal_unpinned` ·
`for_over_record_list_literal` · `if_record_result`.

Lists — `list_bound_is_a_maximum` · `list_size_field` · `list_param_index` ·
`list_as_record_field` · `list_view_shares_the_buffer` ·
`list_scalar_runtime_index` · `list_rebound_local_index` ·
`list_index_past_the_written_length` · `list_rest_binder_narrows_the_bound` ·
`list_cons_constructor` · `list_cons_match_arm` · `list_concat_elements` ·
`list_concat_empty_operand` · `list_concat_literal_operand` ·
`list_concat_mixed_bounds` · plus the `list_fn_*` surface
(`len` `at` `head` `tail` `last` `take` `drop` `map` `filter` `reduce` `zip`
`find` `index_of` `contains` `any` `all` `min` `max` `sum` `reverse` `concat`
`is_empty` `type_spelling` `drop_past_the_length`).

Strings — `bare_string_parameter_takes_a_string_64` · `string_char_surface` ·
`empty_string_descriptor_len` ·
`empty_string_in_record_field` · `descriptor_string_len` ·
`descriptor_list_len` · `descriptor_list_len_empty` ·
`descriptor_list_len_in_record_field` · `descriptor_list_len_across_fn` ·
`descriptor_newtype_float_pair` · `newtype_rep_in_record_field`.

Annotations and type positions — `let_annotation_is_not_compared_to_its_initializer` ·
`let_annotation_names_an_undeclared_type` · `fn_signature_names_an_undeclared_type` ·
`unit_literal_in_argument` · `const_generic_fn_call`.

Type-member projection — `type_member_of_a_record_lifts_to_unknown` ·
`type_member_of_a_record_is_captured_by_a_like_named_nominal`.

Control flow in value position — `if_else_value_result` · `if_else_if_chain` ·
`if_without_else_unit` · `if_nested_in_branch` · `if_guard_in_while_body` ·
`if_guard_writes_let_mut` · `match_statement_position` ·
`explicit_return_statement`.

Functions — `fn_type_as_record_field` · `fn_type_param_names_a_handler`.

---

## Open (owner)

- The `Coerce<From, To>` trait (owner direction, 2026-08-13) needs its design
  pass: the roster of declared pairs in `Prelude.ck`; where the fit predicate
  lives (candidate: a const-foldable CkLang body, the `from_literal`
  precedent); whether an *undeclared pair* shares `E0715` with a *failed fit*
  or reports as trait resolution; and the `Coerce`/`Convert` boundary stated
  in one place (`Convert` stays explicit and never implicit).
- Arithmetic in a result-type parameter (`String<sa+sb>`) is gated on the
  `from_literal` const-eval fork. `plan_parameters.md:103-130`
- Whether raw-memory doorways (`Handle<R>`, `Alloc::read<R>`/`write<R>`) are
  governed by the record-layout law — **status DEFERRED (owner, 2026-07-17)**,
  and whether the meta-stream wire format equals the in-memory record layout is
  reserved to the owner. `plan_handles.md:3-12`
- `T::M` over a record does not exist: the parser accepts `Person::Name` and the
  lift is silent. Cells `type_member_of_a_record_lifts_to_unknown` and
  `type_member_of_a_record_is_captured_by_a_like_named_nominal` carry the record;
  the fix is `plan_sizes.md` Stage 1b.
