# World types

The types that carry real-world meaning — `Color`, `Money<c>`, `Geo`, `Date`,
`Time`, `DateTime`, `TimeSpan`, `DateSpan` — plus the base value types they sit
beside. All of them are declared in `Types.ck`.

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

How a type claims its literal syntax is [literals.md](literals.md).

---

## SOLL

### Nothing is special

The compiler holds no built-in `String`, no hidden `List`, no `Color` table, no
`Error` struct baked into Rust. `Types.ck` **is** the type roster; the compiler
learns each type by compiling that file, exactly as it learns a user's
`newtype`. — `Types.ck:1-5`

Two conventions, used everywhere: a `newtype N = R` is constructed `N(r)` and
its representation is read `v.value : R`. That is the one accessor a world-type
impl uses; there is no other. — `Types.ck:15-19`

### A world type ships complete

Its `newtype`, its `Literal` claim, and its trait impls (`Add`/`Sub`/`Ord`/
`Equals`/`Show`/`Convert`) land together. — `Types.ck:21-23`

### No blanket impls

> NO BLANKET IMPLS. CkLang is specific: a tag-parameterised type like `Money<c>`
> gets ONE concrete impl PER tag … The language never guesses that a family is
> uniform — you write each member. — `Types.ck:216-219`

`Money<currency: Currency>` is deliberately closed over a `data Currency` sum
rather than a bare string, so `Money<ZZZ>` cannot type-check. USD and EUR are
locked; adding GBP/JPY means writing each one's own concrete impls.
`usd + eur` never type-checks — no coherence row exists for the pair.
— `Types.ck:223-230,296-324`

### The temporal representations are locked

> LOCKED REPRESENTATIONS (veto to change): Date = i64 days since 1970-01-01
> (UTC civil date) / Time = i64 nanoseconds since midnight / DateTime = i64
> nanoseconds since the Unix epoch, UTC / TimeSpan = i64 nanoseconds, signed
> (±292-year range) / DateSpan = i64 whole days, signed — `Types.ck:356-362`

The differences produce a type distinct from their operands, through the general
`Sub<A, B, R>` trait: `Time - Time -> TimeSpan`, `DateTime - DateTime ->
TimeSpan`, `Date - Date -> DateSpan`. — `Types.ck:364-369`

### The scalar leaves

`i8…i64`, `u8…u64`, `f8…f64`, `Bool`, `bit`, `byte`, `Char` are declared in
`Floor.ck` as opaque leaf `newtype`s each carrying `{bits, signed, float}`.
Every leaf is an ordinary nominal type; there is no primitive special case.
`Unit` and `Nothing` are the only two remaining compiler-known atoms.
— `Types.ck:50-59`

`type Int = i64`, `type Float = f64`, `type Size = u16` are fully transparent
aliases — `Int` *is* `i64`, the same `TypeId` everywhere. — `Types.ck:45-48`

Integer overflow **traps** (locked 2026-05-27): arithmetic that exceeds a type's
range raises `IntegerOverflow`; it never wraps and never saturates.
`Char` is a Unicode scalar value, never a byte.

### `String` is a value type

`newtype String<size: Size> = (| position: usize, len: usize |)` — a bounded,
immutable two-word POD descriptor, lowered by the same generic law as `Color` or
`Tuple`, with no `resolve == "String"` arm anywhere. It composes `Concat` (`++`),
**never** `Add` — `+` is purely numeric. — `Types.ck:111-123`

`String` is structurally non-empty; the empty case is its own type
`EmptyString`, same descriptor shape with `len` statically 0.
`type String = String<64>` is a locked same-name-alias rule — see
[values.md](values.md).

---

## IST

### Gates

| rule | gate |
|---|---|
| the leaf set is closed, complete and Floor-confined | `architecture/primitives.rs::p1_leaf_set_is_closed_complete_and_floor_confined` |
| no by-name scalar branch in types/lower/codegen | `architecture/primitives.rs::p2_no_by_name_scalar_branch_in_types_lower_codegen` |
| a stdlib type is recognised by id, never a name probe | `architecture/values.rs::v6_stdlib_type_recognized_by_id_never_a_name_probe` |
| the `Show` roster is complete with cited deferrals | `architecture/traits.rs::r8_show_roster_is_complete_with_cited_deferrals` |
| store/load widths follow the declared leaf | `ck_driver/tests/store_load_width.rs` |

### Cells

`Color` — `color_ctor_value_round_trip` · `color_ord_and_equals_operators` ·
`color_show_renders_rrggbbaa` · `color_literal_parks_on_its_optional_capture` ·
`color_literal_alpha_form_parks_too`.

`Money` — `money_usd_prefix_literal` · `money_usd_suffix_literal` ·
`money_literal_in_a_record_field` · `money_crosses_a_fn_boundary` ·
`money_add_operator_does_not_lower` · `money_equals_operator_does_not_lower` ·
`money_show_does_not_lower` · `money_value_projection_does_not_lower` ·
`money_cross_currency_assignment_is_accepted` ·
`money_unknown_currency_tag_is_accepted` · `money_eur_literal_does_not_lex` ·
`money_usd_grouped_literal_does_not_lex`.

Temporal — `date_literal_folds_to_epoch_days` · `date_show_is_iso_civil` ·
`date_ord_and_equals_operators` · `date_plus_a_datespan` ·
`date_difference_is_a_datespan` · `time_literal_folds_to_nanoseconds` ·
`time_show_is_hh_mm_ss` · `time_difference_is_a_timespan` ·
`datetime_show_is_iso_utc` · `datetime_difference_is_a_timespan` ·
`datetime_literal_does_not_lex` · `timespan_add_operator` ·
`timespan_show_omits_zero_groups` · `datespan_show_is_a_day_count` ·
`timespan_seconds_literal_parks` · `timespan_millis_literal_parks` ·
`timespan_multi_group_literal_does_not_lex` ·
`temporal_literals_in_a_record_field`.

`Geo` — `geo_literal_does_not_lex`.

`String` — `bare_string_parameter_takes_a_string_64` · `string_char_surface` ·
`descriptor_string_len` · `empty_string_descriptor_len`.

App-declared types get the same treatment — `equals_and_ord_on_an_app_record` ·
`equals_and_ord_on_an_app_newtype` · `show_on_an_app_record_and_newtype` ·
`newtype_rep_in_record_field` · `descriptor_newtype_float_pair`.

---

## Open (owner)

- `Length` is a deliberate roster stub: its unit set and conversion factors are
  **not** owner-locked, and writing per-unit impls would be inventing unlocked
  design. `Types.ck:348-351`
- The units design (`Distance` in millimetres, `DataSize` in bytes, IEC vs SI
  families, compound literals, the `m`-marker collision with `TimeSpan`'s
  minutes) is a commissioned design whose **every** decision is still
  `PROPOSED`; nothing of it exists in `Types.ck`. It is recorded in
  [units.md](units.md).
- `Money` `Convert` bodies await an app-supplied exchange rate. `Types.ck:325-327`
- `Bytes` has no declaration yet: its word-selectors were condemned as non-1:1
  and it is not faked ahead of the re-expression. `Types.ck:152-155`
- `Map` and `Set` have formulas but no construction surface; `Option` has no
  combinators. Probe before asserting either way.
