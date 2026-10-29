---
kind: information
subjects: []
named-by: claude
born: 2026-10-29
---
# Literal claims compile into one state machine before lexing, so every file is lexed once at the speed of a hex literal

The files that declare literal claims, the stdlib and the libraries a project imports, are lexed first, by the core lexer, since they are plain CkLang. Imports already order the files without cycles. The compiler merges every claim into one deterministic state machine, a DFA, and then lexes every other file once with it: one table lookup per character, as fast as reading a hex literal by hand, however many claims there are. No file is lexed twice.

Two rules keep the lexer linear: a claim's markers are unambiguous, and its pattern is regular, with no recursion, no nesting and no backtracking. A claim that breaks either is refused where it is declared. The state machine is built in microseconds and can be cached by the hash of the declaring files, so the stdlib's claims cost nothing per compile.

The hard part is not the lexer but `from_literal`: turning `$123.23` into a `Money` value runs CkLang code at compile time, once per literal, which needs a compile-time evaluator, the same one a `const` calling a function would need.

## Why
The user asked whether the custom literals can be compiled into the compiler "without losing any performance of the compiler", or whether they mean a multipass lexing phase. The compiler already reads `Operators.ck` before it parses, so ordering the declaring files first is the same move, and a merged DFA scans in linear time. This is how the July design in `LiteralDSL.ck` is meant to be built.

## Edges
- implements -> literal-claims
