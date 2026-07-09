# plan_literals.md — how a `newtype` claims a literal form

This settles **§4d·2 of `plan_values_02.md`**: how a world-type (`Color`, `Money`,
`Geo`, `Date`, …) claims its literal syntax (`#12121200`, `$12.15`, `40.7128°N …`)
**in `Preamble.ck`, as CkLang** — never as a Rust `sigil → type` table. It also
draws the line between what the **lexer** does (this doc) and what the **parser**
will do (a later, separate design).

It is not a log. It is the set of rules the code must obey, stated once.

## 0. The one principle — content in CkLang, a generic engine in Rust

Every piece of *what a literal is* — its markers, its grammar, its meaning — is
**CkLang data in `Preamble.ck`**. The Rust lexer is a **generic, content-free
engine**: it matches patterns it is *handed*, and knows nothing about `Color` or
`Money`. This is the floor-drift lock (`CLAUDE.md`) generalized to the front end:
**Rust holds mechanism, CkLang holds content.** The forbidden thing — a Rust
`# → Color` map — never exists; what exists is a generic matcher plus a
**`Preamble`-derived** binding table, settled exactly as `VariantTags` /
`IntrinsicTargets` are settled from the interner and threaded to codegen today.

## 1. The bounded line — lexing is the *regular* fragment, with captures

Every real-world literal — money, geo, color, date, IP — is a **regular** language:
finite structure, no recursion, no nesting. So the pattern engine is only ever
**bounded regular expressions with named captures**: finite-state, linear-scan, no
backtracking, no stack. That is the whole boundary, and it is what earns literals
the right to live in the lexer at all:

- **Regular · bounded · capture-producing → the lexer** (this doc). Covers *every*
  newtype literal, by construction.
- **Recursive · nested · context-free → the parser** (deferred; a separate plan).

Hold this line and the pattern DSL cannot become a second language — it is exactly
as expressive as literals require, and no more. Bounded-everything, applied to
lexing itself.

## 2. A `newtype` claims its literal by composing `Literal`

The claim is an ordinary trait a `newtype` composes — no new keyword; `newtype` /
`trait` / `composes` already exist.

```ck
trait Literal {
  const markers: List<Marker>          // ≥1, each positioned: prefix / suffix / embedded
  const pattern: Pattern               // a bounded regular grammar with named captures
  fn   from_literal(caps: Captures) -> Self   // captures → representation; const-evaluable
}
```

- **`markers`** are the lexically-unambiguous triggers. Multiple are allowed and
  they carry a position, so `$` (prefix) and `USD` (suffix) both claim the same
  `Money<USD>`.
- **`pattern`** is the payload grammar (bounded regular, §3) that validates the
  lexeme and segments it into named captures.
- **`from_literal`** is the *meaning* — captures → the newtype's representation. It
  is **const-evaluable**, so a constant literal folds at compile time (§5). It is a
  declared-trait function, the `plan_values_02.md` §4b "not root operations" tier
  (beside `Convert`, `++`, `pow`), never a machine instruction and never a bridge.

`pattern` **subsumes** any "shape" tag: the grammar *is* the shape, declared in
CkLang, so there is no closed `Shape` enum in Rust.

## 3. The pattern DSL — bounded regular, with captures

The complete, closed operator set (the one honest lexer primitive — how bytes
become a segmented payload, the same category as "how to scan an integer"):

| form | meaning |
|---|---|
| `digit` `hex` `sign` | built-in character classes (`[0-9]`, `[0-9a-fA-F]`, `[+-]`) |
| `'.'` `','` `'°'` `' '` | a literal character, matched verbatim |
| `A \| B` | alternation **within a class only** — a finite set, e.g. `N \| S` |
| `p{k}` `p{k,m}` | bounded repetition (exact / range) |
| `p?` | optional |
| `p+` | one-or-more, **bounded** by the representation's capacity (must resolve finite) |
| `<name: p>` | a named capture — appears as `caps.name` |
| `digit+ sep ','` | a **grouping separator**: digits with `,` separators scanned and *stripped* |

