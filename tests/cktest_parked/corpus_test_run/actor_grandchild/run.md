# Run — actor_grandchild

The **per-actor drive** gate (T13, owner decision D4). Every actor registers
one `Floor::tick` in its own generated `ck_start` and services its own
mailboxes; there is no scan, no root privilege and no central loop.

- No `fn main`: the entry is stdlib `Bootstrap.ck`, which starts the
  Supervisor and asks it to spawn `Main`. `Main` is the receive-less driver
  seat — it starts `Child` and sends it one `Go`, and **nothing is appended to
  its `spawn` body**.
- `Child`'s `spawn` sends ITSELF a `Wake` and then prints. `Child` is
  registered (and therefore addressable) before its `spawn` runs, so the
  tick registration is the LAST thing `ck_start` does — after
  `ActorSpawn::spawn` returns. `child spawned` before `child woke` is that
  ordering, observed.
- `Child`'s `receive<Go>` starts `Grand` and sends it a `Go2`. This is the
  position the deleted root pump could not reach: it read the root `spawn`'s
  text for `let h = Actor::start::<Mod::Ty>()` binders, so an actor started
  inside a `receive` was registered, addressable and never dispatched (probed
  at `f604d978`: the child's line printed, the grandchild's never did, then
  the pump's own `while<1024>` bound tripped). `grand dispatched` is the
  proof it is fixed.
- Both actors self-stop, so both tick rows go inactive and the one recurrence
  in the entry shell ends — program exit is the last active row going away
  (`plan_actor_state.md` §3a). An actor that never stopped would keep the
  program running indefinitely, which is correct behaviour and not a loop
  bound.

The five lines are one total order and every one of them is load-bearing:
`grand spawned` sits between `child woke` and `child dispatched` because
`Actor::start` runs the child's `spawn` synchronously, inside the `receive`
that started it.

```run
exit: 0
stdout: "child spawned\nchild woke\ngrand spawned\nchild dispatched\ngrand dispatched\n"
```
