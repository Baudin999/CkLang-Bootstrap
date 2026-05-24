# R9 — Lifetimes & supervision

| | |
|---|---|
| **Phase** | D — the floor (R8–R10): concurrency |
| **Status** | 🚫 blocked on an open design item |
| **Depends on** | [R8 — The floor](R8-the-floor.md) |
| **Front-end prerequisite** | actor-lifetime + supervisor typing |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `03-the-floor.md` (lifetimes) · `04-upcalls.md` (supervision) |

Adds the actor-lifetime framework and supervision on top of the [R8](R8-the-floor.md) floor. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

`Ephemeral` / `Singleton` / `Bound` lifetimes, supervisor restart, and `despawn`.

## Gating fixture

A supervised child dies and restarts; the meta stream shows the restart.

## Blocked on

The remaining sub-questions in [todo #1](../../../todo.md) (the actor-lifetime framework itself locked 2026-05-21 in [actors.md](../../actors.md#actor-lifetime); the semantic sub-questions — `Singleton` enforcement, `Bound` parent-coupling — bind here).

## Scope

- **In:** `Ephemeral` / `Singleton` / `Bound`, supervisor restart, `despawn`.
- **Out:** the as-if optimizer + multi-carrier (R10).

## Open questions / to refine

- Close the remaining [todo #1](../../../todo.md) sub-questions before this can move 🚫 → ⬜.
- _(refine here)_