Named sub-patterns are themselves `Preamble` constants, so the grammar composes and
stays entirely in CkLang:

```ck
const NS  = `N | S`
const EW  = `E | W`
const deg = `digit+ '.' digit+`
```

There is deliberately **no** cross-form alternation (whole-lexeme `A|B`), **no**
recursion, and **no** unbounded `*` — those are the parser's, not the lexer's.

## 4. Worked examples (these are the law, not illustrations)

**Color** — one prefix marker, an optional trailing group:

```ck
newtype Color = u32  composes Literal, Ord, Eq, Show {
  const markers = [ prefix "#" ]
  const pattern = `<rgb: hex{6}> <a: hex{2}>?`          // #RRGGBB or #RRGGBBAA
  fn from_literal(c) = Color(pack(c.rgb, c.a ?? 0xFF))
}
```

**Money** — *two* markers per currency, and the separators live in the pattern so
locale (thousands vs decimal) is explicit; US and EU are the same claim with the
separator roles swapped:

```ck
newtype Money<currency: Currency> = i64      // i64 minor units

impl Literal for Money<USD> {
  const markers = [ prefix "$", suffix "USD" ]
  const pattern = `<whole: digit+ sep ','> '.' <cents: digit{2}>`   // $1,000.50
  fn from_literal(m) = Money(m.whole * 100 + m.cents)
}
impl Literal for Money<EUR> {
  const markers = [ prefix "€", suffix "EUR" ]
  const pattern = `<whole: digit+ sep '.'> ',' <cents: digit{2}>`   // €1.000,50
  fn from_literal(m) = Money(m.whole * 100 + m.cents)
}
```

**Geo** — two captures, and the `°` + direction letters *are* the disambiguating
marker:

```ck
newtype Geo = (| lat: f64, lon: f64 |)  composes Literal, Ord, Eq, Show {
  const markers = [ embedded "°" ]
  const pattern = `<lat: deg> '°' <latd: NS> ' ' <lon: deg> '°' <lond: EW>`  // 40.7128°N 74.0060°W
  fn from_literal(g) = Geo(signed(g.lat, g.latd), signed(g.lon, g.lond))
}
```

## 5. The pipeline — lex → parse → check → lower

The compiler compiles `Preamble.ck` first (it is cached — the always-present
built-in unit, `docs/modules.md` "Stdlib"), and **settles a `LiteralClaims`
table** — `(markers, pattern, from_literal FnId, TypeId)` per `composes Literal`
type — the same way it settles `VariantTags`. That table is threaded three ways:

- **lex** — the generic engine is handed the marker set + per-marker patterns. On a
  match it emits **one** `TypedLiteral { claim, captures, span }` token. It names no
  type.
- **parse** — a literal expression node carrying the `TypedLiteral`.
- **type-check** — `claim → TypeId`: the literal **self-types** to its `Preamble`
  newtype (`plan_values_02.md` §1.1, from the literal text alone). Fail-soft to
  `Unknown` until `Preamble` registers the type — exactly as `List` does today
  (`docs/syntax.md`).
- **lower** — `from_literal` is **const-evaluated** over the captures, producing the
  newtype's representation words by the value-type law (`plan_values_02.md` §4a): a
  constant literal folds to `iconst`(s) — `#12121200` is a single `iconst`, no
  runtime call, the same fold as `21::<u8>`. No bridge, no intrinsic, no per-literal
  arm.

## 6. Constraints the mechanism imposes (all honest, all lexer-design)

1. **Every literal needs an unambiguous trigger.** A bare `40.7128,-74.0060`
   collides with `[40.7128, -74.0060]`, so a claim with no distinctive marker (a
   prefix sigil, or an embedded symbol like `°` / direction letters / IP dots) is
   **rejected at settle-time**. This is the real constraint on the grammar.
