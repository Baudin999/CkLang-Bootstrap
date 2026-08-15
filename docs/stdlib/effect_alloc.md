# `effect Alloc<Ctx>` — CONDEMNED

**STATUS: CONDEMNED — IST scaffolding over the condemned seam, never SOLL
(#52, #49).**

Ruling #52 REMOVED `Alloc<_>` from the always-permitted capability set: under
the MANDATORY RULE (+#17) memory is reserved at startup and the runtime never
allocates, so a per-fn `Alloc` row has no lawful runtime referent — an
always-granted capability that no correct program may exercise at runtime is a
standing contradiction, and a row that can never lawfully fire is dead surface.
Until the placement family lands, the marker is a label over the condemned
seam (labeled, never SOLL); at #49's endpoint the alloc surface has no caller
and the marker dies with `Arena.ck` — it must not linger as a zombie row (the
#47 zombie-code law applied to an effect). Retirement:
[plan_determinism.md](../../plan_determinism.md) · the placement family
(#49, #51 r3).

What replaces it: nothing at runtime, because there is no allocation event to
mark. Placement is a **compile-time** fact by the record law — the program is a
record, instances are fields, one Σ-offset law computes every address (#43). A
collection's footprint is a declared `List<T, N>` field laid out as descriptor
+ N × stride at a compiler-computed offset (#51 r3); every value occupies a
slot whose `(offset, size)` the compiler already knows
([../sizes.md](../sizes.md)). If the placement design pass ever finds a real
boot-time referent (the one startup reservation), that is a NEW question
presented then, not a survival of this row (#52).

The actor-local-arena / ownership-transfer / `<Ctx>`-arena-selection model this
page once specified was Rust imported under another name and is condemned with
the row. Nothing else survives.
