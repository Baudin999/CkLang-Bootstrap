---
kind: information
subjects: [syntax, compiler-pipeline]
named-by: claude
born: 2026-10-29
---
# A claimed literal is one glued token the lexer reads by a fixed rule, matched against the claims after parsing

A literal never holds a space: that is a hard rule. So the lexer needs no claims to know where a literal ends. A glued run
that starts with a digit or a symbol, such as `12%`, `$12.99` or `52°22'N`, is one raw literal token, read by a fixed
rule. A glyph is a marker or an operator, never both, so a run ends at whitespace, a bracket or separator
(`) ] } , ;`, and `<` `>`), or a glyph declared as an operator; anything else belongs to the literal, `'` included. A `.`
belongs when a digit follows it, as in `$12.99` or `1.5km`, and ends the run otherwise, so `12%.twice()` reads a
method on the Percent. So
`$12.99` and `52°22'N` are one token each, and `1+2` and `x*2` stay what they are. What a marker may be is exactly what
that boundary lets through, and a claim on anything else is refused where it is declared. Plain numbers, strings and
chars keep their own readers. A word glued to a number body, `EUR23.44` or `x12`, the lexer reads by the same fixed rule
without claims, and the checker decides late: a word a prefix claim owns is a marker, never part of a name, so while
`EUR` is claimed `EUR23.44` is Money and a name `EUR2` is refused where it is declared; a word no claim owns, `x12` or
`MAX2`, stays a name. Once every file is parsed, every claim is known, and the
checker matches each raw literal against them: the claim whose marker and pattern fit decides the literal's type, and
its `from_literal` runs while compiling. A literal no claim fits is refused at the literal, with the type information
the checker has there.

Every file is lexed once, and no file has to come before another: a claim may be used in the file that declares it, as
`Percent` is used beside its own claim.

The hard part is still `from_literal`: turning `$123.23` into a `Money` runs CkLang at compile time, once per literal,
through the one evaluator.

## Why
The user chose to match late over lexing in two steps: the claims are collected once all files are parsed, so no file
waits for another and a claim works in its own file. "Literals are not allowed to have spaces. That's a hard rule", which
is what lets the lexer find a literal's end without knowing any claim.

## Edges
- implements -> literal-claims
