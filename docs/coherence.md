# Coherence

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

---

## SOLL

### One name, many bodies — exactly one mechanism

Three distinct mechanisms are routinely confused because all three let one
written name reach more than one body. They have different keys and only the
third is dispatch: — `plan_coherence.md:11-36`

| mechanism | key | what it is |
|---|---|---|
| N4 name resolution | the qualified name | one name → one body; **no overloading** |
| flattening | the generic instantiation | *emission*: type info **provides** an argument to a known body |
| coherence | `(TraitId, TypeArity[≤6])` | *dispatch*: type info **selects** among unknown bodies |

> **No overloading (locked).** A name resolves to one body.
> — `plan_coherence.md:218`
>
> **Coherence is the sole many-bodies-one-name mechanism (locked).**
> — `plan_coherence.md:222`
>
> **Flattening is emission, not dispatch (locked).**
> — `plan_coherence.md:227`

The discriminator: type information that *provides* an argument to a known body
is flattening; type information that *selects* among unknown bodies is
coherence. — `plan_coherence.md:131-146`

### The key

> the key becomes **`(TraitId, TypeArity)` → `(ImplId, R)`**, where `TypeArity`
> is a **bounded ordered list of the input-position `TypeId`s — max 6**
> — `plan_traits.md:103-106`

- The list is **ordered**: `Add<i8, f32>` and `Add<f32, i8>` are different rows.
- `R` and every output parameter are **not** in the key. Two impls with the same
  inputs and different outputs collide. — `plan_traits.md:110-111`
- Arity above six is a compile error, arch-test gated, error level.
  — `plan_traits.md:112`
- The bound is the bounded-everything lock applied to the key itself, stored in
  a `2^k = 8` bucket. — `plan_traits.md:105`

A generic impl keys by head constructor plus concrete tags, with the impl's own
generic parameter positions wildcarded: `impl Concat<String<sa>, String<sb>, …>`
keys as `(Concat, [String, String])`. — `plan_coherence.md:98-129`

### Uniqueness and the orphan rule

A `(Trait, Type)` pair has exactly one impl in the entire project — stricter
than Rust's per-crate orphan rule. — `docs/traits.md:133-149`

An app may not reclaim a key the prelude already owns: coherence is
project-global, not per-unit.

There are **no blanket impls**. A tag-parameterised type like `Money<c>` gets
one concrete impl per tag; the language never guesses that a family is uniform.

> NO BLANKET IMPLS. CkLang is specific: a tag-parameterised type like `Money<c>`
> gets ONE concrete impl PER tag … The language never guesses that a family is
> uniform — you write each member.
> — `Types.ck:216-219`

### Coherence is static

> **Coherence is static (locked).** — `plan_coherence.md:235`

Selection happens at compile time on the **static** type, lowers to a direct or
monomorphised call, and the table is erased before codegen. No vtable, no
runtime type tag, no `dyn Trait`. — `plan_coherence.md:66-96`,
`docs/impl/type-system/traits-and-dispatch.md:75`

Because a `(Trait, Type)` head is unique, a method call's return-type parameter
needs **no turbofish** (locked 2026-06-01).
— `docs/impl/type-system/TY5-method-call-sugar.md:11`

### Bounds are decided by lookup, not search

A predicate leaf (`T is Trait`, `T is ConcreteType`, `T is not X`) decides by
one lookup each. There is no solver, no unifier, no overlap ranking. Inside a
generic body a symbolic `T` is discharged by **strict atom-set containment**
against the caller's `where` clause (locked 2026-05-28).
— `docs/impl/type-system/TY4-constraints-and-coherence.md:49-57,67-89,153`

---

## IST

### Where it lives in the compiler

`ck_types/src/coherence.rs` and `ck_types/src/coherence_key.rs` hold the table
and the key; `ck_resolve/src/trait_call.rs` is the selection site — 77 lines, the
proof-by-existence that coherence selection in a manifest language is a lookup
and not a search (`plan_grammar.md:3.5`).

### Gates

| rule | gate |
|---|---|
| no Rust name-keyed primitive-trait table | `architecture/traits.rs::r7_deleted_primitive_trait_table_stays_dead` |
| the Prelude covers every `where`-listed floor row | `architecture/traits.rs::r8_floor_where_lists_are_covered_by_prelude_impls` |
| the const-eval engine matches no glyph, trait or type name | `architecture/values.rs::r8_const_eval_engine_matches_no_glyph_trait_or_type_name` |

### Cells

The key's shape — `coherence_key_is_the_ordered_operand_pair` ·
`coherence_key_carries_the_concrete_type_tag` ·
`convert_output_param_is_not_in_the_key` ·
`impls_differing_only_in_the_result_collide` ·
`trait_input_arity_of_six_dispatches` · `trait_input_arity_over_six`.

Uniqueness and scope — `two_impls_on_one_coherence_key` ·
`an_app_impl_cannot_reclaim_a_prelude_key` · `no_blanket_impl_over_a_type_tag` ·
`two_fns_of_one_name_are_not_an_overload_set`.

Selection — `coherence_selects_on_the_static_type` ·
`generic_fn_flattens_then_coherence_selects` ·
`dispatch_on_a_type_variable_needs_the_bound` ·
`bounded_generic_dispatch_does_not_lower` · `composed_trait_without_an_impl` ·
`heterogeneous_add_coerces_and_delegates`.

Across a module boundary — `plain_newtype_operator_across_a_module_boundary` ·
`tag_newtype_operator_within_one_module` ·
`tag_newtype_operator_across_a_module_boundary` ·
`money_add_operator_does_not_lower` · `money_equals_operator_does_not_lower` ·
`money_show_does_not_lower` · `money_value_projection_does_not_lower` ·
`money_crosses_a_fn_boundary`.

Type arguments as discriminators — `money_cross_currency_assignment_is_accepted` ·
`money_unknown_currency_tag_is_accepted`.

---

## Open (owner)

- The `docs/impl/type-system/` tier still describes the key as a single
  `(TraitId, TypeId)` (`TY4-constraints-and-coherence.md:13`) while
  `plan_traits.md:103-106` widened it to the ordered `TypeArity[≤6]`. The
  widening is the later, dated owner decision; the `impl` tier was never
  reconciled. **Which one the compiler implements is answered by the cells
  above, not by either prose.**
- A user `impl Trait for Primitive` on a language-defined pair is not yet
  refused as E0709 — primitives have no coherence-visible identity yet.
  `docs/impl/type-system/TY4-constraints-and-coherence.md:150`
- Cross-file labels on E0709 are deferred.
  `docs/impl/type-system/TY4-constraints-and-coherence.md:151`
