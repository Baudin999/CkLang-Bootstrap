---
kind: information
subjects: []
named-by: user
born: 2026-10-28
session: 6c088734-6d0b-4477-bf93-f49e7feb37a3
---
# Every MIR and LIR node carries its type as a TypeId into one table of concrete types that belongs to the program

Today MIR nodes carry no types: `tomir` reads the checker's type, asks `layout` for bytes and drops the type, so MIR only sees offsets. Instead every MIR local and place step carries a `TypeId`, a type in `foundation/`. The id points into one table of concrete types, owned by `MirProgram` and handed on to LIR. The table is built where the HIR is lowered to MIR. Each entry describes its type once: an integer format, a bool, a record with its fields, data with its variants, a list with its element and capacity. Two types are the same exactly when their ids are equal, so `String<2>` and `String<3>` differ by id. `layout` answers for a `TypeId` and computes each type's size, offsets and strides once. After monomorphisation every type is concrete, so the table holds no type parameters; the checker's coherence table stays on the HIR side, where type parameters exist.

Names are ids all the way down: a type is a `TypeId`, a function a `MirFunctionId`, a local its index inside its function, `MirLocal(int Index)`, so the `p` in `main` and the `p` in `swap` never meet. The string `p` stays only as a label for printing, and the source id points the ErrorSink at the exact `p` in the source.

## Why
The user chose a side table of ids over passing the type as a reference, "a bit like the coherence table". Typed steps need it: "field y of local p" only means something if MIR knows what p is, and LIR must ask `layout` without reaching back into the checker, since each back-end stage reads only its own input. Ids make equality exact and cheap, describe each type once, let layout answer once per type, and keep every layer free of another layer's objects.

## Edges
- part-of -> ckc-mir-places
- refines -> coherence-table
- relates-to -> lir-owns-memory-layout
