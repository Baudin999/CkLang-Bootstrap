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

## The target model — LANDED (2026-07-22)

`Main.ck`'s `spawnBar` is now the owner's target model, and it RUNS:

```
fn spawnBar(id: Int) -> Unit {
  Bar::Bar::spawn();                              // spin up (empty init)
  let mailbox = Mailbox::install::<Bar::Bar>();   // a mailbox FOR Bar → Mailbox<Bar>
  mailbox.send(id);                               // routes id → Bar's receive<Int>, delivered
}
```

The supervisor hand-drives NOTHING — no `install(1,8)`, no `enqueue`, no `dequeue`,
no by-hand `receive`. Two spellings differ from the original pseudocode, both forced
by the grammar / to avoid inventing surface:

- **`::<Bar::Bar>`** not `<Bar>`: turbofish is `::<T>` (never bare `<T>`), and the
  actor lives in its own module (`mod Bar`'s `actor Bar`), reached as `Bar::Bar` —
  the same qualified spelling `Bar::Bar::receive`/`spawn` already use.
- **`mailbox.send(id)`** (dot, message-type INFERRED from `id`) not
  `mailbox::send<Int>(id)`: a lowercase-local `::` is already the *coercion*
  surface (`x::T`), so a `::`-method send would collide; the dot is the existing
  receiver-call surface (the canonical `counter/` `c.send(msg)` spelling). The
  message type is manifest in the argument, so the `::<Int>` pin is redundant.

### What landed (all compiler desugars onto `Mailbox.ck` + the floor — no Rust transport)

1. **`Mailbox<T>`** — a phantom-`T` newtype over `Region` (`newtype Mailbox<T> = Region`,
   `Mailbox.ck`): the ring TAGGED with the actor it delivers to. Zero-instruction
   retype (the `Money = i64` scalar-newtype law). A first-class value distinct from
   the actor (co-location stays rejected).
2. **`Mailbox::install::<T>() -> Mailbox<T>`** — the actor-typed installer (wraps the
   raw ring, now `install_raw`). Return-type instantiation gives the `let mailbox`
   local the type `Mailbox<Bar>`, so `.send` recovers Bar from the tag.
3. **`mailbox.send(msg)`** — diverted in the method-call walk when the receiver is a
   `Mailbox<Actor>` (`ck_types::method_call`/`actor_send::synth_mailbox_send`),
   before the trait tables, exactly like the `Ty::Actor` built-in send. It checks the
   message against the actor's receive set (E0736) and types `Unit`. The driver
   settles the actor's `receive` handler off the tag (`compile::mono::settle_mailbox_sends`),
   and the pass lowers the send to a direct `receive(msg)` call
   (`ck_lower::method_impls`).
4. **Qualified actor in type position** — `Bar::Bar` in a type arg now lifts to
   `Ty::Actor` via a new project-global actor roster (`Interner::register_actor_id` /
   `actor_id_by_name`, the actor sibling of the nominal roster), so a cross-module
   actor can tag a mailbox.

### Gap #3 resolved (owner's open question): SYNCHRONOUS delivery

"Who drives `receive` with no scheduler?" — **`send` IS the dispatch.** It delivers
synchronously by calling the resolved `receive` handler (the CLAUDE.md memory model's
"fills the block, calls the fn", collapsed to a direct call for the no-scheduler
bootstrap). The mailbox is still installed and sized; a buffered drain step is the
scheduler slice.

## Carried forward (NOT blockers — deliberate next steps)

1. **Ring sizing from the receive set.** `install::<T>()` today installs the literal
   one-slot single-word shape; computing `(capacity, slot_width)` from `T`'s receive
   signatures (the `ck_types::arena_size` `Mailbox { max_messages, message_size }`
   factor, currently 0-stubbed) is the next step — the `sizeof::<T>()` fold is the
   precedent.
2. **Buffered drain / N-typed dispatch.** Delivery is a direct call to Bar's single
   `receive`; a multi-typed actor keys `message Ty → handler` off the receive set
   (the join `settle_mailbox_sends` anchors), and a real ring drain arrives with the
   scheduler.
3. **Method-position turbofish `.send::<Int>()`** is unbuilt (redundant here — the
   message type is inferred from the argument, as `counter/` does).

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
