# plan_actor_state.md — actor state is just actor-scope `let mut` bindings

There is **no special "state" construct** and **no privileged name `state`.** An
actor's persistent state is simply the **set of `let mut` bindings declared at
actor scope** — any number of them, any name, any type (a record, a bare scalar).
One rule governs every such binding — the *same* rule that governs a `let mut`
local inside a function. Everything else (where it lives, when it initializes,
how it is reached, when it is freed) is a mechanical consequence of that one rule
plus *which scope the binding sits in*.

This file exists because the agent repeatedly treated `state` as a *thing* — and
every wrong turn (threading it, giving it a global slot, inventing a "dispatch
context") came from that. Reframed as scoped bindings, those temptations are
gone: **you do not thread a binding; you address it where it lives.** When the
code (or the agent) disagrees with this file, they are wrong.

**And the actor itself is not special.** `actor Foo { … }` is *sugar* for a
`record Foo` (its `let mut` bindings) plus an `impl Actor for Foo` (its lifecycle
and its receive handlers) — worked out in §2a. State is not special, functions
are just functions, and the actor is just a trait impl. That is the whole design
in one line; everything below is its mechanical consequence.

Governing decision: `CLAUDE.md` — "The actor model — a runtime boundary, nothing
more." **This file leads** (owner, 2026-07-23): where any doc — `CLAUDE.md`
included — says state is "passed to the functions," read *the region base* (the
actor's own allocation) reaching the handler, **not** a state value threaded
across calls nor state relocated to a separate region. There is **no shared
memory and no heap**: state is **in the actor or it does not exist**. This file
is the actor-state model made explicit in the surface and worked out to the code;
when another doc disagrees, that doc is wrong.

---

## 0. The one rule

> **A `let mut` binding lives in the allocation of its lexical scope, and is
> visible throughout that scope.**

That is the whole model. Apply it to the two scopes a `let mut` can sit in and
every property of "state" falls out — no second law:

| | `let mut` in a **fn** | `let mut` at **actor** scope (the actor's "state") |
|---|---|---|
| lives in | scalar → a **register**; record → a **frame** | **always a region slot** (scalar or record) |
| visible to | that one fn | **every fn** in the actor |
| initializer runs | on fn entry — **each call** | on **spawn** — once (scope entry) |
| freed | on **return** | on **despawn**, with the region |
| mutated | `with mut (e)` (scalar) / `with mut { … }` (record), in place | identical |
| read | bare name / field projection | identical |

The differences are *which scope* → *which allocation*, *visibility*, and
*lifetime*. The binding law — the record load/store, the scalar rebind, the
in-place `with mut`, the `uniq` soundness (one dispatch touches it at a time, so
mutation in place is race-free) — is **identical** in both columns.

**Why an actor-scope binding is *always* a region slot, even a scalar.** The
`mut_lower` register law lets a *fn-scope* scalar `let mut` ride a register
because it *provably never escapes its fn*. An actor-scope binding is visible to
every fn in the actor and **persists across dispatches** — it escapes that
single-fn analysis by construction — so the register optimization cannot apply.
It is a word (or record) in the actor's region, reached by load/store. There is
nothing actor-special to invent; there is a `let mut` whose scope is an actor.

## 1. Why this reframe — the mistakes it ends (owner, 2026-07-23)

Every one of these is a wrong reflex the agent produced, and every one is the
*same* error: treating a state binding as a value/object instead of a scoped
binding. Read as "a `let mut` at actor scope," each is obviously wrong.

1. **"Thread the state record into each `receive` call."** You do not thread a
   `let mut`. You address it in its scope's allocation.
2. **"Give each actor a state slot at a fixed *global* (`CellBase`/`.data`)
   address."** A `let mut` does not live in a global; it lives in **its scope's
   allocation** — here, the actor's region. The fixed part is the *offset into
   that region*, never a global symbol.
3. **"Size it with `sizeof::<SomeState>()`."** The scope's allocation is the
   *actor's region*, sized by **`sizeof::<T>()` over the actor** (§3) — the sum of
   *all* its actor-scope bindings plus its receive blocks, not one hand-declared
   record.
4. **"Access state through an 'actor instance' / 'dispatch context' object."**
   No such object. Visibility is *lexical*: an actor-scope `let mut` is in scope
   for every fn in the actor. That is all "reachable from the actor's methods"
   means.
5. **"Remove the state smuggled into the message payload."** There was none. A
   binding is not a message field.
6. **Asking a mechanism question instead of reading the reference.**
   `tests/corpus_test_run/actor_state` writes the binding into its region at a
   known offset; the sugar is only that an actor-scope `let mut` *is* that
   region-plus-offset. The answer was in the corpus. (This pointed at
   `dummy_supervisor`, which wrote the offset arithmetic out by hand; that app
   was retired at T16 — `tests/corpus_parked/README.md` records where its
   coverage went.)

## 2. The surface — actor-scope `let mut` bindings (any name, any number)

An actor declares its persistent state as ordinary `let mut` bindings at actor
scope. The types are ordinary declared `record`s (or scalars). Nothing is a
keyword; nothing is named `state` by requirement.

```ck
record CounterState {
  index: u8
}

actor Counter {
  let mut foo: CounterState = { index: 0::u8 }   // an actor-scope `let mut` — that is all "state" is
  let mut receiveIndex: u8 = 0;

  fn spawn() -> Unit {}

  fn receive<Inc>(m: Inc) {
    receiveIndex with mut (receiveIndex + 1::u8);
    foo with mut { index: foo.index + 1::u8 }   // in-place field store, exactly a fn-local `let mut` record
  }

  fn receive<Report>(m: Report) -> Unit effect Log {
    receiveIndex with mut (receiveIndex + 1::u8);
    announce(("counted to: " ++ Show::show(foo.index::u64)) ++ "\n");

    Log::info(("We received: " ++ Show::show(receiveIndex)) ++ " messages"); // associativity needs the braces
  }
}
```

- Both `foo` and `receiveIndex` are actor-scope `let mut` bindings: each lives in
  the actor's region, each is visible to every fn, each is mutated with `with mut`
  (scalar: `x with mut (e)`; record: `r with mut { f: e }`) — the identical
  `mut_lower` law a fn-local `let mut` uses. The **name is conventional** —
  `state`, `foo`, `receiveIndex` are all equal; there is no privileged `state`.
- The record type is **declared normally** (`record CounterState`), the same
  record law that sizes and lays out any value. A binding may equally be a bare
  scalar (`receiveIndex: u8`).
- This **retires the `state { … }` keyword-block** and thereby **revises
  `plan_actor.md` §2** ("`state` keeps keyword status"). The revision is in the
  right direction: the surface now *says* what the model already *is* — an
  actor-scope `let mut`.

## 2a. The desugar — `actor` is a `record` + a network of trait impls (owner, 2026-07-23)

`actor Foo { … }` is **sugar**: a `record Foo` (the state) plus a network of `impl`s
over `Foo` — all ordinary CkLang you could write by hand. Every item in the block
maps to exactly one target:

| in `actor Counter { }`    | desugars to                              | author   |
|---------------------------|------------------------------------------|----------|
| `let mut x = e`           | field `x = e` of `record Counter`        | —        |
| `fn spawn`                | `impl ActorSpawn<Counter>`               | user     |
| `fn receive<M>`           | `impl Receive<Counter, M>` (one per `M`) | user     |
| any other `fn` (helper)   | `trait/impl CounterOps<Counter>`         | user     |
| *(compiler adds)*         | `impl Actor<Counter>` — `start`/`stop`   | compiler |

**Shared vs per-actor.** `Actor` / `ActorSpawn` / `Receive` are **shared** stdlib
traits — generic runtime code dispatches through them (`Supervisor` calls
`ActorSpawn::spawn`, the drain calls `Receive::receive`). `CounterOps` is
**per-actor**: the actor's own helpers, in their own trait so `Counter`'s `tally`
and another actor's `tally` never collide — CkLang has **no overloads** and **no
inherent impls**, so a per-actor trait is how a type gets its own functions. One
impl each; the strict orphan rule (`traits.md`) makes that automatic. (`start`/`stop`
could instead be one generic `Supervisor::spawnActor<T>` — same behavior, less
uniform; this plan keeps the trait form.)

**The rules that shape every impl below:** no `for` (the type is a trait argument,
`impl Trait<Counter>`), no `Self` (the actor type is named), no default method
bodies (traits are signatures only — so `start`/`stop` are a *generated* impl, not
inherited), receiver **first** (`traits.md` — `fn f(c: T, …)`). The compiler knows
the boundary from the **`actor` keyword**, never by matching a trait name — a
blessed `Actor` lang-item would trip `tests/architecture/traits.rs`.

### The shared traits (stdlib — signatures only)

```ck
trait Actor<T> {
  fn start()    -> ActorRef<T>   // acquire whole region, field-init, run spawn, register → ActorRef { id }
  fn stop(c: T) -> Unit         // deregister (id from c's header) + free the region — §3a hard kill
}

trait ActorSpawn<T> {
  fn spawn(c: T) -> Unit        // the initializer; `c` is the region-as-record
}

trait Receive<T, M> {
  fn receive(c: T, m: M) -> Unit   // one impl per message variant; receiver `c` first
}
```

`ActorRef<T>` = `{ id }` — the durable, typed *identity* of one spawned instance
(owner, 2026-07-23). [renamed Handle<T> → ActorRef<T> — owner, 2026-07-23: "name
things what they are"; the floor's machine-address type is likewise Address, not
Handle]. **Not** a mailbox, **not** a region pointer: a cached
region/mailbox **dangles on respawn** (the Supervisor can respawn a crashed
instance under the same id, fresh region), so the id is the one durable field and
everything else is resolved fresh from the registry. It is a POD value type,
phantom-typed on `T`, and it does exactly two things — `h.send::<M>(m)` and
`h.stop()`, both `id → registry → instance` (§4). Nothing but an id value crosses.

### An actor — three receives, a stateful helper, a pure helper

```ck
data CounterMessage { Inc, Report, Halt }   // messages declared OUTSIDE the actor

actor Counter {
  let mut count: u8 = 0::u8
  let mut seen:  u8 = 0::u8

  fn spawn() -> Unit {}

  fn tally() -> Unit {                   // helper that TOUCHES state → will take `c`
    count with mut (count + 1::u8);
    seen  with mut (seen  + 1::u8);
  }

  fn banner() -> String { "count = " }  // PURE helper → no `c`

  fn receive<Inc>(m: Inc) -> Unit {
    tally();                             // intra-actor call
  }

  fn receive<Report>(m: Report) -> Unit effect Log {
    announce((banner() ++ Show::show(count)) ++ "\n");
  }

  fn receive<Halt>(m: Halt) -> Unit {
    stop();                             // ambient binder
  }
}
```

### … desugars to exactly this

```ck
// state: bindings → fields, initializers → defaults. The header (`id`), the
// `mailbox` (timer + one ring per receive), and the arena (when used) are ALSO
// ordinary fields — nothing is a hidden "window" (owner, 2026-07-23). So the plain
// record fold sizes the WHOLE region; `sizeof::<Counter>()` needs no actor-special
// arm (§3).
record Counter {
  id:      ActorId,               // header — the registry key `stop`/`send` address by
  count:   u8 = 0::u8,
  seen:    u8 = 0::u8,
  mailbox: Mailbox<Counter>,      // timer + Σ rings, sized from Counter's receive set (§3)
}

// COMPILER-GENERATED — the lifecycle plumbing (per actor; it inlines).
impl Actor<Counter> {
  fn start() -> ActorRef<Counter> {
    let region = Alloc::os_acquire(sizeof::<Counter>()); // the WHOLE region — mailbox is a field, so the record fold covers it
    Counter::init(region);                               // record default-init: field defaults + mailbox cursors (§3) — no separate `install`
    ActorSpawn::spawn(region);                           // USER init, BEFORE the instance can route
    Supervisor::register::<Counter>(region)              // route-eligible now (§4) — returns ActorRef { id }
  }
  fn stop(c: Counter) -> Unit {
    Supervisor::deregister::<Counter>(c.id);             // deregister by id — no drain (§3a)
    Alloc::os_release(c);                                // c IS the region base — one free reclaims state + mailbox + arena
  }
}

// USER — spawn (empty here; `c` present to match the trait signature).
impl ActorSpawn<Counter> {
  fn spawn(c: Counter) -> Unit {}
}

// USER — helpers → a per-actor trait + its one impl (orphan rule → sole impl).
// `tally` touches state → takes `c`; `banner` is pure → no `c`.
trait CounterOps<T> {
  fn tally(c: T) -> Unit
  fn banner()   -> String
}
impl CounterOps<Counter> {
  fn tally(c: Counter) -> Unit {
    c.count with mut (c.count + 1::u8);
    c.seen  with mut (c.seen  + 1::u8);
  }
  fn banner() -> String { "count = " }
}

// USER — one Receive per variant. receiver `c` first.
impl Receive<Counter, Inc> {
  fn receive(c: Counter, m: Inc) -> Unit {
    CounterOps::tally(c);
  }
}
impl Receive<Counter, Report> {
  fn receive(c: Counter, m: Report) -> Unit effect Log {
    announce((CounterOps::banner() ++ Show::show(c.count)) ++ "\n");
  }
}
impl Receive<Counter, Halt> {
  fn receive(c: Counter, m: Halt) -> Unit {
    Actor::stop(c);
  }
}
```

### Receiver passing — not a new rewrite, the trait `receiver-first` you already have (owner, 2026-07-23)

This is **not** a bespoke "thread the region" pass — it is ordinary trait
`receiver-first` dispatch (`traits.md`), which the compiler already does for every
trait method. A fn takes `c: T` **iff it transitively reads a binding or an ambient
binder** (`stop`/`self`/`sender`); pure fns don't (`spawn` and every `receive`
always do). Inside each body:

| surface                                  | becomes               |
|------------------------------------------|-----------------------|
| `count` (bare binding)                   | `c.count`             |
| `stop()` (ambient)                       | `Actor::stop(c)`      |
| `tally()` (actor-local helper)            | `CounterOps::tally(c)` |
| `announce(…)`, `Show::show(…)` (foreign) | unchanged             |

That is the whole of "there is no `self`": the receiver `c` is passed exactly as
any trait method's receiver is, and every reference to state or lifecycle resolves
through it by coherence — the same way for a helper, a `receive`, and `stop`. So
§0's "you do not thread a binding" and this section do not conflict: the **binding
value** is never threaded; the **receiver** is passed by the trait law that already
exists — zero new machinery, and a smaller footprint than any ambient cell.

The desugar is **purely structural**, and its output is **hand-writable** — you can
build an actor by writing the record and impls directly, or use the keyword; the
sugar adds nothing you couldn't. It follows the blessed **`data`-is-sugar
precedent** (`lift.rs:350` — keyword kept in the CST, expanded at a semantic
stage), and it is a **shrink** (`CLAUDE.md` · "Shrink is the only legal direction"):
it deletes today's first-class actor machinery (`ck_codegen/actor.rs`) for a record
+ trait impls — `ActorId` survives only as a plain registry-key value (§4·1), not a
first-class actor object.

(This `Counter` is illustrative. The §8 gate corpus is the minimal `Inc` + `Report`
variant printing `counted to: 5`; the law is identical.)

### Known limitation — an actor page's reported positions are the expansion's, not the author's (2026-08-10)

The desugar is **source-to-source and re-parses**, so every span on an
actor-declaring page indexes the *regenerated* text. Nothing downstream knows
that, so **every position the compiler reports on such a page is the expansion's
line, not the line the author wrote** — diagnostics included, not just
`ckc sizes`. Measured on `tests/corpus/actor_state/Main.ck`:

| the author wrote      | at line | reported at line |
|-----------------------|---------|------------------|
| `actor Main {`        | 16      | 17               |
| `fn spawn()`          | 20      | 24               |
| `fn add(n: u8)`       | 26      | 37               |
| `fn report()`         | 30      | 40               |

and a name error on the author's line 23 (`reportx();`) renders as

```
  --> …/Main.ck:27:5
25 |     MainOps::add(14::u8, c);
26 |     MainOps::add(28::u8, c);
27 |     reportx();
   |     ^^^^^^^ E0301
```

— the wrong line **and** context lines the author never typed.

**Not fixable as a by-product of any query.** The pass does not copy bodies: it
reconstructs each one token by token (`desugar/rewrite.rs` — `count` → `c.count`,
`stop()` → `Actor::stop(c)`, `tally()` → `FooOps::tally(c)`). A correct fix is a
**desugar source map** — an emitted-range → original-range pair at every write in
`rewrite.rs` and `lifecycle.rs`, plus a translation layer wherever a span is
rendered. That is a slice, and it belongs here (diagnostics + desugar), not to a
consumer of the spans.

Until it lands, a consumer must **say so rather than imply a line it cannot
back**: `ckc sizes` prints one note per actor-declaring page
(`compile/sizes/mod.rs` · `DESUGARED_POSITIONS`, gated on
`ck_load::Expansions::blocks`).

## 3. Allocation & lifetime — the region *is* the actor record, sized by the record fold

By the rule, every actor-scope `let mut` lives in **the actor's allocation** —
**one region** — and (owner, 2026-07-23) so does everything else the actor needs:
the header (`id`), the `mailbox` (timer + one ring per receive), and the arena are
**ordinary fields of the actor record**, not hidden windows. This is not the
language for hiding memory. So the region size is **just the ordinary record fold
over the actor record** — no actor-special `sizeof` arm, no second law:

```
sizeof::<Counter>()  =  Σ over the record's fields F of  sizeof(F)
                     =  sizeof(id)                                   // header
                     +  Σ over `let mut` bindings B of  sizeof(B)    // §2 — the state
                     +  sizeof(Mailbox<Counter>)                     // timer + Σ_R concurrency(R) × block_size(R)
                     +  sizeof(arena)                                // 0 when the actor declares none
```

The mailbox is itself a **per-actor generated record type** `Mailbox<Counter>`
whose fields are one ring per `receive` (each `concurrency(R) × block_size(R)`,
`CLAUDE.md` receive-memory model) plus the timer. Because it is a field, the plain
record `sizeof` fold already covers it — the "extend `sizeof` to actor types" step
of earlier drafts **disappears** (§8).

- **The state term is a sum over *all* actor-scope bindings**, each at its own
  fixed offset by the record-layout law (declaration order). Two bindings, two
  fields.
- **Allocated once, at spawn** (`Alloc::os_acquire(sizeof::<T>())`, §5). This is
  scope-entry: the record's field defaults (incl. the mailbox cursors) and then the
  user `spawn` run here, **once** — which is why defaults are per-actor, not
  per-handler.
- **Freed as one region, at despawn** (`Alloc::os_release`). One region holds
  state *and* mailbox *and* arena, so one free reclaims all of it (owner: "we free a
  single region for that actor"). No per-field free, no GC.

## 3a. Ending — three explicit hard kills; program exit is an empty registry (owner, 2026-07-23)

There is **no transient / idle stop.** An actor stops in exactly one way — a
**hard kill**: halt, **do not drain** the mailbox, deregister the instance, free
its one region. That single operation has exactly **three callers**, differing only
in what the caller already holds:

| caller | holds | path |
|---|---|---|
| **self** (option 1) | the receiver region `c: T`; `c.id` is a field | `stop()` → `Actor::stop(c)`: deregister `c.id`, free `c` (region in hand) |
| **spawner** (option 2) | `ActorRef<T> = { id }` | `h.stop()` → `Supervisor::stop::<T>(h.id)`: look up region by id, deregister, free |
| **supervisor** (option 3) | ids in its own registry | `Supervisor::stop::<T>(id)`: same core |

All three bottom out in **deregister-by-id + free-region**; the self-stopper skips
the lookup because it is already running over the region. `spawn` returning stops
**nothing** — it is the init; the actor is then live-and-idle until one of these
three fires. An idle actor is a live actor.

**Program exit is not quiescence.** "The program is idle, wind it down" is a
GC/runtime idea (`CLAUDE.md` — don't import foreign problems); CkLang has no such
concept. The program ends when the **Supervisor's registry is empty** — its own
`let mut` (§4) holding zero live instances → there is nothing left to run → the
Supervisor calls `os_exit` (a 1:1 syscall, floor-legal). No mailbox scan, no
outstanding-message counter, no observer of "idleness": the registry emptying is
the Supervisor reading *its own state*. Actors leave that set **only** via the
three hard kills above. A server whose actors never self-stop simply never empties
the registry (correct — servers do not exit).

For the `counter` gate this is fully determined: `receive<Report>` prints
`counted to: 5` and then **self-stops** (option 1). One mailbox, drained FIFO, so
the five `Inc`s complete before `Report` is dequeued — the count is 5 when it
prints, and the `stop()` is last. Counter deregisters, the registry empties, the
program exits. No `Report`-calls-`exit` special case (that trap is still rejected):
the handler stops *its own actor*; program exit is the *consequence* of the live
set emptying.

## 4. Reaching a binding — send by type, the Supervisor router, lexical scope

Two questions answer here, both without an ambient cell: how a *message* reaches
the right handler, and how that handler *reaches its binding*.

**The send surface is by type — never a mailbox handle.** An actor holds no other
actor's mailbox. It names the **target actor type** and the **message type**:

```ck
actor One {
  receive<Int>(i: Int) -> Unit {
    Two::send::<String>(Show::show(i));      // send to Two, by type — no handle crosses
  }
}
actor Two {
  receive<String>(s: String) -> Unit effect Log {
    Log::info(s);
  }
}
```

`Target::send::<Msg>(payload)` is the whole **inter-actor** API — an actor names
another actor's *type*, never a mailbox; nothing but the message crosses.

**Two selections, one enqueue — the send layering (owner, 2026-07-23).** By-type
send is not the primitive; it is **round-robin sugar** over an id-addressed
enqueue. The primitive names the instance explicitly:

```ck
Supervisor::send::<T, M>(id: ActorId, m: M) -> Unit   // PRIMITIVE — id-addressed enqueue
Target::send::<M>(m)                                   // SUGAR — Supervisor picks id round-robin
```

`ActorId` is a **prelude type alias over an int** — `type ActorId = u8` (a plain
POD value; widen the int when instance counts demand it), *not* a first-class actor
object. Both calls are the same `id → registry → that instance's mailbox → copy m
into the next free block`. They differ only in *who names the instance*: the
primitive takes the id you hold; the sugar lets the Supervisor round-robin one for
you ("any `T` will do"). `M` is always pinned — it selects the ring and fixes the
size; `T` selects the registry list and compile-checks that `T` actually has a
`receive<M>`. There is no `...varargs`: a message is one typed value `m: M`.

At a spawn site you hold a `ActorRef<T> = { id }` (§2a), so the id stays encapsulated
and `T` comes from the handle — the two handle verbs are just this primitive and
the §3a kill:

```ck
h.send::<Inc>(Counter::Inc {})   //  ==  Supervisor::send::<Counter, Inc>(h.id, ·)
h.stop()                         //  ==  Supervisor::stop::<Counter>(h.id)   (§3a)
```

A materialized `getSender(id)` handle-with-a-`.send` is **rejected**: it is the
retired held-mailbox in a costume — either a no-op wrapper over the one-liner (if
`{ id }`) or a channel that **dangles on respawn** (if it caches a mailbox/region).
Send is one shot; resolve the id fresh, never cache the middle.

Because an `ActorId` is a plain POD value it can be a **message field**, so an actor
handed an id can direct-send to instances it did not spawn — actor-to-actor
addressing falls out for free. That makes an id a *de facto capability* (whoever
holds it can enqueue to / kill that instance); whether ids should be unforgeable is
a **deferred question**, not a v0 blocker.

**The Supervisor is the registry + router.** It owns the mapping from actor type
to that type's live instances' mailboxes:

```
Map<ActorType, List<Mailbox>>
```

It is a **runtime** structure by necessity: actors crash and are respawned, so
the instance lists change while the program runs — a compile-time table cannot
model a live population. It needs **no hashing**: every instance carries a
**unique id** (§4·1), so register / route / deregister are id-indexed, never a
hashed-type lookup. `ActorType` selects the list statically (the send site knows
`T`); the id addresses the instance within it.

This registry is **itself the Supervisor's own actor-scope `let mut`** (§0–§3) —
the router is an ordinary `fn` over that binding, no special machinery, closing
the loop with the state rule. `Target::send::<Msg>(payload)` routes through it.

> **Owner ruling (2026-07-24) — there is no program scope; there are only
> actors.** The routing slice's interim realization parked the registry in a
> program-global cell (`ck_lower/src/supervisor_cell.rs`, riding the generic
> `CellBase` law) on a "the Supervisor is one-per-program, so its scope is the
> program" reading. That reading is **REJECTED**: `Supervisor.ck` **is an
> actor**, started by `Bootstrap.ck`, and the registry is *Supervisor-scope*
> state — an ordinary actor-scope `let mut` in the Supervisor's own region,
> governed by §0 exactly like every other actor's state. "Program scope" /
> "global" are not CkLang concepts. A module-level `let mut` (as a `Main.ck`
> may carry) exists as a language feature but is **discouraged, never canon,
> never a design justification**. The cell is tolerated only as this slice's
> declared interim; the dedicated follow-up slice (queued ahead of the
> shadowing migration) makes `Bootstrap.ck` start the Supervisor actor and
> **deletes** `supervisor_cell.rs` and the `ck_supervisor_cell` symbol.

**Send is enqueue; the tick is dispatch — they are decoupled.** Sender and
receiver never rendezvous. `T::send::<MT>(m)` names two types and nothing else:
`T` = which actor, `MT` = which message — the types *are* the address; no handle,
no pointer crosses.

1. **Resolve `T` to an instance.** The Supervisor holds `Map<ActorType,
   List<Mailbox>>` — one mailbox per live instance, each installed in its own
   region (§6), each carrying an **instance id** (the key `stop` later
   deregisters by). `T` selects the list; a live instance is picked from it (one
   instance → that one; many → round-robin, §4 "Open").
2. **Enqueue the message — that is the whole send.** The value `m`, of known size
   `MT`, is **copied into the next free block of that instance's mailbox ring** —
   the ring **cycles** its write offset to that block (the term for advancing in a
   fixed ring; never *bump*, which means *allocate* — owner, 2026-07-23).
   `send` **returns immediately**: no call happens, no handler runs. The ring is
   bounded (`concurrency × block_size`, §3); a full ring + another send **crashes
   the system** — no allocation, no blocking, no unbounded queue.
3. **The tick drains — that is dispatch.** On a `Floor.tick` (the one sanctioned
   non-1:1 grain — `CLAUDE.md` · the floor) the mailbox **dequeues** a block,
   reads `MT`'s tag, and **directly calls `receive<MT>`** — a static tag → handler
   match, never a `CallIndirect` (the receive set is statically known —
   `plan_actor.md` §5). The handler runs over **that instance's region**, so it
   addresses its bindings by fixed offset (§0). At the handler's end the block is
   reusable — **over-write, never free** (`CLAUDE.md` · "The actor model").

**The full path — send and dispatch are two separate steps, joined only by the ring:**

```
T::send::<MT>(m)                                    ── SEND (returns immediately)
  → Supervisor: List<Mailbox> for T → pick instance (by id / round-robin)
  → copy m into the next free block of that instance's mailbox ring

Floor.tick                                          ── DISPATCH (later, decoupled)
  → mailbox dequeues a block
  → static MT-tag → receive<MT>                      (direct call, no table)
  → handler runs over that instance's region         ← reaches its bindings
  → block marked reusable
```

**Why deterministic:** a typed copy into a bounded ring (send), drained by a
periodic tick that makes a static call (dispatch) — no heap, no scheduler, no
waiting. Every size is known ahead of time; the ring is the only thing between
sender and receiver.

**Reaching the binding, once the handler runs.** `foo.index` / `receiveIndex`
resolves to a **load/store at `region base + binding offset (+ field offset)`**,
offsets compile-time-known — the same instruction `Foo.ck` writes by hand
(`Floor::store(Floor::handle_at(region, off), v)`). *Why the handler may name it:*
lexical scope — an actor-scope `let mut` is in scope for every fn in the actor.
*Why the region base is the right one:* the handler was dispatched (on the tick)
from **that instance's mailbox**, which is installed in **that instance's region**
— so the region reaches the handler *through the mailbox that invoked it*, never
an ambient cell.
Across many sends to one instance it is the same region, so five `Inc`s
accumulate and `Report` observes the total.

**Rejected realizations** (each is §1 again): a threaded binding value, a
message-payload field, a global `CellBase` slot, an ambient "current-actor" cell /
adopt-evict, a synthesized instance object. Any interim states its honesty and
dies into this design; it never smuggles one back.

**Multiplicity — start with round-robin (owner, 2026-07-23).** When
`registry[Target]` holds **multiple** instances (`List<Mailbox>`),
`Target::send` targets **one**, picked **round-robin** across the list (a single
instance → that one; that is the degenerate case, not a separate rule). Fan-out
to all instances is a later option, **not** the start. The single-instance
corpus (`counter`) exercises the degenerate case; round-robin is the standing
multi-instance rule.

## 5. `spawnActor<T>` — the canonical body (owner, 2026-07-23)

Read through the rule: `spawnActor` allocates the actor's scope (its region — the
**whole** region, since the mailbox is a field, §3), runs the scope's initializers
(field defaults, then `spawn`), and **registers** the instance, handing back a
`ActorRef<T> = { id }`.

Under §2a this whole body **is `Actor::start()`** — a **compiler-generated
`impl Actor<T>`** (CkLang traits have no default bodies, so the plumbing is emitted
per actor, monomorphized on `T`); the free-function `spawnActor<T>` here is just its
pre-desugar spelling, and the DRY alternative if you prefer one generic fn over a
generated impl. The registration step is `Supervisor::register::<T>(region)` (a
plain fn over the Supervisor's registry `let mut`, §4) — it returns the `ActorRef`;
`Mailbox::install` **disappears** (the mailbox is a field default-inited at
scope-entry, not a separately-installed region). `stop` is the §3a hard kill.

```ck
fn spawnActor<T>() -> ActorRef<T> {
  let region = Alloc::os_acquire(sizeof::<T>());   // 1. allocate the actor's scope — the WHOLE region (mailbox is a field, §3)
  T::init(region);                                  // 2. record default-init: field defaults + mailbox cursors (§3) — no separate `install`
  T::spawn(region);                                 // 3. run `spawn` — the USER init, over the region
  Supervisor::register::<T>(region)                 // 4. register the instance; returns ActorRef { id } (§4)
}
```

`Supervisor::register::<T>(region)` **registers this instance** into the
Supervisor's registry `Map<ActorType, List<instance>>` under key `T`, mints its
`id`, and **returns `ActorRef<T> = { id }`** (§4) — the mailbox is a *field of the
region*, so nothing but the region base is registered and nothing but an id comes
back. `stop` is its twin — deregister by id and free the region (§3a). Only one
thing here is genuinely new machinery: generic **`T::spawn(region)` slot dispatch
through the type parameter `T`** — `Supervisor.ck` states it ("running a NON-empty
init generically needs slot dispatch through the type parameter (`T::spawn()`) — a
resolver step not yet built"). Under §2a it is a monomorphized qualified-trait call
(`ActorSpawn::<T>::spawn`), not a new dispatch kind.

## 6. The region layout law — it *is* the record layout law

One region, and its layout is nothing new: it is **the ordinary record-layout of
the actor record** (owner, 2026-07-23). Header, bindings, mailbox, arena are all
fields (§2a, §3), so the same field-offset arithmetic that lays out any `record`
lays out the region — there is no separate "windows" law to keep in sync:

```
[ id │ actor-scope `let mut` bindings │ mailbox (timer + rings) │ arena ]
   ── the fields of `record Counter`, in declaration order ──
```

User bindings take their declaration-order offsets; the compiler-appended fields
(`id`, `mailbox`, `arena`) follow. Binding-lowering and mailbox-lowering read the
**same record field offsets** — one law, not two tables that must agree. `despawn`
releases the one region, and one free reclaims state + mailbox + arena together.

## 7. What the code does wrong today — a scope error

- **`build_state_block` allocates the actor-scope bindings on the *fn frame*.**
  `ck_lower/lower/mut_lower.rs` (`build_state_block`) emits a `FrameAlloc` +
  default stores at **every** slot body's entry (`entry.rs`, `lower_body_state`).
  A `receive` handler is an ordinary fn, so this runs **per message** — the
  bindings reset each call. In rule terms: it put **actor-scope `let mut`s in fn
  scope**. `tests/corpus/counter` sends five `Inc`s then `Report` and prints
  **`counted to: 0`**; the target is **`counted to: 5`**.
- **`spawnActor` is a bare alias for `install`** (`Supervisor.ck` —
  `Mailbox::install::<T>()`): no region ownership, no registry `register`, no
  `spawn`, returns a mailbox not a `ActorRef`. Must become §5.
- **`install::<T>()` allocates its own ring-only region** (`Mailbox.ck` —
  `install_raw(1, 8)`, 48 bytes, no bindings window). Must be **deleted**: the
  mailbox is a *field* of the actor region (§3, §6), default-inited at spawn — not
  a separately-installed region.
- **There is no router — `send` is a direct call.** `ck_lower/lower/method_impls.rs`
  compiles `mailbox.send(msg)` to `Call(receive_fn, [msg])`, bypassing any
  registry or per-instance mailbox and dropping the receiver. Must become the §4
  path: `Target::send::<Msg>` → Supervisor registry → per-instance mailbox →
  `receive<Msg>` over that instance's region. (There is also no `Map<ActorType,
  List<Mailbox>>` registry and no `send`-by-type surface yet — both are §4/§8.)

## 8. The change, in build order

**State + routing core** — flips `counted to: 0` → `5`; the `counter` gate proves
it:

1. The actor's region **is the actor record** — bindings, `id`, `mailbox`
   (timer + rings), and arena are fields at their record-layout offsets (§3, §6).
   No hidden windows.
2. **The Supervisor registry** — its own actor-scope `let mut`
   `Map<ActorType, List<instance>>` (§4); `Supervisor::register::<T>(region)` adds
   the instance and returns `ActorRef<T> = { id }`; `Supervisor::stop::<T>(id)`
   removes it and frees the region (§3a).
3. **The send layering (§4)** — `Supervisor::send::<T, M>(id, m)` is the
   id-addressed enqueue **primitive**; `Target::send::<M>(m)` is **round-robin
   sugar** over it; `h.send::<M>` / `h.stop()` are handle sugar. All route through
   the registry to the per-instance mailbox → `receive<M>` over that instance's
   region, replacing the direct `Call(receive_fn, [msg])`.
4. **`build_state_block` addresses the bindings off the region the handler runs
   over** — load/store at `region base + binding offset (+ field offset)` —
   instead of a per-body `FrameAlloc`; initializers run once at spawn, not per
   handler. An actor-scope scalar binding is a region word, never a register (§0).
5. A **codegen param-binding generalization** so the handler receives its region
   (the contiguous `param_base + i` scheme cannot admit an injected param without
   colliding with the resolver's `sender`/`stop`/message locals).

**Then the surface**, so `spawnActor` reads exactly as §5:

6. `Mailbox::install::<T>()` is **deleted** — the mailbox is a field of the actor
   record, covered by the ordinary record `sizeof`/layout fold (`arena_size/mod.rs`)
   and default-inited at spawn (§3). The "extend `sizeof` to actor types" step of
   earlier drafts is **gone**: no actor-special `sizeof` arm, only the record fold
   over a record that now has a `mailbox` field.
7. `spawnActor<T>` returns `ActorRef<T>` (§5): acquire the whole region, field
   default-init, `T::spawn(region)`, `Supervisor::register`. `-> Mailbox<T>` is
   retired.
8. `Actor::start` (register → ActorRef) / `Actor::stop` (deregister-by-id + free)
   and `ActorSpawn::spawn` init — as **trait impls (§2a): a compiler-generated
   `impl Actor<T>` for `start`/`stop`, user-authored `impl ActorSpawn<T>` /
   `impl Receive<T, M>` for `spawn`/`receive`** — dispatched by the **existing
   static coherence law** (`Trait<T, …>::…` → `FnId`, no vtable —
   `method_impls.rs:28`). The "slot dispatch through `T` not yet built"
   (`Supervisor.ck:100`) is *not* new machinery — it is a monomorphized
   qualified-trait call. **Guard:** it must stay generic coherence — no
   `resolve(…) == "Counter"` probe, no per-actor arm.

**The §2a desugar collapses steps 6 and 8** from "build a new mechanism" to "reuse
a law the compiler already has" — the record `sizeof`/layout fold (now covering the
`mailbox` field), and static trait dispatch. Step 5 (region as data-last receiver)
is the one genuinely new codegen generalization that remains, and it is generic
(not per-actor). Add one build step: **desugar `actor` → `record` (with
`id`/`mailbox`/arena fields) + `impl Actor` (start/stop) + `impl ActorSpawn` +
per-actor `impl CounterOps` + `impl Receive<M>` per handler**, with the §2a
receiver-passing (ordinary trait `receiver-first`, not a bespoke thread), following
the `data`-is-sugar expansion point (`lift.rs:350`), and **delete** the first-class
actor path (`ck_codegen/actor.rs`) it replaces — `ActorId` survives only as a plain
prelude alias (`type ActorId = u8`, §4). A shrink, not a re-home.

**Target:** `ckc run tests/corpus/counter` prints `counted to: 5` **then the
program exits** — the registry empties after Counter self-stops (§3a).
`ck_driver/tests/counter_run.rs` asserts it (spawn runs once, five `Inc`s route
through the registry to the same instance, `Report` observes the accumulation and
self-stops, no state in the payload). `Main` sends by type —
`Counter::send::<Inc>(Counter::Inc {})` — no mailbox handle in user code. The
`Report` path ends in `stop()` — an ordinary `Actor::stop(c)` trait call (§2a);
its call site (handler or helper) carries no special meaning, so `announce`
calling it is exactly as correct as `receive<Report>` calling it.

**References:** `tests/corpus_test_run/actor_state` and `actor_state_size` (a
binding IS its region-plus-offset); `CLAUDE.md` · "The actor model — a runtime
boundary, nothing more" (governing; never contradict). The by-hand model this
used to cite, `dummy_supervisor`, was retired at T16 — see
`tests/corpus_parked/README.md`.
