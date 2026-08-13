# Literals

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

The types that *use* this mechanism are [world-types.md](world-types.md).

---

## SOLL

### A literal is a regular language — that is THE LINE

> THE LINE (`plan_literals` §1): a literal is a REGULAR language — finite
> structure, no recursion, no nesting, linear scan, no backtracking. That
> boundary is why literals may live in the lexer at all; anything context-free
> is the PARSER's, a separate phase. So this DSL is EXACTLY as expressive as
> literals require and no more — bounded-everything applied to lexing itself.
> — `LiteralDSL.ck:15-19`

> The Rust engine implements this set and nothing else; a new form is a variant
> HERE + the engine, pinned closed by an arch-test. NO whole-lexeme alternation,
> NO recursion, NO unbounded `*` — those are the parser's, one rung up.
> — `LiteralDSL.ck:70-72`

Every real-world literal — money, geo, colour, date, IP — is a regular language.
— `plan_literals.md:24`

### A type claims its own syntax

A `newtype` claims a literal syntax by composing `Literal<T>` and supplying one
`impl Literal<T>` block: — `plan_literals.md:44-54`, `LiteralDSL.ck:43-47`

```
trait Literal<T> {
   const markers: List<Marker, 4>
   const pattern: Pattern            // Pattern = String<256>, spelled in backticks
   fn    from_literal(caps: Captures) -> T
}
```

There is exactly one impl syntax, `impl Literal<T>`. **No `impl … for …` form
exists anywhere in CkLang.** — `plan_literals.md:52-53`, `LiteralDSL.ck:30-31`

`data Marker { Prefix(String), Suffix(String), Embedded(String) }` — settled.
Every literal needs a lexically unambiguous marker; a claim with none is
rejected at settle time, and marker uniqueness is checked in the same error
family as effect uniqueness (`E0501`) and duplicate `mod` (`E0602`).
— `plan_literals.md:174-185,252-253`

`pattern` subsumes any "shape" tag: there is **no closed `Shape` enum in Rust**.
— `plan_literals.md:66-67`

### The closed vocabularies

Character classes — `digit hex alpha alnum sign ws`, each a bounded
`List<CharRange, 8>` (owner decisions, 2026-07-11). — `LiteralDSL.ck:23-24,57-65`

Grammar nodes — `data Form { Class · Char · Seq · Alt · Repeat · Optional ·
OneOrMore · Capture · Sep }`. — `LiteralDSL.ck:86-96`

Capture typing is a closed table: `digit`/`hex` → `Int` · `digit+ '.' digit+` →
`Float` · a single `Char`/`Alt` → `Char` · `alpha+`/`alnum+` → `String<N>` ·
`p?` → `Option<T>` · a const sub-pattern → its own type. Integer captures are
`Int` (`i64`) by owner default, 2026-07-11. — `LiteralDSL.ck:104-115`

`Captures` is not a fixed record: the checker **synthesizes** a structural record
from the pattern's named captures and types `from_literal`'s parameter with it.
— `LiteralDSL.ck:37-41`

### `from_literal` is const-evaluable

Its sublanguage is capture fields, Prelude arithmetic, const-folding `if`/`match`,
the constructor and bounded `while<N>` loops. No I/O, no allocation. `??` was
removed from it (owner ruling, 2026-07-19) pending a content-driven glyph
vocabulary. — `plan_literals.md:254-267`, `LiteralDSL.ck:117-126`

### The pipeline

```
lex    → one TypedLiteral { claim, captures, span }
parse  → unchanged
check  → claim → TypeId; the literal self-types; fail-soft to Unknown
lower  → const-eval from_literal to iconsts — no bridge, no per-literal arm
```
— `plan_literals.md:151-170`

The matcher itself is CkLang (`LiteralDSL.ck:161-497`), interpreted at compile
time by a generic bounded evaluator and memoised per stdlib fingerprint.
— `plan_literals.md:220-227`

### Rust holds mechanism, CkLang holds content

> The pattern DSL is no longer an open fork: it is a canonical root unit,
> `LiteralDSL.ck` … The originally-planned Rust bounded-regular engine is
> deleted from the plan unbuilt. — `plan_literals.md:71-75`

This is the principle [plan_grammar.md](../plan_grammar.md) inherits and lifts
one rung, from regular to bounded context-free.

---

## IST

### Where it lives

`src/rust/crates/ck_types/src/bounded_eval.rs` is the generic evaluator;
`src/rust/crates/ck_driver/src/matcher_eval.rs` memoises the compiled matcher
per stdlib fingerprint (`MEMO_CAPACITY = 2`).

### Gates

| rule | gate |
|---|---|
| no name-keyed literal-type branch in the front end | `architecture/literals.rs::no_name_keyed_literal_type_branch_in_front_end` |
| claims settle to a unique marker table | `ck_driver/tests/literal_claims_settle.rs` |
| a bad claim is refused | `ck_driver/tests/literal_claims_negative.rs` |
| the typed-literal token round-trips | `ck_driver/tests/typed_literal_lex.rs` |
| the matcher evaluates | `ck_driver/tests/matcher_eval_run.rs` |
| a date literal reaches the binary | `ck_driver/tests/date_literal_run.rs` |

### Cells

Folding — `date_literal_folds_to_epoch_days` · `time_literal_folds_to_nanoseconds` ·
`color_literal_parks_on_its_optional_capture` · `color_literal_alpha_form_parks_too` ·
`timespan_seconds_literal_parks` · `timespan_millis_literal_parks`.

Lexing — `datetime_literal_does_not_lex` · `geo_literal_does_not_lex` ·
`money_eur_literal_does_not_lex` · `money_usd_grouped_literal_does_not_lex` ·
`timespan_multi_group_literal_does_not_lex` · `money_usd_prefix_literal` ·
`money_usd_suffix_literal`.

Positions — `date_literal_as_a_fn_argument` · `date_literals_as_list_elements` ·
`date_literals_as_match_arm_values` · `temporal_literals_in_a_record_field` ·
`money_literal_in_a_record_field`.

---

## Open (owner)

- Whether and when `String`/`List` literals retrofit onto the same `Literal<T>`
  claim path, replacing the hardcoded checker bindings — "the only open
  sequencing call". `plan_literals.md:198-201,269-273`
- The `??` return path is pending a content-driven glyph vocabulary (debt #48,
  the novel-glyph lexer). `plan_literals.md:262-267`
- Debt #71: the fold has no decode for an optional-capture shape tag, which is
  why several shipped claims park. The cells above carry the record.
