# 6. Operators

**The compiler holds no built-in `+`.** No hidden precedence, no operator table
compiled into the parser, no special case for integers.

`Operators.ck` *is* the table. It is a file in the standard library, written in
CkLang, and the parser is a generic precedence-climbing engine fed by its
declarations. Delete a declaration and its symbol becomes a lex error. Add one
and the language has a new operator — a one-file change.

```ck
operator infix + {
   precedence: 9,
   trait: Add<A, B, R>,
} (a: A, b: B) -> R = trait.add(a, b)
```

Four parts: the fixity, the glyph, an attribute block, and a body.

---

## What an application desugars to

```
a + b  →  trait.add(a, b)  →  the resolved impl Add<A, B, R>  →  Floor::iadd
```

`trait` is the witness parameter named by the `trait:` field. Resolution picks
the unique impl by the **operand pair** `[A, B]` — coherence guarantees exactly
one — and `R` is the output that pair determines
([chapter 7](07-traits.md)).

Binary-op traits are the fully general `Op<A, B, R>`, so `Time - Time` and
`i8 + f32` are ordinary rows, not carve-outs. Comparisons bind `<T>` and are
**homogeneous** — you do not order or equate across types. Unary ops bind `<T>`.

---

## The precedence ladder

Higher binds tighter. C-ordered.

| prec | operators | trait | notes |
|---:|---|---|---|
| 11 | `-a` `~a` `!a` | `Neg<T>` `BitNot<T>` `Not<T>` | prefix unary |
| 10 | `*` `/` `%` | `Mul` `Div` `Rem` | |
| 9 | `+` `-` | `Add` `Sub` | `+` is **purely numeric** — never concat |
| 8 | `++` | `Concat<A, B, R>` | on `String` and `List`; result bound is the **sum** of the operand bounds |
| 7 | `<<` `>>` | `Shl` `Shr` | |
| 6 | `<` `<=` `>` `>=` | `Ord<T>` | homogeneous |
| 5 | `==` `!=` | `Equals<T>` | the trait is `Equals`, never `Eq` |
| 4 | `&` | `BitAnd` | |
| 3 | `^` | `BitXor` | bitwise xor — **never** exponentiation |
| 2 | `|` | `BitOr` | |
| 1 | `&&` | — | no witness; the body is an inline `if`, so it short-circuits |
| 0 | `\|\|` | — | likewise |

`pow` has no operator symbol at all. `^` means xor and only xor, because a
symbol that means two things in two languages is a symbol that will mean the
wrong one in a review.

`&&` and `||` carry no `trait:` field. Their bodies are written out:

```ck
operator infix && {
   precedence: 1,
} (a: Bool, b: Bool) -> Bool = if a { b } else { false }
```

Short-circuiting is not a compiler behavior here. It is what that body does.

---

## There is no associativity

*(DELIVERED — and it is the rule people trip on first.)*

An operator declares **only** its precedence. Never left, right, or none.
Chaining two operators at the *same* precedence does not parse:

```ck
fn main() -> Int = 1 + 2 + 3
```

```
error[E0146]: same-precedence operators do not chain without parentheses
(no associativity is universal); write `(a op b) op c`
```

Write the grouping:

```ck
fn main() -> Int = (1 + 2) + 3
```

Precedence still orders *different* operators — `a + b * c` is `a + (b * c)`,
because `*` binds tighter. Only same-precedence chains need the parentheses.

### Why

Associativity is mathematical reasoning about whether `(a·b)·c == a·(b·c)`. It
matters to a compiler that *reassociates* — for memoization, for vectorization —
and that is a separate analysis, not a property the surface language should
spell. For floating point it is false. For saturating arithmetic it is false.
For a `Concat` whose result bound is the sum of its operands it is a question
about types.

So the surface language declines to guess, and you write what you mean. In
practice this reads worse for two lines and better for the next two hundred:

```ck
fn is_space(b: byte) -> Bool = ((b == 32) || (b == 9)) || ((b == 13) || (b == 10))
```

You can see at a glance which comparisons pair. In a language with
associativity, you would be reading precedence rules instead.

Generated code is bound by the same rule, which is why the actor desugar emits
explicit left folds — `((a + b) + c)` — rather than chains.

---

## Declaring a new operator

Add a row. That is the whole procedure:

```ck
operator infix <=> {
   precedence: 6,
   trait: Compare<T>,
} (a: T, b: T) -> Int = trait.compare(a, b)
```

The grammar names the *class* `glyph`, never the members, so a new operator
needs no grammar edit. The lexer's glyph table and `Operators.ck` are reconciled
against each other on every test run, in both directions: a glyph the lexer can
emit that no declaration mentions fails, and a declaration the lexer cannot
scan fails.

> **DELIVERED — with one boundary.** Operator declaration is the *standard
> library's* privilege. An application that declares a new operator glyph is
> refused, and an application-level `operator` declaration is silently ignored
> (cells `app_cannot_declare_a_new_operator_glyph`,
> `app_operator_declaration_is_silently_ignored`). The ladder is one table for
> the whole program, which is what makes it readable.

---

## Three algebras, lexically disjoint

Law 2 shows up here as a lexical rule you can check by eye:

| algebra | spelled with | example |
|---|---|---|
| value logic | symbols | `a && b`, `!x` |
| bit algebra | symbols | `a & b`, `~x`, `a ^ b` |
| type algebra | **words** | `T is i8 or i16`, `x is not Empty` |

The type algebra never uses a symbol, and the value algebras never use a word.
You can tell which world an expression lives in without reading its operands.

---

**Next:** [Traits, impls and coherence](07-traits.md)
