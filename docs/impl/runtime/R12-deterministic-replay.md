# R12 — Deterministic replay

| | |
|---|---|
| **Phase** | F — upcalls (orders 11–12): failure-mode and replay |
| **Order** | 12 |
| **Status** | 🚫 blocked on an open design item |
| **Depends on** | [R8 — the rest of the floor](R8-the-floor.md) (the scheduler, order 10) |
| **Front-end prerequisite** | (none — backend recording surface) |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `04-upcalls.md` |

Lands deterministic replay: the scheduler records its ordering through an upcall, and a recorded concurrent test replays to an identical stream. Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

The scheduler records its ordering decisions via an upcall; a replay seed; divergence reports.

## Gating fixture

A recorded concurrent test replays to an identical meta stream.

## Blocked on

Co-designs with the replay doc (impl doc 10, [replay.md](../README.md#planned-documents)) and the standard-effect recording surface ([todo #7](../../../todo.md)).

## Scope

- **In:** scheduler ordering recorded via upcall, replay seed, divergence reports.
- **Out:** hot-reload (a later phase of this same cascade, numbered after R12; not yet sliced).

## Open questions / to refine

- Settle the replay trace format and standard-effect recording surface ([todo #7](../../../todo.md)) before this can move 🚫 → ⬜.
- _(refine here)_
