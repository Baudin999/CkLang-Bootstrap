# M4 — Ownership / capability checker

| | |
|---|---|
| **Pillar** | [capabilities.md](capabilities.md) |
| **Status** | 🚫 blocked on an open design item |
| **Depends on** | the type-system stage ([type-system/](../type-system/README.md), scaffolded) |
| **Co-lands with** | the type checker; **the ownership-model design pass** |
| **Global slice #** | assigned at landing |

The static checker that makes `freeze`-consumes and `send`-moves **guaranteed**
rather than merely intended: the [reference-capability lattice](capabilities.md)
(`uniq` / `imm` / `tag`) enforced at compile time. Part of the
[memory-model cascade](README.md#the-slice-cascade).

## Goal

Track each value's capability through the program and reject the one error the
lattice forbids: **use after move**. Using a buffer after `freeze`, or a value
after `send`, is a compile error with a golden diagnostic
([type_buffer.md](../../stdlib/type_buffer.md) already shows the buffer case).

## Gating fixture

```
let mut buf = StringBuf::new();
buf.push('h');
let s = buf.freeze();
buf.push('!');          // ERROR: use of `buf` after it was consumed by `freeze`
```

fires the use-after-move diagnostic; the analogous `send`-then-use case fires the
same family. Programs that respect the lattice type-check clean.

## Blocked on

The **ownership-model design pass**. [capabilities.md](capabilities.md) is the
proposed shape, not a locked decision; it overlaps
[actor-bounded resources](../../types.md#actor-bounded-resources). The lattice
must lock — its size (three states or a fourth read-only `box`), its annotation
surface (explicit vs. inferred), and its relationship to effect rows — and
graduate into a `../` design doc before this slice moves 🚫 → ⬜.

## Scope

- **In:** the capability lattice checker; the `freeze` (`uniq → imm`) and `send`
  (`uniq` → moved / `imm` → shared) transitions; use-after-move diagnostics.
- **Out:** the runtime *behavior* of freeze/send (that is [M3](M3-buffers.md) and
  the floor's `send` transport in [R8](../runtime/R8-the-floor.md)); the
  generational-reference runtime fallback (a research option in
  [capabilities.md](capabilities.md#a-lighter-safety-net-generational-references)).

## Open questions / to refine

- Lattice size and whether a borrowing `box` capability is needed for passing a
  value to a pure helper without moving it (also gates [M5 spans](M5-spans.md)).
- Annotation surface: explicit capability annotations vs. inference.
- Interaction with the [effect-row model](../../effect-rows.md) — capabilities and
  effects are both "what a function may do."
