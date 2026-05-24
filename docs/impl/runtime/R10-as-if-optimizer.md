# R10 — As-if optimizer + multi-carrier

| | |
|---|---|
| **Phase** | D — the floor (R8–R10): concurrency |
| **Status** | 🚫 blocked on an open design item |
| **Depends on** | [R9 — Lifetimes & supervision](R9-lifetimes-supervision.md) |
| **Front-end prerequisite** | (none beyond R9 — this is a backend optimization) |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `03-the-floor.md` (multi-carrier) |

Lands the formal **as-if contract** as an *optimizer* over the naive `spawn ⇒ concurrent, else synchronous-local` classifier that [R8](R8-the-floor.md) ships with. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

The formal as-if contract ([todo #9.1](../../../todo.md)): reclassify naively-concurrent actors to native-leaf / synchronous-local where provable, plus multi-carrier / work-stealing.

## Gating fixture

The strongest acceptance test the harness offers: the same Phase-A–D fixtures pass with a **meta-stream diff of zero** against their unoptimized run. The as-if rule is defined *observationally* — a lowering is legal iff the four observable properties are preserved (see [runtime.md · one semantics, plural lowerings](../../runtime.md#one-semantics-plural-lowerings)) — and the `MetaStream` is that observation apparatus.

## Blocked on

The formal as-if contract, [todo #9.1](../../../todo.md).

## Scope

- **In:** the as-if optimizer over R8's naive classifier; multi-carrier / work-stealing.
- **Out:** the upcall features (Phase E: R11–R12).

## Open questions / to refine

- Land the as-if contract ([todo #9.1](../../../todo.md)) before this can move 🚫 → ⬜.
- _(refine here)_
