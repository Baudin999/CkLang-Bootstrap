# Run — counter

Carried over from the retired `counter_run.rs`, which asserted this by hand.

The **counter routing** gate (`plan_actor_state.md` §8 target): the worked
example of starting an actor through the generated lifecycle and talking to
it by typed message over the Supervisor registry.

- No `fn main`: the entry is stdlib `Bootstrap.ck`, which starts the root
  actor `Main` (`Actor::start::<Main::Main>()`). `Main`'s `spawn` IS the
  supervisor seat: it starts `Counter` through `Actor::start::<…>()` —
  registered into the Supervisor registry, handed back as `ActorRef { id }`
  — then sends it typed messages by id through the registry route.
- `Counter` accepts TWO message types (`Inc`, `Report`), each with its own
  `receive` slot. `counter.send(Counter::Inc {})` enqueues a tag into the
  instance's in-region mailbox ring; the root pump drains it and the static
  tag → `Receive::receive` dispatch routes by type — no `match` in user
  code, no `CallIndirect`, no vtable.

Proof: **exit 0**, stdout `counted to: 5\n` — the generic spawn ran, the five
`Inc`s routed to `receive<Inc>` and each accumulated into the SAME persistent
actor state (the `state` record living in the actor's own region, not a fresh
per-handler frame), and the final `Report` observed the accumulated `5`.

Freestanding "Done when" properties mirror `dummy_supervisor_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
are hard requirements, so this is not `#[ignore]`d; a process-unique work name
plus a `Drop` guard keep it parallel-safe.

```run
exit: 0
stdout: "counted to: 5\n"
```
