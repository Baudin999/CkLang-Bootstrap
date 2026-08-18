# 9. Actors

Actors are the computational units. Not objects, not threads, not green threads
— an actor is **one region of memory, one set of typed mailboxes, and a set of
handlers**, and every one of those numbers is computed before the program runs.

An `actor` declaration adds exactly one thing to an ordinary module: `receive`.
Everything else inside it is ordinary — functions are functions, state is a
record, and it is reached by being passed to the functions.

---

## A complete two-actor program

*(DELIVERED — this checks clean and sizes.)*

```ck
mod Counter

record Ping { n: Int }

actor Counter {
   let mut hits: Int = 0;

   fn spawn() -> Unit {}

   fn receive<Ping>(m: Ping) -> Unit concurrency 16 {
      stop();
   }
}
```

```ck
mod Main

actor Main {
   fn spawn() -> Unit {
      let peer: ActorRef<Counter::Counter> = Actor::start::<Counter::Counter>();
      peer.send(Counter::Ping { n: 1 });
   }
}
```

And here is what the compiler says it costs:

```
actor Counter                                    304 B
  state                                          32 B
    id: u64                                      8 B
    sup: u64                                     8 B
    tick: TickHandle                             8 B
    hits: i64                                    8 B
  call stack                                     NOT COMPOSED (→ plan_call_stack)
  mailbox                                        272 B
    receive<Ping> x 16 slots of 16 B · mutating  272 B
```

Every number there is derivable by hand: three runtime words plus your one state
field is 32 bytes; sixteen slots of (one stamp word + an 8-byte payload) is 256,
plus a 16-byte mailbox header, is 272.

---

## The parts

### `spawn`

Runs once, at start, **before the instance can route anything**. It is where an
actor stands up its children and does its initialization. The receiver is passed
in as the first parameter by the desugar, which is why a local named `c` will
shadow it ([chapter 4](04-bindings.md)).

### State

State is declared in the actor body as ordinary bindings:

```ck
actor Counter {
   let mut hits: Int = 0;
   …
}
```

Those become fields of the actor's state record, which is folded into its one
region and priced by `ckc sizes`.