2. **Prefix dispatches; suffix / embedded means scan-then-classify.** `$…` dispatches
   on sight. `… USD` and geo's `°` mean the lexer speculatively scans a numeric body,
   then checks for a claiming marker to fix the type. Both are linear; suffix costs
   one speculative scan.
3. **Marker uniqueness is a settled-table check.** One marker claimed by two
   *different* types is an error, the same family as effect-uniqueness (`E0501`) /
   duplicate-`mod` (`E0602`). `$` **and** `USD` both → `Money<USD>` is fine (same
   type); `$` claimed by two types is not.
4. **A structured, multi-capture token is a bounded micro-parse.** Producing
   `Geo{lat, lon}` from one lexeme blurs "lex" and "parse" — and that is fine,
   *because it is regular* (§1). It is the on-ramp to the parser design: the literal
   recognizer is the **regular** sub-case of the same pattern-in-CkLang machinery.

## 7. Where this sits

- **Resolves** `plan_values_02.md` §4d·2 (the literal-claim construct). The remaining
  open fork §4d·1 ("exact literal grammar") is now **§3 of this doc** — a bounded DSL
  to specify, not an undesigned surface.
- **`plan_values_02.md` Step 6** consumes this: the Step-6 "literal lex/parse/check/
  lower" bullets *are* §5 here. Step 6 stays gated on §3's DSL being fixed.
- **Same path `String` / `List` retrofit onto.** Their literals type today by
  *hardcoded* checker bindings (`StringLit → String`, `[…] → List`). Moving them to a
  `Literal` claim in `Preamble` shrinks the last hardcoded literal→type bindings —
  this mechanism *removes* special cases, it does not add one.
- **The parser is the deferred sibling.** Context-free, recursion-bounded — the same
  pattern-in-CkLang shape, one rung up. Owner has specific ideas; separate plan.

---

# Implementation plan

Depends on `plan_values_02.md` **Step 5** (`String<N>` proves the newtype-with-bound
+ trait/coherence path this reuses); is the substance of its **Step 6**. Adds real
surface (a pattern engine) but **zero type-name branches** — the engine is generic,
all content is `Preamble` — so `plan_values`'s reduction-budget expectation 2 (the
R5 line) holds.

1. **`Preamble` types** — declare `Marker` (with prefix/suffix/embedded position),
   `Pattern`, `Captures`, and the `Literal` trait. Pure CkLang.
2. **The bounded-regular engine** (`ck_lex`) — a generic, content-free matcher over
   the §3 DSL. It scans by a handed pattern and yields captures; it names no type.
   This is the one new Rust mechanism, and it is *closed and bounded* by §1/§3.
3. **`LiteralClaims` settle pass** (driver) — extract `(markers, pattern,
   from_literal, TypeId)` from `Preamble`'s compiled form; enforce marker-uniqueness
   (§6·3, new diag); thread to lex / check / lower (the `VariantTags` precedent).
4. **Check** (`ck_types`) — `claim → TypeId`; literal self-types (§5), fail-soft to
   `Unknown` until registered.
5. **Lower** (`ck_lower` / `ck_codegen`) — const-evaluate `from_literal` over the
   captures to the newtype's repr (§5), reusing the generic value-type lowering; no
   per-literal arm.

## Open forks (owner decisions)

- **§3 — the exact DSL operator set + spelling.** §3 is the proposal; ratify or
  adjust it. This is the load-bearing grammar decision (was `plan_values` §4d·1).
- **`Marker` spelling + suffix/embedded dispatch** — how a position is written, and
  the scanner strategy for non-prefix markers (§6·2).
- **`from_literal` defaults** — the no-op default (a lone digit-run *is* the repr
  integer) and the exact const-eval contract for folding.
- **`String` / `List` retrofit** — move them onto the `Literal` path now, or after
  the world-types land (§7).
