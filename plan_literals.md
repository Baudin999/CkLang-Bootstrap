# plan_literals.md — how a `newtype` claims a literal form

This settles **§4d·2 of `plan_values_02.md`**: how a world-type (`Color`, `Money`,
`Geo`, `Date`, …) claims its literal syntax (`#12121200`, `$12.15`, `40.7128°N …`)
**in `Types.ck`, as CkLang** — never as a Rust `sigil → type` table. It also
draws the line between what the **lexer** does (this doc) and what the **parser**
will do (a later, separate design).

It is not a log. It is the set of rules the code must obey, stated once.

## 0. The one principle — content in CkLang, a generic engine in Rust

Every piece of *what a literal is* — its markers, its grammar, its meaning — is
**CkLang data in `Types.ck`**. The Rust lexer is a **generic, content-free
engine**: it matches patterns it is *handed*, and knows nothing about `Color` or
`Money`. This is the floor-drift lock (`CLAUDE.md`) generalized to the front end:
**Rust holds mechanism, CkLang holds content.** The forbidden thing — a Rust
`# → Color` map — never exists; what exists is a generic matcher plus a
**`Types`-derived** binding table, settled exactly as `VariantTags` /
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
trait Literal<T> {
  const markers: List<Marker, 4>       // ≥1, each positioned: Prefix / Suffix / Embedded
  const pattern: Pattern               // a bounded regular grammar with named captures
  fn   from_literal(caps: Captures) -> T   // captures → representation; const-evaluable
}
```

The claimed type is the trait's **parameter** (`Literal<Color>`), exactly like `Add<T>`
/ `Ord<T>` — there is **one impl syntax, `impl Literal<T>`; there is no `impl … for …`
form anywhere in CkLang**. A `newtype` `composes Literal` to declare it claims a literal,
and a separate `impl Literal<T>` block supplies the claim (the `Types.ck` form).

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

## 3. The pattern DSL — SETTLED in `LiteralDSL.ck` (owner, 2026-07-11)

The pattern DSL is no longer an open fork: it is a canonical root unit,
**`LiteralDSL.ck`**, whose own matcher (`match_literal` / `capture_shape`) is
authored in CkLang and executed by the generic bounded evaluator (content in
CkLang, mechanism in Rust — §0; the redesign is Implementation-plan item 2). The
originally-planned Rust bounded-regular engine is deleted from the plan unbuilt.
`LiteralDSL.ck` declares three closed things, each
pinned by an arch-test like the closed `intrinsic.<op>` registry:

1. **The character classes** (the CONTENT the engine matches) — the closed set
   `digit hex alpha alnum sign ws`, each a bounded list of `CharRange`s.
2. **The closed grammar-form set** (`data Form`) — every pattern node is exactly one:
   `Class` · `Char` (`'x'`) · `Seq` (juxtaposition) · `Alt` (finite single-char, `'N'|'S'`)
   · `Repeat` (`p{k}`/`p{k,m}`) · `Optional` (`p?`) · `OneOrMore` (`p+`, bounded by the
   capture width) · `Capture` (`<name: p>`) · `Sep` (`digit+ sep ','`). **No**
   whole-lexeme alternation, **no** recursion, **no** unbounded `*` — those are the
   parser's, one rung up.
3. **The capture-typing rule** — the closed table mapping a capture's pattern shape to
   `caps.name`'s type, so a `from_literal` body type-checks: `digit`/`hex` runs → `Int`;
   a decimal shape (`digit+ '.' digit+`) → `Float`; a single char / `Alt` → `Char`;
   `alpha+`/`alnum+` → `String<N>`; `p?` → `Option<T>`; a `const` sub-pattern → its
   shape's type. (Integer captures are `Int` — owner default.)

Sub-patterns compose as ordinary `const Pattern`s in `LiteralDSL.ck` (or `Types.ck`),
referenced by bareword in a capture:

```ck
const NS:  Pattern = `'N' | 'S'`               // Char
const EW:  Pattern = `'E' | 'W'`               // Char
const deg: Pattern = `digit+ '.' digit+`       // Float
```

The full grammar, with the surface-spelling table and the capture-typing table, is
**`LiteralDSL.ck`** — that file is canonical; this section summarizes it.

## 4. Worked examples (these are the law, not illustrations)

**Color** — one prefix marker, an optional trailing group:

```ck
newtype Color = u32  composes Literal, Ord, Equals, Show

