# Syntax

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

The grammar's future — the grammar as CkLang content over a generic engine —
is [plan_grammar.md](../plan_grammar.md), an ACTIVE plan. This file states the
surface; it does not restate that plan.

---

## SOLL

### Four punctuation operators, one job each

| symbol | job |
|---|---|
| `::` | path / type-member projection |
| `.` | member access on a **value** — reads a member's value |
| `<>` | generic parameters |
| `[]` | indexing |

### `::` after a value is two operators

Disambiguated by the next character (locked 2026-05-28, amended to the
two-surface law 2026-07-17):

- `x::<T>` — **specialization**: fills an unresolved generic; does not change
  the value.
- `x::Name<...>` — **coercion**: reshapes the value. It is the same operation as
  `let x: T = e` (see [values.md](values.md)).

Writing a coercion with angle brackets on a value receiver is `E0747`.

`::` followed by a letter is coercion only when the receiver is a **value**. On
a module or type head it is member access (`Floor::mmap`) — resolved by what the
head names, never by convention. — `plan_values_02.md:134-141`

The turbofish is **the** universal explicit pin: generic calls, variant
references, empty-collection literals. Arguments never pin (owner lock,
2026-07-02) — a generic call with no turbofish is a hard `E0706` per parameter.
A bare scalar instead uses letter-form coercion (`8::u8`), a distinct CST node.
There is no literal-suffix sugar (`8_u8`); sugar is deferred until a
load-bearing case justifies it.
— `docs/impl/type-system/inference.md:25-34,56-65,94-111`

### Method syntax is sugar

`r.f(a, b)` is always sugar for the `::` path call naming the trait or module,
with the receiver bound **last** (data-last). See [traits.md](traits.md).

### Three algebras, lexically disjoint

They never mix in one expression. — `docs/syntax.md` (superseded),
`plan_values_02.md:378-394`

| algebra | spelling |
|---|---|
| type | words: `is`, `is not`, `and`, `or`, `not` |
| value-logical | symbols: `&&`, `\|\|`, `!`, `==`, comparisons |
| bitwise | `&`, `\|`, `^`, `~`, `<<`, `>>` |

> **No mixed-semantics expression.**

`is` / `is not` bind tighter than `not`/`and`/`or` in value position. Precedence
for the value-logical symbols is declared in `Operators.ck` — see
[operators.md](operators.md) — and there is **no associativity anywhere**.

### Statements and blocks

- `let` and `;` are mandatory and greppable by design; there is no
  bare-assignment surface.
- `if` and `match` are the only branch primitives. `if` desugars to `match` with
  a synthetic guard binder and adds no HIR or Floor node.
- The two brace-terminated primaries are legal in statement position
  (`BlockExprStmt`, owner ruling 2026-08-10).
- `while<N> Expr Block` (owner decision, 2026-07-02) — every loop carries a
  declared bound. Recursion is spelled `fn rec<N> name(...)`, reserving `N+1`
  frames.
- One mutation operator: `with` (copy) and `with mut` (in place, `uniq` receiver
  only). `freeze` is the sole `uniq → imm` transition.
- Destructuring binders exist for `let`, for actor `state`, for `receive`
  payloads and for `spawn` results. The binder is surface only: how many
  instances of an actor can exist is the `Program.ck` roster's answer, declared
  and reserved at startup (#17) — a `spawn` never widens that number, and a
  rostered type that is also spawned is refused (#48). See
  [actors.md](actors.md) · [modules.md](modules.md).

### Literals declare their own syntax

Backtick `` `…` `` is the `PatternLit` token — scanned raw, with no escape
table — and is the spelling of every literal `pattern` and every future grammar
production. A literal's syntax is declared in CkLang, not built into the lexer;
see [literals.md](literals.md).

### What has no syntax

There is no `?`/`Try` postfix, no `**` power operator, no associativity
declaration, no `use` import, no `pub` keyword, no nested modules, no
literal-suffix sugar, and no operator glyph an application may invent.

---

## IST

### Gates

The operator surface is gated by `architecture/operators.rs` (O1–O3), the
literal surface by `architecture/literals.rs::no_name_keyed_literal_type_branch_in_front_end`,
and the two turbofish surfaces by
`architecture/values.rs::v4_two_turbofish_surfaces_stay_distinct`.

Front-end fixtures live in `tests/lex/`, `tests/parser/`, `tests/resolve/` and
`tests/types/`, reconciled by `ck_driver/tests/conformance.rs`, which also
carries the untrapped-diagnostic ratchet (`MAX_UNTRAPPED_DIAGNOSTICS`, target 0).

### Cells

Control flow — `if_else_value_result` · `if_else_if_chain` ·
`if_without_else_unit` · `if_nested_in_branch` · `if_record_result` ·
`if_guard_in_while_body` · `if_guard_writes_let_mut` ·
`match_statement_position` · `explicit_return_statement`.

Turbofish and annotations — `positional_tuple_turbofish_pin` ·
`generic_record_literal_pinned_by_turbofish` · `generic_record_literal_unpinned` ·
`const_generic_fn_call` · `let_annotation_is_not_compared_to_its_initializer` ·
`let_annotation_names_an_undeclared_type` · `fn_signature_names_an_undeclared_type`.

Glyphs — `undeclared_glyph_is_a_lex_error` · `doubled_star_is_not_a_pow_operator` ·
`there_is_no_try_postfix_operator` · `no_associativity_is_universal` ·
`parenthesised_same_precedence_chain_runs`.

Names — `two_fns_of_one_name_are_not_an_overload_set`.

---

## Open (owner)

- Value-level identifier casing (`snake_case` vs `camelCase`) is undecided.
  `docs/open-questions.md`
- Path aliases (`alias N = …`) are v2 only. `docs/modules.md`
- `const` evaluation rules and the shape of `build.ck` remain open.
  `docs/open-questions.md`
