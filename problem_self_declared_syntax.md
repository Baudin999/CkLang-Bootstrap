# Problem class: the language cannot yet declare its own syntax

**Cells: 6** · **The largest DESIGN gap on the board, not an implementation gap.**

CLAUDE §0 says the language declares its own syntax. Today the WORD half of
that is real — a type can claim a literal form via `impl Literal<T>` — and the
SYMBOL and GRAMMAR halves are not built at all. Worse, the one mechanism that
IS built has captured a general facility: **any trait carrying a `const` field
is read as a literal claim**, so the rung above literals cannot be spelled
without colliding with the rung below.

## The mechanism

Four gaps, one of which is a genuine bug and three of which are unbuilt
features:

1. **A trait `const` is hardwired to mean "literal pattern".** This is the bug.
   `trait Syntax<T> { const production; … }` is `trait Literal<T>` one rung up,
   and the claim machinery grabs it. So does a trait `const` holding a plain
   integer with nothing literal about it. Until this is separated, the grammar
   rung cannot exist. **2 cells.**
2. **The operator glyph table is the Rust lexer's, and it is closed.** No
   declaration can introduce a glyph. **1 cell.**
3. **The `where` grammar accepts only `T is Trait`.** The operand-pair
   predicate bound `where Add<A, B, R>` named by `plan_traits.md` §1a is
   unbuilt. **1 cell.**
4. **A recursive `data` has no depth spelling**, and `LiteralDSL`'s character
   classes are not visible to the grammar rung above them. **2 cells.**

## The cells

| cell | observed | gap |
|---|---|---|
| `grammar_trait_const_makes_any_impl_a_literal_claim` | `typecheck: E0755, E0751` | 1 — the CAUSE, isolated |
| `grammar_syntax_claim_impl_is_read_as_a_literal_claim` | `typecheck: E0755` | 1 — the consequence |
| `app_cannot_declare_a_new_operator_glyph` | `typecheck: E0140, E0141, E0142, E0143, E0013, E0037, E0038, E0013` | 2 |
| `operator_predicate_bound_does_not_parse` | `typecheck: E0118, E0019` | 3 |
| `grammar_type_level_recursion_depth_is_not_spelled` | `typecheck: E0023, E0024, E0013` | 4 |
| `grammar_terminal_names_a_private_literal_dsl_class` | `typecheck: E0302, E0302` | 4 |

## Worked examples

### 1. The cause — a trait `const` with nothing literal about it

```ck
mod Main

newtype Captures = String
record UnionDecl { cases: Int }

trait Syntax<T> {
   const depth: Int                 // an ordinary integer
   fn from_syntax(caps: Captures) -> T
}

impl Syntax<UnionDecl> {
   const depth = 8                  // no pattern, no backtick, nothing literal
   fn from_syntax(caps: Captures) -> UnionDecl = UnionDecl { cases: 42 }
}

fn main() -> Int = 0
```

"Traits carry fields" (CLAUDE §0). A trait `const` is a declared member like a
method is, and filling it is what an impl does. Here it is filled with `8` and
the compiler reads the impl as a LITERAL CLAIM — E0755, from
`ck_driver/src/compile/literal_claims.rs:487`. **This cell is the whole class's
root**: it isolates the cause with no grammar, no pattern, no DSL.

### 2. The consequence — the rung above literals

```ck
mod Main

newtype Production<depth: Size> = String<512>
newtype Captures = String
record UnionDecl { cases: Int }

trait Syntax<T> {
   const production: Production<16>
   fn    from_syntax(caps: Captures) -> T
}

impl Syntax<UnionDecl> {
   const production = `'data' <name: ident>`
   fn from_syntax(caps: Captures) -> UnionDecl = UnionDecl { cases: 42 }
}

fn main() -> Int {
  let d: UnionDecl = Syntax::from_syntax::<UnionDecl>(Captures("x"));
  d.cases
}
```

This is `plan_grammar.md` §2a, owner decision D8 — FORM A exactly as
`impl Literal<Color>` is, one rung up: a production instead of a pattern, a
syntax fold instead of a literal fold. It cannot be written, because the claim
machinery has already claimed the shape.

