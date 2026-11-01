---
kind: information
subjects: []
named-by: user
born: 2026-10-29
---
# Fundamentals come before the call pass, and their tests verify the feature, never the optimiser's decisions

Arithmetic, conditionals, loops, collections, functions passing and returning values, types and conversion, and traits work and are verified first. Trap, raise, defer and effects are not fundamentals: in the user's words they are "one layer above fundamentals", built once the fundamentals stand. A cktest of a fundamental verifies that feature: what the program runs to, what it refuses, and each function's own frame. It never pins what a call pass decided, such as a leaf being substituted or a function inlined. The call pass, substitution, inlining and folding, comes later as its own MIR pass with its own tests.

Without the call pass every call is a plain call with its own frame on the deterministic stack, and records, lists and data values pass and return by place. One function serves every caller: there is no copy of a function per caller's binding, as the old compiler's `doubled.2` was.

## Why
The user: "when I think of a language, I first think of the basics", and pushing them is "extremely important and needs implementation right now over anything else". The call pass is an optimisation; the user asked whether building it now is premature, and it is, because tests of basic features failed only on the optimiser's output. With real stack frames and aggregates passed by pointer, per-binding copies serve no purpose, and the user agreed to drop them.

## Edges
