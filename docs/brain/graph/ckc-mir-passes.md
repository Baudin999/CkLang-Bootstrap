---
kind: idea
subjects: [compiler-pipeline]
named-by: agent
born: 2026-10-16
---
# MIR is concrete: monomorphization is the boundary into MIR, and every MIR pass sees one instance at its types

MIR carries no type parameters. `tomir` builds one MIR function per instance, a function at its concrete types, and
closure conversion, inlining, folding and every other optimisation are separate MIR passes over that concrete code,
none in HIR lowering or flow.

## Why
Every rewrite in MIR wants the real types: the proofs need the real `N` to prove an index fits, layout needs the real
sizes and folding needs known values. A generic MIR would make every pass handle some `N` first and the real one
after. The user agreed: "I agree".

## Edges
- part-of -> ckc-four-representations
- relates-to -> ckc-mono-instances
- relates-to -> mir-type-table