### 3. The symbol half — a glyph cannot be declared

```ck
mod Main

operator infix <+> {
   precedence: 10,
   trait: Add<A, B, R>,
} (a: A, b: B) -> R = trait.add(a, b)

fn main() -> Int = 42
```

Eight diagnostics, starting at E0140 (`ck_parser/src/operator_decl.rs:54`,
"expected `{` to open the operator field block") — the declaration form is
parsed for the glyphs the Rust lexer already knows and `<+>` is not one of
them. §0 says the language declares its own syntax; the symbol half of that is
still a closed table in Rust.

### 4. The predicate bound

```ck
mod Main

newtype Meters = Int composes Add

impl Add<Meters, Meters, Meters> {
  fn add(a: Meters, b: Meters) -> Meters = Meters(a.value + b.value)
}

fn sum2<A, B, R>(a: A, b: B) -> R where Add<A, B, R> = a + b

fn main() -> Int {
  let a: Meters = Meters(40);
  let b: Meters = Meters(2);
  let c: Meters = sum2::<Meters, Meters, Meters>(a, b);
  c.value
}
```

`where Add<A, B, R>` is a multi-input trait as a PREDICATE over three type
variables — `plan_traits.md` §1a. The `where` grammar accepts only `T is Trait`,
one variable, one trait. Note this is the bound that a declared operator (cell
3) would need to name its trait, so gaps 2 and 3 are the same feature seen
from two sides.

### 5. The type-level depth bound

```ck
mod Main

data rec<8> GForm {
   Tok(String<12>),
   Opt(GForm),
}

fn main() -> Int = 0
```

Bounded-everything: `fn rec<N>` carries a function's recursion bound in the
syntax and reserves N+1 frames (FS5.2); `while<N>` carries a loop's. A
recursive TYPE has the same problem and no spelling for it — so `ckc sizes`
cannot answer "how much memory can this ever use" for `GForm`, which is the
type the bounded-CF engine is written over.

### 6. The terminal layer cannot see the class below it

```ck
mod Main

record Terminal {
  width:   Size,
  classes: List<CharClass, 4>,
  extra:   List<Char, 4>,
  owner:   String<16>,
}

const ident: Terminal = Terminal {
  width: 128,
  classes: [ LiteralDSL::alpha, LiteralDSL::alnum ],   // typecheck: E0302 ×2
  extra: [ '_' ],
  owner: "LiteralDSL"
};

fn main() -> Int = 0
```

`LiteralDSL.ck:15-19` owns the REGULAR vocabulary — `digit hex alpha alnum sign
ws`, a closed set fixed by owner decision on 2026-07-11. `Grammar.ckx` is the
bounded-CF rung above it. The two rungs are supposed to compose; the lower
rung's classes are not reachable from the upper one (E0302, path resolution).

## What one fix clears

**Separate "a trait carries a `const`" from "this impl is a literal claim".**
That is the one real BUG in this class, it is two cells, and it is the gate on
everything else: no grammar rung can be spelled while any trait `const`
triggers the claim machinery.

The claim machinery should key on something narrower than "the impl fills a
`const`" — the trait being `Literal<T>` specifically, or the `const` being
declared at a pattern type. `grammar_trait_const_makes_any_impl_a_literal_claim`
is the probe: an integer `const` must be an ordinary integer `const`.

The remaining four are **design work before implementation work**, and the
repo's own rule applies: they land here when `ckc.ck` needs them, not before.

| gap | what it needs first |
|---|---|
| operator glyph declaration | a decision on how a user glyph enters the lexer |
| `where Add<A, B, R>` | the `where` grammar extended to multi-variable predicates |
| `data rec<N>` | a spelling decision, then a `ckc sizes` accounting for it |
| `LiteralDSL::alpha` from `Grammar.ckx` | a visibility decision between the two rungs |

The operator glyph and the predicate bound are one feature: a declared operator
names a trait, and naming a multi-input trait in a bound is exactly what
`where Add<A, B, R>` is for. Design them together.
