# Operators

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today. Behaviour is stored in
[`tests/capability/`](../tests/capability/) and in the architecture gates; this
section is the *index* into them, never a copy of their verdicts.

---

## SOLL

### The compiler holds no operator

Every operator symbol is declared in `Operators.ck`: its fixity, its
precedence, the trait it dispatches to, and its body. The compiler holds no
built-in `+`, no hidden precedence, no operator table — that file *is* the
table. Remove a declaration and its glyph becomes a lex error: the language
declares its own syntax. — `Operators.ck:13-20`

The declaration form is one production, labelled and manifest:

```
operator <fixity> <glyph> { precedence: N, trait: Tr<...> } (params) -> Ret = body
```

— `plan_operators.md:26-47`

An application desugars to its body, which calls the witness named by `trait:`:

```
a + b  →  trait.add(a, b)  →  the resolved impl Add<A,B,R>  →  Floor::iadd
```

— `Operators.ck:20-24`

### No associativity

> **There is no associativity (owner decision, 2026-07-11).**
> — `plan_operators.md:79`, echoed `Operators.ck:29`

An operator declares **only** its precedence. Chaining two operators at the
*same* precedence does not parse; the grouping is written with parentheses.
Precedence still orders *different* operators. Associativity is mathematical
reasoning about reassociation — an analysis, never a property the surface
language spells. — `Operators.ck:29-38`

This is universal, not merely relational: `a + b + c`, `a == b == c` and
`a < b < c` are all parse errors. — `plan_operators.md:73-86`

### `trait:` is the bound

The `trait:` field **is** the operator's bound. No operator declaration may
enumerate its operand types (`where T is u8 or ...`); the set of legal operand
pairs is exactly the set of impls that exist. — `plan_operators.md:107-124`

Binary-op traits are the fully general `Op<A, B, R>` — two independently named
operand types and a distinct result, no `R = T` default (owner decision,
2026-07-10) — so `Time - Time -> TimeSpan` and `i8 + f32` are ordinary rows.
Comparisons (`Ord`, `Equals`) bind a single homogeneous `<T>`: you do not order
or equate across types. — `Operators.ck:24-28`, `plan_traits.md:74-85`

### The ladder

The precedence ladder lives in `Operators.ck`, higher binding tighter,
C-ordered: prefix `-` `~` `!` (11) · `*` `/` `%` (10) · `+` `-` (9) · `++` (8) ·
`<<` `>>` (7) · `<` `<=` `>` `>=` (6) · `==` `!=` (5) · `&` (4) · `^` (3) ·
`|` (2) · `&&` (1) · `||` (0). — `Operators.ck:41-189`

`&&` and `||` carry no `trait:` witness. Their body is a literal `if`, so
short-circuiting is `if`'s taken-branch-only evaluation and nothing else —
there is no `BinOp::And`/`Or` node to lower. — `plan_operators.md:152-161`,
`Operators.ck:177-189`

`++` (`Concat`) is a distinct trait from `+` (`Add`); `+` is purely numeric.
— `Types.ck:114`, `plan_traits.md:59`

There is **no `?`/`Try` operator** — error handling is an explicit `match` on
the `or`-union, not a postfix sigil (owner decision, 2026-07-11).
— `plan_operators.md:55-57`

---

## IST

### Where the table comes from

The parser's default operator table has one content source: the loader-live
`tests/corpus/stdlib/Operators.ck`, embedded by `include_str!`
(`src/rust/crates/ck_parser/src/operator_table.rs:16,179`). The repo-root
`Operators.ck` is the **authored spec**; the loader-live copy carries one
declared divergence (block `if` bodies for `&&`/`||`), stated in its own header
at `tests/corpus/stdlib/Operators.ck:1-11`.

### Gates

| rule | gate |
|---|---|
| the hard-coded precedence table stays deleted | `architecture/operators.rs::o1_no_hardcoded_operator_precedence_table` |
| the Pratt engine names no glyph | `architecture/operators.rs::o2_pratt_engine_names_no_glyph_operator` |
| no `BinOp`/`UnOp` operator enum | `architecture/operators.rs::o3_no_binop_or_unop_operator_enum` |

### Cells

Precedence and grouping — `operator_precedence_multiplicative_over_additive` ·
`operator_precedence_additive_over_shift` ·
`operator_precedence_bitand_over_bitor` · `no_associativity_is_universal` ·
`parenthesised_same_precedence_chain_runs`.

Dispatch through the declared trait — `prefix_operators_dispatch_to_their_traits` ·
`bitwise_operators_dispatch_to_their_traits` · `operator_on_an_app_declared_impl` ·
`newtype_ctor_call_as_an_operand`¹ · `plain_newtype_operator_across_a_module_boundary` ·
`tag_newtype_operator_within_one_module` · `tag_newtype_operator_across_a_module_boundary`.

Signedness selection at the floor — `div_selects_sdiv_for_signed_and_udiv_for_unsigned` ·
`ord_selects_slt_for_signed_and_ult_for_unsigned` ·
`shr_selects_arithmetic_for_signed_and_logical_for_unsigned` ·
`integer_division_by_zero_traps`.

Short-circuit — `logical_and_short_circuits_its_right_operand` ·
`logical_or_short_circuits_its_right_operand` · `logical_operators_have_an_if_body`.

The closed glyph set — `undeclared_glyph_is_a_lex_error` ·
`doubled_star_is_not_a_pow_operator` · `there_is_no_try_postfix_operator` ·
`app_cannot_declare_a_new_operator_glyph` · `app_operator_declaration_is_silently_ignored`.

Operand pairs that have no impl — `string_plus_string_is_unresolved` ·
`float_rem_is_unresolved` · `mixed_sign_add_is_unresolved` ·
`narrow_operand_with_a_bare_int_literal_is_unresolved` ·
`heterogeneous_add_coerces_and_delegates`.

`++` and its bound — `concat_computes_the_result_bound` ·
`concat_computed_bound_over_size_max`.

¹ spelled `newtype_ctor_call_as_an_operator_operand` in the tree.

---

## Open (owner)

- Which cross-pairs are blessed — the numeric promotion lattice — is the
  owner's ratifiable set, authored per pair. `plan_operators.md:148-150`
- The operand-pair predicate bound named by `plan_traits.md` does not parse;
  recorded as `operator_predicate_bound_does_not_parse`.
- Whether an app may declare an operator at all is unsettled; the two cells
  `app_operator_declaration_is_silently_ignored` and
  `app_cannot_declare_a_new_operator_glyph` carry the record.
