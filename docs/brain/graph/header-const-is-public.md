---
kind: information
subjects: [syntax, compiler-pipeline]
named-by: user
born: 2026-12-07
session: b3a2dfd8-8edb-4e20-bd50-d138c4a8d989
---
# A const in a module's header is public and read as Module::name, so a program can keep a global consts file

A module's `.ckh` is its public surface, and a const declared there belongs to it as its functions do: another module
reads `const Foo` from `Main.ckh` as `Main::Foo`, in an expression, a list capacity or a `while` bound alike. A const
kept out of the header is the module's own. A program can so keep one module whose header holds the consts the whole
program shares.

## Why
In the user's words: "if that const is in the header file we can use it like this: Main.ckh const Foo, Main::Foo, so that
we can create a global consts file".

## Edges
- refines -> const-in-static-data
