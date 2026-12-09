---
kind: information
subjects: [syntax, compiler-pipeline]
named-by: claude
born: 2026-10-29
---
# A claimed literal is one glued token the lexer reads by a fixed rule, matched against the claims after parsing

A literal never holds a space: that is a hard rule. So the lexer needs no claims to know where a literal ends. A glued run
that starts with a digit or a symbol, such as `12%`, `$12.99` or `52°22'N`, is one raw literal token, read by a fixed
rule. Plain numbers, strings and chars keep their own readers. Once every file is parsed, every claim is known, and the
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
