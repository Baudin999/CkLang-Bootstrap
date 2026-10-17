# Run — records_04

Carried over from the retired `records_04_run.rs`, which asserted this by hand.

The **`records_04` actor round-trip** gate (the owner's mandate, 2026-07-24):
a whole `Person` record — two bounded Strings + a nested `Address` with its
bare-union tag, 88 bytes — crosses the actor boundary INSIDE a message,
is mutated in the receiving actor with the `records_03` `with` / `mut … with`
sequence, and crosses BACK inside the `Reply` to the Requester's receive
slot, which asserts every field.

- The reply route is a `replyTo: ActorRef<T>` field carried IN the message
(owner ruling — ids are message fields, §4; correlation is manual).
- The payload law does the crossing both ways: block sizing off the message
record's ABI width, copy-in at enqueue, delivery at dispatch.

Proof: **exit 0**, stdout `roundtrip: 42\n` — the Requester's
field-by-field assertions over the RETURNED record (changed fields changed:
clown/5 + Billing; untouched fields untouched: deVries/7 and the replaced
address's 11/2/6), then both actors self-stop and the registry empties.

Freestanding "Done when" properties mirror `dummy_supervisor_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
are hard requirements, so this is not `#[ignore]`d; a process-unique work name
plus a `Drop` guard keep it parallel-safe.

```run
exit: 0
stdout: "roundtrip: 42\n"
```
