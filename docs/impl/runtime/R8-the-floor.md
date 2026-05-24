# R8 — The floor

| | |
|---|---|
| **Phase** | D — the floor (R8–R10): concurrency |
| **Status** | 🚫 blocked on an open design item |
| **Depends on** | [R7 — Native leaf](R7-native-leaf.md) |
| **Front-end prerequisite** | `actor` declarations + `spawn` / `send` / `receive` typing |
| **Global slice #** | assigned at landing |
| **Landed-mechanics doc** | `03-the-floor.md` |

**The big bang of the cascade.** The smallest concurrent program drags in scheduler, mailbox, transport, and arena-on-`send` together — they are mutually recursive and cannot be sliced finer (see [runtime.md · the native floor](../../runtime.md#the-native-floor)). Part of the [runtime slice cascade](README.md#the-slice-cascade).

## Goal

A **minimal** floor: single carrier, one mailbox impl, round-robin scheduler, arena alloc + ownership-on-`send` transport; one actor's `spawn` / `send` / `receive`. Keep it minimal — no work-stealing, no multi-carrier (those arrive in [R10](R10-as-if-optimizer.md)).

## Gating fixture

`meta_emits_actor_spawn` (`ActorSpawn`) + `MessageSent` / `MessageReceived`. This is where `trap`'s any-order rule first earns its keep.

## Mechanism status

The floor *machinery* is design-locked: the floor in [runtime.md](../../runtime.md#the-native-floor), the `Mailbox` transport in [actors.md](../../actors.md#inter-actor-transport).

## Blocked on

The **`spawn` surface** — what `Type::spawn()` returns to the caller — is open ([todo #1](../../../todo.md)). The slice is blocked **there**, not on the engine.

## Scope

- **In:** single-carrier scheduler, one mailbox, arena + ownership-on-`send`, one actor's `spawn` / `send` / `receive`.
- **Out:** lifetimes & supervision (R9); the as-if optimizer + multi-carrier (R10).

## Open questions / to refine

- Resolve the `spawn` return surface ([todo #1](../../../todo.md)) before this can move 🚫 → ⬜.
- _(refine here)_
