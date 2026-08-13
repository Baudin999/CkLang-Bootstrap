# Traits

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

Dispatch, the key, and the uniqueness law live in
[coherence.md](coherence.md); the glyphs that dispatch through traits live in
[operators.md](operators.md).

---

## SOLL

### What a trait is

A trait is a bundle of function signatures **and fields** — a behaviour
contract, type-class style. There are no default bodies, no associated types,
no associated constants. — `docs/traits.md` (superseded), `plan_traits.md:23-38`

A trait's fields are real: they carry data, and a named lowercase parameter on a
trait, `newtype` or `record` is simultaneously a type-identity slot and a
readable value field — one declaration, two jobs (locked 2026-05-29).
— `plan_parameters.md:10,24-33`

`= expr` method bodies are legal inside `impl` and `trait` (owner, 2026-07-17).
— `plan_traits.md:153`

### `composes` is the only mixing mechanism

A type takes a trait's behaviour and fields with `composes`. Not inheritance,
not `with`, not subtyping — CkLang has no subtyping. Trait names appear only in
`composes`, in bounds, and in `is`-predicates (locked 2026-05-29).

### There is no vtable

Trait fields monomorphise to a direct field load per concrete type. There is no
boxing and **no general `dyn Trait`** (locked 2026-05-27).
— `docs/impl/type-system/traits-and-dispatch.md:49-57,75`

### Receiver binding is data-last

`r.f(a, b)` desugars to `Tr::f(a, b, r)`: the receiver binds the **final**
parameter, which must be the bare primary trait variable `T`. Method-call
syntax is sugar; the root form is always the `::` path call
(revised to data-last 2026-06-01).
— `docs/impl/type-system/inherent-impls-and-receiver-binding.md:21-32`

The receiver-position rule does **not** apply to binary-op traits — they have no
receiver, only positional desugar (owner, 2026-07-17). — `plan_traits.md:87`

### Inherent behaviour

A type's own methods and statics live in `impl Foo` with no trait named: exactly
one per type, in the defining module. Open traits may not declare statics at all
(locked 2026-06-01).
— `docs/impl/type-system/inherent-impls-and-receiver-binding.md:77-193`,
`docs/impl/type-system/TY5-method-call-sugar.md:86`

### The operator-trait roster

The traits every operator dispatches to — `Add` `Sub` `Mul` `Div` `Rem` `Ord`
`Equals` `BitAnd` `BitOr` `BitXor` `Shl` `Shr` `Neg` `BitNot` `Not` `Concat`
`Convert` `Pow` `Show` — are declared in the prelude. **None is known by name to
the compiler**: primitives get pre-claimed impls like any other type; there is
no "primitives are built-in" mechanism. — `plan_traits.md:23-62`

Binary-op traits are the fully general `Op<A, B, R>`; comparisons (`Ord`,
`Equals`) bind one homogeneous `<T>`. `Equals<T>` declares both `equals` and
`not_equals` (`Prelude.ck:175-178`). `Show::show(t: T) -> String` is an ordinary
trait resolved by the same dispatch — never auto-derived.
— `plan_traits.md:74-85,228-239`

### Deriving

`Equals` and `Hash` derive automatically; `Show` and `Ord` require an explicit
`impl`. `Ord` is deliberately not derived — an ordering is a decision.

### The named tuple is sealed

A named tuple type `(| a: T, b: U |)` can never be used in a trait — not as a
trait subject, not as an impl target (owner, 2026-07-11).
— `plan_values_02.md:181-198`; see [values.md](values.md).

---

## IST

### Gates

| rule | gate |
|---|---|
| the deleted Rust primitive-trait table stays dead | `architecture/traits.rs::r7_deleted_primitive_trait_table_stays_dead` |
| every floor `where`-listed row has a Prelude impl | `architecture/traits.rs::r8_floor_where_lists_are_covered_by_prelude_impls` |
| the `Show` roster is complete, deferrals cited | `architecture/traits.rs::r8_show_roster_is_complete_with_cited_deferrals` |

Trait declarations and impls in the stdlib closure are additionally gated by
`ck_driver/tests/stdlib_type_clean.rs` and `stdlib_faults.rs`.

### Cells

The shape a trait takes — `record_is_the_shape_a_trait_takes` ·
`trait_body_field_reaches_the_value` · `named_tuple_is_sealed_from_traits` ·
`positional_tuple_is_not_sealed_from_traits` ·
`equals_repeated_value_param_conflict`.

Receiver binding — `receiver_parameter_must_be_last` ·
`receiver_parameter_last_dispatches`.

Impl bodies — `impl_method_body_is_typechecked` ·
`impl_method_body_error_matches_top_level` · `impl_method_signature_size_param`.

Deriving and the standard traits — `show_on_an_app_record_and_newtype` ·
`equals_and_ord_on_an_app_record` · `equals_and_ord_on_an_app_newtype` ·
`ord_is_not_auto_derived_on_a_record` ·
`auto_derived_equals_on_a_record_does_not_lower`.

Bounds — `dispatch_on_a_type_variable_needs_the_bound` ·
`composed_trait_without_an_impl` · `operator_predicate_bound_does_not_parse`.

---

## Open (owner)

- Privacy of inherent-impl methods is unresolved.
  `docs/impl/type-system/inherent-impls-and-receiver-binding.md:213-231`
- Boolean combinators (`or`, parentheses, `is not`) in `where` clauses do not
  round-trip in the parser.
  `docs/impl/type-system/TY4-constraints-and-coherence.md:149`
- Field collision between a record field and a free function is "leaned," not
  closed. `docs/impl/type-system/TY4-constraints-and-coherence.md:154`
- Whether `trait Sized<T, size: Size>` (`Types.ck:40`) survives decision G of
  [sizes.md](sizes.md) — recommendation on record, unconfirmed.
  `plan_sizes.md:5.1`
- Whether `composes` on a trait with no impl behind it should be refused —
  recorded as `composed_trait_without_an_impl`.
- **Intersection types** — open, deferred past v1.
