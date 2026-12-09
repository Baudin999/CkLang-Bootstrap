---
kind: information
subjects: [syntax, traits-and-guards]
named-by: user
born: 2026-10-29
---
# A type claims its own literal syntax in CkLang; the stdlib's literals are the language, a user's are seen where imported

`$123.23` is as much a literal as `2`. A type such as `Money`, `Color`, `Geo` or a length claims its literal syntax through the `Literal<T>` trait, written in CkLang, as `tests/stdlib_parked/LiteralDSL.ck` lays out: one or more markers that trigger it, such as `#` or `$`, a pattern in a small regular grammar, and `from_literal`, which turns the captured parts into the value. The compiler knows no money and no color; it reads the claims.

The claim decides the literal's type: `let x = 12%` makes `x` a `Percent` with no type written. The markers stand in
the impl's head as value parameters known while compiling, `impl Literal<Percent, suffix: "%">`. A literal never holds a
space.

A type that claims a marker is written with it: `let p: Percent = 30` is refused, and the type that also wants plain
numbers claims them with a markerless `impl Literal<Percent>`. Each claim's `from` names its own error in its own
signature, `fn from(body: Int) -> Percent or TooLarge`, bound like every fresh name in a pattern; the caller never picks
it.

A marker has one owner: the first claim on it wins, and a second claim on the same marker is refused where it is
declared. A marker is never also an operator: `%` is a literal marker, so the remainder becomes the word operator `rem`: `17 rem 5` is 2.

Where a claim is seen:

- The stdlib's claims, such as money, lengths, colors and coordinates, are seen everywhere, like `Int`. They are the language, and no file imports anything to write `$123.23`.
- A claim in a user's library is seen where its type is imported.
- A user claim whose marker overlaps a stdlib marker is refused where it is declared, so `$` always means money.

A literal of one domain never mixes with another's by itself: `$123.00 + 60€` is refused, because currencies need a rate, which goes through `convert`.

## Why
In the user's words: "for me $123.23 is the same as 2 as an int. We do not need to import anything to define an int. We should not need to import anything to define money", and "this is a foundation of CkLang". Users extend the language the same way, "with anything they want as literal values". Scoping a user's claim by import keeps one name, one meaning in every file while letting two libraries claim the same marker; refusing an overlap with the stdlib keeps the language's own literals fixed. The July design in `LiteralDSL.ck` still holds, though the way it was implemented may not. On `12% % 5%` the user
asked "what does that even mean?": a glyph is a marker or an operator, never both, and "first declaration wins, if
there is another literal with `%` that becomes an error".

## Edges
- refines -> grammar-in-cklang
- refines -> convert-between-domains
- defined-in -> file:tests/stdlib_parked/LiteralDSL.ck
