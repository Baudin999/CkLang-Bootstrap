# R9 — Lifetimes & supervision

| | |
|---|---|
| **Phase** | D — concurrency & supervision (orders 13–15) |
| **Order** | 13 |
| **Status** | 🚫 blocked on an open design item |
| **Depends on** | [Substrate & supervisor](substrate-and-supervisor.md) (order 5) — R9 thickens the supervisor that order 5 introduced |
| **Front-end prerequisite** | actor-lifetime + supervisor typing |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `03-the-floor.md` (lifetimes) · `04-upcalls.md` (supervision) |

Thickens the supervisor that the [substrate slice](substrate-and-supervisor.md) (order 1) introduced — adds the actor-lifetime framework, restart, and `despawn`. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

`Ephemeral` / `Singleton` / `Bound` lifetimes, supervisor restart, and `despawn`.

## Gating fixture

A supervised child dies and restarts; the meta stream shows the restart.

## Blocked on

The remaining sub-questions in [actor lifetime](../../actors.md#actor-lifetime) (the actor-lifetime framework itself locked 2026-05-21 in [actors.md](../../actors.md#actor-lifetime); the semantic sub-questions — `Singleton` enforcement, `Bound` parent-coupling — bind here).

## Scope

- **In:** `Ephemeral` / `Singleton` / `Bound`, supervisor restart, `despawn`.
- **Out:** the as-if optimizer + multi-carrier (R10).

## Open questions / to refine

- Close the remaining [actor lifetime](../../actors.md#actor-lifetime) sub-questions before this can move 🚫 → ⬜.
- _(refine here)_