impl Literal<Color> {
  const markers = [ Prefix("#") ]
  const pattern = `<rgb: hex{6}> <a: hex{2}>?`          // #RRGGBB or #RRGGBBAA
  fn from_literal(c) = Color(pack(c.rgb, match c.a { Some(v) -> v, None -> 0xFF }))
}
```

**Money** — *two* markers per currency, and the separators live in the pattern so
locale (thousands vs decimal) is explicit; US and EU are the same claim with the
separator roles swapped:

```ck
newtype Money<currency: Currency> = i64  composes Literal, …   // i64 minor units

impl Literal<Money<USD>> {
  const markers = [ Prefix("$"), Suffix("USD") ]
  const pattern = `<whole: digit+ sep ','> '.' <cents: digit{2}>`   // $1,000.50
  fn from_literal(m) = Money(m.whole * 100 + m.cents)
}
impl Literal<Money<EUR>> {
  const markers = [ Prefix("€"), Suffix("EUR") ]
  const pattern = `<whole: digit+ sep '.'> ',' <cents: digit{2}>`   // €1.000,50
  fn from_literal(m) = Money(m.whole * 100 + m.cents)
}
```

**Geo** — two captures, and the `°` + direction letters *are* the disambiguating
marker:

```ck
newtype Geo = (| lat: f64, lon: f64 |)  composes Literal, Ord, Equals, Show

