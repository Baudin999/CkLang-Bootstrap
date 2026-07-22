# dummy_supervisor — handoff

Status as of this commit. **Bar receives a message, in 100% CkLang, and it RUNS.**

## What runs today (verified)

```
ckc run tests/corpus/dummy_supervisor  →  exit 0
  Foo spawned
  Foo spawned
  Foo spawned
  Bar spawned
```

Freestanding: ~11 KB, no `NEEDED`, no undefined symbols, no `ck_rt`/libc. Gated by
`ck_driver/tests/dummy_supervisor_run.rs` (`EXPECTED_STDOUT` now includes the Bar line).

`Bar.ck` is unchanged except a single required trailing `;` on the `state with mut`
line (every other statement in the body has one). Nothing else in `Bar.ck` moved.

## The chain that landed (all pure CkLang — no Rust transport in the binary)

Three slices, each a small compiler desugar onto primitives that already run:

1. **`state` is a value, "global" to the actor.** `state.id` reads and
   `state with mut { id: idValue }` writes now parse/resolve/lower. The desugar
   anchors each field name to the actor's state-field local and routes through the
   *existing* `mut_lower` frame-slot path (the same one `actor_state`'s
   `count with mut …` uses) — no new state type, no ambient cell.
   - `ck_lex/syntax_kind.rs` (`StateExpr`), `ck_parser/expr.rs` (`state` primary),
     `ck_resolve/bodies/state_form.rs` (name-anchoring), `ck_resolve/lower/mod.rs`
     + `lower/with_lower.rs` (the `state.field` / `state with mut {…}` desugar).

2. **`stop()` binds and folds to `Unit`.** Bound synthetically inside `receive`
   bodies (mirrors `sender`), typed `Fn() -> Unit`, lowered to a no-op (one-shot
   model, no scheduler).
   - `ck_resolve/actors.rs`, `ck_types/receive_body.rs`,
     `ck_lower/lower/payload_lower.rs` (`lower_local_call_noop`).

3. **`receive` is a callable slot fn.** Minted like `spawn`, so `Bar::Bar::receive(msg)`
   is a three-segment static call whose body lowers through the SAME slot-body path
   `spawn` uses (state block + `with mut` + calls), bottoming out in Bar's own
   `verify`/`announce`/`Panic::raise`/`Log::info` + the floor.
   - `ck_syntax/ast/actors.rs` (`ReceiveSlot::key_span`), `ck_syntax/bodies.rs`
     (`receive` as a terminal path segment), `ck_parser/path.rs`,
     `ck_resolve/actors.rs` (mint receive `FnId`), `ck_types/signature.rs`
     (`lift_actor_slot_signatures` → `(Message) -> Unit`),
     `ck_driver/compile/slot_state.rs` (state block for receive bodies),
     `ck_driver/compile/cross_module.rs` (`lower_receive_slot`, `receive_decls_by_id`).

## The current shortcut — NOT the target model

`Main.ck`'s `spawnBar` is the honest-but-crude wire:

```
Bar::Bar::spawn();                    // empty init
let inbox = Mailbox::install(1, 8);   // a raw ring: literal capacity + slot width
Mailbox::enqueue(inbox, id);          // send == raw enqueue of one Int word
let msg = Mailbox::dequeue(inbox);    // supervisor hand-drives ONE receive step
Bar::Bar::receive(msg);
```

This RUNS and is 100% CkLang, but it is a stand-in, not the design:
- `Mailbox::install(1, 8)` hard-codes the ring size — the supervisor is doing sizing
  the compiler should do.
- `send` is a raw word enqueue with **no type routing** — it does not know it is
  delivering to *Bar*, nor which `receive` handles the type.
- The supervisor drives dispatch by hand (`dequeue` + `receive`).
- (Co-location of the mailbox inside the actor's region — an earlier proposal — was
  **rejected**: co-allocation hides complexity. The mailbox is a separate, typed
  object. That decision stands.)

## The target model (owner) — what I need built next

```
fn spawnBar(id: Int) -> Unit {
  Bar::Bar::spawn();                     // spin up (empty init)
  let mailbox = Mailbox::install<Bar>(); // a mailbox FOR Bar, sized from Bar's receive set
  mailbox::send<Int>(id);                // send routes BY MESSAGE TYPE; delivery to Bar is guaranteed
}
```

The load-bearing ideas:

- **`Mailbox::install<Bar>()`** — turbofished on the **actor type**. The mailbox is
  shaped by *Bar's `receive` functions*: the compiler sizes the ring transparently
  from the receive set (each accepted message type + its block size). This is the
  whole reason `receive` is a keyword with `fn` sugar on top — the compiler owns the
  receive surface, so the sizing is not the caller's problem. The result is a typed
  `Mailbox<Bar>`, a first-class value distinct from the actor.

- **`mailbox::send<Int>(id)`** — turbofished on the **message type**. Routing is by
  type: the mailbox maps `Int` → Bar's matching `receive<Int>` handler (the
  compiler-settled tag → handler dispatch table already exists, MA3c-1). **The mailbox
  guarantees delivery to Bar** — the caller does not dequeue or hand-drive anything.

## The gap = the next slice

1. **`Mailbox::install<T: actor>()`** — accept an actor-type turbofish and compute
   `(capacity, slot_width)` from `T`'s receive signatures (transparent sizing).
   Today `install(capacity, slot_width)` takes literals.
2. **`mailbox::send<M>(msg)`** — a typed send that routes `M` onto the actor's
   tag → handler table and enqueues `(tag, payload)`. Replaces the raw
   `Mailbox::enqueue`. Generalizes to N receive types (Bar has one, `receive<Int>`).
3. **Delivery guarantee / who drives `receive`.** Today the supervisor hand-drives one
   `dequeue` + `receive`. "The mailbox guarantees delivery" needs a decision for the
   **no-scheduler bootstrap**: does `send` deliver synchronously, or does a mailbox
   drain step run the handler? This is the one genuinely open design question —
   resolve it before wiring `send<M>`.

All three are compiler desugars onto `Mailbox.ck` + the floor. No Rust transport —
the `messaging` corpus already proves the ring/codec/dispatch run freestanding.

## Known red gates (do not mistake for regressions in this feature)

- **R3 file-cap: RED.** `ck_resolve/src/bodies/mod.rs` is 868 > cap 865. `bodies.rs`
  was split into `bodies/mod.rs` + `bodies/state_form.rs`; it is still 3 over (the
  3-line dispatch hook, on top of a cap already raised for the prior slice). Owner is
  taking the line-count fix.
- **Two failing gates claimed pre-existing, UNVERIFIED here:** `freestanding_actor_run`
  and `freestanding_actor_events_run` — reported to fail identically at baseline
  (branch WIP, unrelated to receive). Confirm against a clean checkout before relying
  on that.
- R4 (fn length) and the `ck_resolve` / `ck_lower` / `ck_types` / `ck_syntax` /
  `ck_parser` unit suites: reported green.

## Run it

```
cd src/rust && cargo build -p ckc
./target/debug/ckc --container ck-test --work ds run \
  ../../tests/corpus/dummy_supervisor --stdlib ../../tests/corpus/stdlib
```