Three fields are always present, contributed by the runtime: `id` (the registry
key), `sup` (the supervisor's cell), and `tick` (the recurring-tick handle).

> There was once a `state { … }` block form. It is retired — cell
> `actor_state_block_retired` pins that it now produces `E0013` plus a run of
> `E0105`s. If you find it in old material, it is old material.

### `receive<M>`

One handler per message type:

```ck
fn receive<Ping>(m: Ping) -> Unit concurrency 16 { … }
```

`concurrency N` declares the **queue depth** — how many messages of that type may
be resident at once. It is optional; the default is 4 slots.

An actor may declare several, and they are **typed and disjoint**:

```ck
actor Sink {
  fn spawn() -> Unit {}
  fn receive<A>(m: A) -> Unit {}
  fn receive<B>(m: B) -> Unit {}
  fn receive<C>(m: C) -> Unit {}
  fn receive<D>(m: D) -> Unit { stop(); }
}
```

*(DELIVERED — cells `actor_three_receive_fns`, `actor_four_receive_fns`,
`actor_mailboxes_are_typed_and_disjoint`.)*

### `send`

```ck
peer.send(Counter::Ping { n: 1 });
```

*(DELIVERED — with a rule that will catch you once.)* The payload must be a
**module-qualified constructor expression written inline at the send site**:

```
error[E0316]: a message send's payload must be a module-qualified constructor
expression (`Mod::Msg { … }` or `Mod::Union::Variant(…)`), written inline at
the send site — never a local variable or any other value. The desugar routes a
send by reading the payload's own qualified head; there is nothing to route
through once that head is gone
```

The routing is static. The send desugars to a direct call into the receiving
actor's generated `ck_send_<M>`, selected by the payload's own qualified head —
so there is nothing to look up at run time and no dispatch table. Take the head
away and there is no send to emit.

This is also why the message type must live in a module the sender can name.
Declaring `Ping` in the same module as the sending actor and writing
`c.send(Ping {})` is the mistake; qualify it.

### `stop`

```ck
stop();
```

The hard kill. It deregisters the instance and frees its region.

**Program exit is the registry emptying.** The generated pump drains
`while live(cell) > 0`, so a program ends when its last actor stops — not when
`main` returns.

### `ActorRef<T>`

```ck
record ActorRef<T> { id: ActorId }
type ActorId = usize
```

A durable, typed identity. **Not** a mailbox and **not** a region pointer: only
the id survives a respawn, and everything else resolves fresh from the registry.
It is one word.

---

## The mailbox

One mailbox per `receive` (not one per actor), typed to exactly that receive's
message and sized `stamp + sizeof(M)`. A small message never pays the widest
one's width.

**The mailbox does not own its storage.** Installation writes two header words
into a region the actor already holds, behind its state record — so an actor
with five receives is still **one** `mmap` and **one** `munmap`.

### One word, three states

The slot word is the arrival stamp, and its sign is the state:

| value | meaning |
|---|---|
| `0` | free |
| `s > 0` | filled at arrival stamp `s` |
| `s < 0` | running — its handler is executing and reading the payload in place |

No occupancy bitmap, and it costs nothing extra, because it replaces the
dispatch tag a shared ring would need: a mailbox holds one message type, so
there is nothing to tag.

The stamp is **derived, not stored** — the next stamp is `1 + high` folded across
the actor's mailboxes. Monotonic over every set of co-resident messages, which is
the only set in which an order can be observed, and it restarts at 1 exactly
when the actor is fully drained. No counter word, so the size law hides nothing.

### Full is a crash, never backpressure

A send into a full mailbox raises *(DELIVERED — cell
`actor_self_send_into_a_full_ring_raises`, `runs: 101`)*.

That is deliberate and it follows from Law 1. Backpressure means the sender waits
for an unbounded time; a queue that grows means memory that is not a number. A
declared depth that is exceeded is a **wrong declaration**, and the language
treats a wrong declaration as an error rather than smoothing it over.

---

## The supervisor

The supervisor **is an actor**, started through the ordinary generated
lifecycle. The registry is its own actor-scope state: the mint counter, the live
count, and the bounded id→base rows are fields of `record Supervisor`, so its one
region *is* the table. There is no program-global cell and no bespoke
start/begin/finish surface.

It is the root of the tree: started with nothing above it, registered into
nothing, its `ActorRef` carrying its region address as its id.

| operation | behavior |
|---|---|
| `register(cell, base)` | mint the next id (1..=64, never recycled), store the base, grow the live count. **Raises `Registry::Full`** past capacity. |
| `deregister(cell, id)` | the hard kill's registry half. Cell 0, id 0 and an already-dead row are lawful no-ops. |
| `must_base(cell, id)` | resolve a row, **raising `Registry::Gone`** on a dead one |
| `live(cell)` | the live-instance count — the program-exit probe |

Ids are minted `1..=64` and **never recycled**, which is what makes a stale
`ActorRef` a detectable error rather than a silent misdelivery.

---

## Ticks

The one sanctioned non-1:1 machine grain is the recurring tick:

```ck
fn tick(handler: Fn(Region, Int) -> Int, cell: Region, id: Int, interval: i64) -> TickHandle
```

It registers `handler` to fire every `interval` **nanoseconds**, indefinitely,
and returns immediately. The handler is inlined at the registration site — a
static site tag, a direct call — with its captures riding as ordinary arguments.

The returned `TickHandle` is the address of the registration's `active` word, so
teardown needs no second machine grain: `Tick::stop` clears it through the
ordinary memory leaves.

**The lifecycle law is that the pair is written together:**

```ck
let h = Floor::tick(beat, cell, 7, 30000000);
defer Tick::stop(h);
```

`Tick::stop` is idempotent — stopping an already-stopped tick writes the zero
that is there. `Tick::arm` re-arms through the same handle, from its already
anchored next due instant; the two together are how a handler makes its own
registration one-shot for the span of its body.

The timer table holds 64 rows *(cell `timer_table_capacity_is_sixty_four`)*, and
a program with no tick carries no table at all *(cell
`timer_table_absent_without_a_tick`)* — you do not pay for the mechanism you did
not use.

---

## What is not here

- **No `await`.** A handler runs to completion on the drain's own stack, and its
  transients live in that frame. This is why `concurrency N` is queue depth
  today and not a count of call-chain reservations; the two numbers coincide
  exactly because a handler cannot suspend. The slice that adds suspension is
  the slice that has to decide which one `N` means, and the standard library
  records the question rather than leaving it to be rediscovered.
- **No actor supervision strategies.** A crash is observed by the supervisor and
  recorded on the meta stream ([chapter 12](12-testing.md)); there is no restart
  policy DSL.
- **No mailbox priorities, no selective receive.** A mailbox holds one type;
  ordering within an actor is by arrival stamp.

> **DESIGNED:** two actors on one page is `E0304` (probe
> `11-two-actors-one-page`) — write one actor per file. An actor's `receive`
> with an expression body (`= expr` rather than a block) is `E0722` (probe
> `10-actor-reader-expr-body`). The **call stack** line in `ckc sizes` reads
> `NOT COMPOSED`: an actor's region does not yet include a reservation for its
> handlers' call chains.

---

**Next:** [Effects and providers](10-effects.md)