impl Literal<Geo> {
  const markers = [ Embedded("°") ]
  const pattern = `<lat: deg> '°' <latd: NS> ' ' <lon: deg> '°' <lond: EW>`  // 40.7128°N 74.0060°W
  fn from_literal(g) = Geo(signed(g.lat, g.latd), signed(g.lon, g.lond))
}
```

## 5. The pipeline — lex → parse → check → lower

The compiler compiles `Types.ck` first (it is cached — the always-present
built-in unit, `docs/modules.md` "Stdlib"), and **settles a `LiteralClaims`
table** — `(markers, pattern, from_literal FnId, TypeId)` per `composes Literal`
type — the same way it settles `VariantTags`. That table is threaded three ways:

- **lex** — the generic engine is handed the marker set + per-marker patterns. On a
  match it emits **one** `TypedLiteral { claim, captures, span }` token. It names no
  type.
- **parse** — a literal expression node carrying the `TypedLiteral`.
- **type-check** — `claim → TypeId`: the literal **self-types** to its `Types`
  newtype (`plan_values_02.md` §1.1, from the literal text alone). Fail-soft to
  `Unknown` until `Types` registers the type — exactly as `List` does today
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
  `Literal` claim in `Types` shrinks the last hardcoded literal→type bindings —
  this mechanism *removes* special cases, it does not add one.
- **The parser is the deferred sibling.** Context-free, recursion-bounded — the same
  pattern-in-CkLang shape, one rung up. Owner has specific ideas; separate plan.

---

# Implementation plan

Depends on `plan_values_02.md` **Step 5** (`String<N>` proves the newtype-with-bound
+ trait/coherence path this reuses); is the substance of its **Step 6**. Adds real
surface (a pattern engine) but **zero type-name branches** — the engine is generic,
all content is `Types` — so `plan_values`'s reduction-budget expectation 2 (the
R5 line) holds.

1. **`LiteralDSL.ck`** — the claim vocabulary (`Marker`, `Pattern`, `Captures`, the
   `Literal<T>` trait), the character classes, the closed `data Form` grammar set, and
   the capture-typing rule. Pure CkLang; a root unit. (Already authored.)
2. **The matcher — `LiteralDSL.ck` itself, run by a generic bounded evaluator**
   (owner-adopted redesign 2026-07-19). The originally-planned Rust bounded-regular
   engine is **DELETED FROM THE PLAN UNBUILT**. Instead the split is:
   - **Rust grows ONE generic mechanism** — the OQ#25 const-eval engine
     (`ck_types/src/const_eval.rs`) becomes a **bounded compile-time evaluator** of
     CkLang HIR (`ck_types/src/bounded_eval.rs`, slice 8b): expression forms, a
     synthetic memory (`mmap`/`handle_at`/`load`/`store` by opcode + turbofish
     width), `while<N>` bound enforcement, a step budget. It is content-free — no
     `Form` enum, no char-class table, no marker char, no literal content ever
     enters Rust (pinned by arch-rule R8, extended to `bounded_eval.rs`).
   - **CkLang grows the actual matcher** — `LiteralDSL.ck` gains `match_literal` /
     `capture_shape`, authored in the RouteParser span idiom (spans over text,
     `while<N>` + `let mut` cursors, a small scratch frame). The evaluator runs it
     at compile time. The character classes are CkLang predicate fns; the closed
     `data Form` + surface-spelling table remain the declarative SPEC the matcher
     interprets lockstep.
   - **Stage 2 (next phase, after actors): the self-host seam.** The compiled
     matcher replaces the interpreter — the same `LiteralDSL.ck` source, run
     natively instead of interpreted. The interpreter is the bootstrap; the
     compiled form is the destination.
3. **`LiteralClaims` settle pass** (driver) — extract `(markers, pattern,
   from_literal, TypeId)` from `Types`'s compiled form; enforce marker-uniqueness
   (§6·3, new diag); thread to lex / check / lower (the `VariantTags` precedent).
4. **Check** (`ck_types`) — `claim → TypeId`; literal self-types (§5), fail-soft to
   `Unknown` until registered.
5. **Lower** (`ck_lower` / `ck_codegen`) — const-evaluate `from_literal` over the
   captures to the newtype's repr (§5), reusing the generic value-type lowering; no
   per-literal arm.

## Settled (owner decisions, 2026-07-11)

- **The DSL — SETTLED in `LiteralDSL.ck`** (§3): the closed character-class set
  (`digit hex alpha alnum sign ws`), the closed `data Form` grammar set, and the
  capture-typing table. No longer an open fork.
- **`Marker` spelling — SETTLED**: `data Marker { Prefix, Suffix, Embedded }`
  (`Prefix("#")`, `Suffix("USD")`, `Embedded("°")`), in `LiteralDSL.ck`.
- **`from_literal` — SETTLED as a foldable sublanguage** (§5): capture fields +
  Prelude arithmetic + const-folding `if`/`match` + the constructor + **bounded
  loops (`while<N>`)**, no I/O, no allocation. (owner ruling 2026-07-19:
  bounded-everything makes compile-time execution decidable — the evaluator is
  exactly as strong as the language's boundedness; still not a general CTFE,
  nothing unbounded enters the compiler.) A constant literal folds to
  `iconst`(s); it is neither a general CTFE nor a runtime call. (The
  suffix/embedded scanner strategy of §6·2 is a mechanical lexer detail, not a
  language fork.) (`??` removed from the fold
  sublanguage (owner ruling 2026-07-19): today it would require Rust growth (the
  lexer glyph table — the novel-glyph lexer is open debt #48), so Option handling
  is const-folding match; `??` may return only as pure CkLang content — an
  `Operators.ck` row + a `Prelude` trait impl, zero Rust — once the glyph
  vocabulary is content-driven.)

## Remaining fork (owner decision)

- **`String` / `List` retrofit timing** — move their literals onto the `Literal`
  path now, or after the world-types land (§7). The only open sequencing call.
