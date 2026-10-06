# Run — actor_despawn

The **`despawn` slot** gate (T13, `plan_actor.md` §1b). `despawn` was refused
with `E0314` because nothing generated called it; the per-actor drive gave it a
home, and the generated `Actor::stop` is now

```
ck_despawn(c);          // the author's finalizer — the last read of live state
ck_disarm(c.tick);      // §1b: the tick handle lives in state, and dies with it
Supervisor::deregister(c.sup, c.id);
Floor::munmap(…);       // the region the receiver IS
```

`defer` could not have served: it is block-scoped and runs at the enclosing
block's normal exit, so a `defer` in the generated `ck_start` would fire the
moment `ActorSpawn::spawn(c)` returned — tearing the registration down before
the actor had ever run.

- `Main` (receive-less) starts `Worker` and sends it three `Inc`s and a `Done`.
- `Worker`'s own tick drains all four in one pass; `receive<Done>` self-stops.
- `despawn` prints the accumulated count. `counted to: 3` is only printable if
  it runs BEFORE the region is unmapped — the ordering the gate exists for.

```run
exit: 0
stdout: "worker spawned\ncounted to: 3\n"
```
