# R7 — Native leaf

| | |
|---|---|
| **Phase** | D — effects (orders 7–8): hermetic then real |
| **Order** | 8 |
| **Status** | ⬜ not started, design locked |
| **Depends on** | [R6 — Mocked effects](R6-mocked-effects.md) (order 7) |
| **Front-end prerequisite** | (none beyond R6 — same effect surface) |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `02-native-leaf.md` |

Introduces the single irreducible foreign capability the cheapest lowering needs. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

The crossing intrinsic + the native-leaf lowering on top of it (see [runtime.md · taxonomy](../../runtime.md#the-actor-lowering-taxonomy)); the first real provider, `Time::now` → `clock_gettime` (stateless, synchronous, one foreign call — the natural first).

## Gating fixture

A test against the real `Time` provider; its meta event is **shape-identical** to its R6 mock — proof the observation surface is constant across the lowering, per the contract.

## Scope

- **In:** the crossing intrinsic, native-leaf lowering, `Time::now`.
- **Out:** the floor (concurrency, scheduler, mailbox, arena) — R8.

## Blocked on

Nothing — Phase D needs only the crossing intrinsic, which is design-locked in [runtime.md](../../runtime.md).

## Open questions / to refine

- _(refine here)_
