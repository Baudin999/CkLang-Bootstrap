# plan_actor.md — an actor is a memory boundary with a mailbox

This replaces the earlier stub. It is not a log. It is the set of rules the code
must obey, stated once, plainly, in the register of `plan_values_02.md`. When the
code disagrees with this file, the **code is wrong** (§6 lists where).

The goal, in one breath: **an actor is not a compiler concept.** It is a `uniq`
state region plus a set of ordinary `fn`s the runtime dispatches messages into —
nothing the lexer, parser, or a Rust fact-table needs to know by special shape.
The whole runtime (`Mailbox.ck`, `Clock.ck`, `Scheduler.ck`, `Supervisor.ck`) is
already CkLang over the floor; the drift is entirely in the *machinery that still
treats "actor" as a first-class thing in the compiler*. This plan deletes that
machinery down to **exactly one** sanctioned floor grain. Zero new keywords, zero
new intrinsics, zero new name-probes — every step subtracts.

This is the `bit` lesson (`plan_values_02.md` §4d, `CLAUDE.md` — "a new primitive
is a one-file `from_name` edit, never a keyword-lock revision") applied to
actors: **specially-named slots are recognized by name, never by hard token or by
a driver matching a stdlib symbol string.**

---

## 1. An actor is a `uniq` state region + named `fn` slots. That is the whole model.

An `actor` declaration desugars to three things the compiler *already* has:

1. a **`uniq` record** — the `state { … }` block, living at the base of the
   actor's arena (the post-state region; `ck_lower/lower/state_facts.rs` already
   lays it out one word per field). This IS the "memory boundary." It is `uniq`,
   mutated in place with `with mut`, race-free because one dispatch touches it at
   a time (`docs/actors.md` "Actor state is mutable").
2. a set of **ordinary `fn`s** — the slots (`spawn`, `despawn`, `receive`,
   `http`, the HTTP verbs). Each is a `fn` signature + body; strip the leading
   slot word and it is character-for-character a `FnDecl`
   (`ck_parser/actor_decl.rs:10-13` proves it — the three fn-shaped slots already
   *share `parse_actor_method_slot`*, a `FnDecl` signature parameterised only by
   node kind).
3. a **dispatch table** — the tag → handler map the runtime routes messages
   through (`docs/decisions/decisions-scheduler-model.md` "The per-actor dispatch
   is a tag → handler table"). Built by the resolver from the `receive` fns; not
   surface.

There is no fourth thing. Lifetime, supervision, and effect-set are **not**
machinery — `const lifetime` / `const supervise` are ordinary actor-root consts
(`docs/actors.md:30`), and the effect-set is *computed* off the slots' rows, never
declared (`docs/actors.md:112-129`). Nothing here needs a keyword or a Rust arm.

## 1b. The whole model in one actor (owner's worked example)

Every construct below is something the compiler *already* has — no special actor
shape, no `SpawnExpr`, no scheduler loop. This is the target the whole slice
subtracts toward.

```ck
actor Something {          // the Supervisor is nothing special — just another actor like this

  state {
    tickHandle: Handle
  }

  fn spawn() -> Unit {     // spawn is nothing special — an ordinary fn slot WE use to start the actor
    tickHandle = Clock::tick(doSomething, 20ms)   // doSomething is INLINED here — NOT a function pointer;
                                                  // units are first-class, so `20ms` is used directly
  }

  fn doSomething() -> Unit {
    // do something
  }

  fn despawn() -> Unit {
    // cleanup the tickHandle
  }
}
```

Reading it against the model:

- **`state { tickHandle: Handle }`** is the `uniq` record — the memory boundary
  (§1·1). It is the *only* mutable persistent thing; a `fn` has a stack, an actor
  has `state`.
- **`spawn` / `doSomething` / `despawn`** are ordinary `fn`s recognized **by
  name** (§2), not by keyword. Strip nothing — they are already `FnDecl`s.
- **`Clock::tick(doSomething, 20ms)`** is the surface over the one sanctioned
  grain, `Floor.tick` (§4). It registers `doSomething` — **inlined at the
  registration site, never a stored function pointer** (the no-fn-pointer lock) —
  to fire every `20ms`, and returns a `TickHandle` stored in `state` and torn down
  in `despawn`. Units (`20ms`) are first-class values, used directly.
- **There is no loop, no `cycle`, no `step`.** The recurrence *is* the tick; the
  single-threaded event loop dispatches ticks as messages. `Supervisor.ck` is
  exactly this shape, plus `receive` slots to spawn and observe other actors and
  emit the meta stream.

## 1a. The actor is ring-fenced — its memory bound is computed, not measured.

This is the natural completion of "an actor is a memory boundary." Once every
value is a `(position, length)` **offset** into the actor's fenced region — no
heap, no GC, no pointers, no addresses (`plan_values_02.md` §4) — the region only
*is* a fence if its **size is a compile-time bound**, not a runtime-measured
high-water. The interim model *measured* `ArenaHighWater = state + max
single-dispatch transient` and reset per dispatch; that is **observational**.
Ring-fencing means **predicting** it. The bound is:

```
actor_region = header
             + Σ sizeof(state field)                 // bounded: String<N>, List<T,N>, PODs
             + mailbox.capacity × slot_width          // install-time constants
             + Σ over receivers R of concurrency(R) × transient(R)   // the frames that can coexist

program_size = Σ over actors of actor_region
             + timer_table.capacity × stride + header  // ONE cell, the whole program's
```

**The timer table is a PROGRAM term, not an actor term** (corrected 2026-08-12;
it was written above as `timer_table.capacity × stride` inside `actor_region`).
What is built is **one table for the whole program** — a single zero-initialized
program cell in the entry shell — and an actor holds **one row** in it, not a
table of its own. Folding a whole table into `actor_region` would multiply one
static cell by the actor count, and would inflate the very number `--mem` gates
against that actor's measured arena high-water: the table is not in the actor's
arena at all. So the term is reported once, beside the actors and distinguishable
from them (`ckc sizes`' `timer table (program-wide)` line), and the per-actor
fold in `ck_types::arena_size` — `state + call stack + mailbox` — is untouched.

The geometry is `ck_codegen`'s and is published as `ck_codegen::tick` so
the size query prices the cell the emitter actually writes rather than keeping a
second copy of the arithmetic: **64 rows × 56 B + a 16 B header = 3600 B**. It is
**conditional, never a flat tax** — a program-global cell is defined on first
touch and only a registration touches this one, so a program with no tick site
declares no symbol and the size law reports no line. Both halves are gated
(`ck_driver/tests/timer_table_size.rs` against the emitted object's own symbol
size, `ck_driver/tests/sizes_query.rs` against the report tree), and the capacity
is pinned from the runtime side by the `timer_table_capacity_is_sixty_four` /
`timer_table_full_traps` capability cell pair.

Every term is bounded **because the value types and loops are bounded** —
`bounded-everything` paying out at the region level. The region is reserved once
from the OS, sized at compile time, and **never grown**. Overflow stops being
undefined behavior and stops even being an expected raise: against a proven bound
it is a **defensive backstop** that only fires on a bound-computation bug.

**The one hard piece — `transient(H)`**, the max bytes a single handler allocates
between resets — is stated honestly, not hidden. Straight-line code is a **sum**
of allocation sizes. A `while<N>` loop is the subtle case: per-iteration scratch
freed each iteration contributes `max`, but allocations that persist to
end-of-dispatch contribute `sum × N`. The arena/layout pass must distinguish the
two. Bounded loops guarantee the bound is *finite*; the work is making it *tight*.
This is the open analysis to design — the rest of the calculation is arithmetic
over already-bounded terms.

**Concurrency is declared, so both the region and the stack are computable**
(owner, 2026-07-09). The only concurrency is actor-to-actor via receivers; each
receiver declares a **max number of concurrent calls**, `concurrency(R)`. That one
number bounds two things at once: the **ring-fence** — at most `concurrency(R)`
transient frames of `R` coexist, so `R` contributes `concurrency(R) × transient(R)`,
reclaimed as each call returns — and the **stack depth**, `concurrency(R) ×` the
call depth of `R`, itself finite because intra-actor calls are direct/inlinable
(no function pointers) and every loop and recursion is bounded. A receiver with no
declared concurrency is serial (`concurrency = 1`) and its term collapses to
`transient(R)`.

**The payoff is on-brand.** An actor's total memory becomes **knowable from
source**: the compiler emits "this actor reserves *X* bytes" to the meta stream
and *proves* the actor can never touch a byte outside its block. The ring-fence is
the proof, not the hope.

## 2. Slots — `despawn`/`http` de-keyword; `spawn`/`receive` stay keywords (owner, 2026-07-21)

**FINAL RULING (owner, 2026-07-21).** The four fn-shaped slots split into two
groups, not one:

- **`despawn` and `http` de-keyword to ordinary `fn`s**, recognized **by name**
  at the accessor (`ck_syntax::ast::actors` — `despawn_slots(src)` /
  `http_slots(src)` filter `FnDecl`s by name; `helper_fns(src)` excludes those
  names). They carry no special call form or type, so the `Primitive::from_name`
  discipline applies cleanly. Write `fn despawn(…)`, `fn http(…)`.
- **`receive` keeps its keyword.** Its `<Msg>` is a generic-**argument** (a
  concrete type / union dispatch key — e.g. `receive<Unit or Todo::TaskErr>`),
  and the parser holds **no source text**, so it cannot be routed through the
  ordinary `fn`-generic-**parameter** grammar (`parse_generic_params` rejects a
  union; only `parse_generic_args` accepts it) nor recognized by identifier text.
  It stays a token-routed `ReceiveSlot`. Multiplicity keyed by message type is a
  *resolver rule* (E0737). **The parameter form `fn receive(msg: T)` is REJECTED**
  — two `fn receive` at one path disambiguated by argument type is overloading,
  which `plan_coherence.md` forbids; the `<Msg>` type-arg is the sanctioned key.
- **`spawn` keeps its keyword.** It carries the `<Actor>::spawn(args)` call form
  (`SpawnExpr`) and the `Actor<T>` **producer** semantics (`ExprKind::Spawn` →
  `ck_types::actor_spawn::synth_actor_spawn`). De-keywording it would force
  deleting `SpawnExpr` (the text-less parser recognizes `::spawn` only via the
  `Spawn` token) AND re-implementing the `Actor<T>` type over the static-call
  path — real work bundled with the **spawn-kernel slice** (where `Counter::spawn()`
  first *runs*; today it is the honest `SpawnUnsupported`-at-lower). Not a
  front-end subtraction.
- **`state` and `actor` keep keyword status** (genuine block/declaration grammar).
- **`uses` is already deleted.**

**Uniform surface:** both `spawn` and `receive` accept an **optional leading
`fn`** (`fn spawn(…)`, `fn receive<Msg>(msg)`), routed by peeking the token after
`fn` (never identifier text), so all four slot declarations read `fn <name>`.
**Reserved actor surface = `actor` / `state` / `spawn` / `receive`.**

## 3. A slot *call* — `SpawnExpr` survives this slice (owner, 2026-07-21).

`Counter::spawn(42)` is shape-identical to `Path :: ident ( args )`, but it is
**still parsed via the bespoke `SpawnExpr` node** (`ck_parser/path.rs` recognizes
`:: spawn` on the `Spawn` token). The eventual deletion of `SpawnExpr` in favour
of the universal static call is **coupled to `spawn`'s de-keywording**, and both
are **deferred to the spawn-kernel slice** (owner, 2026-07-21): the text-less
parser cannot recognize `::spawn` once `spawn` is an ordinary `Ident`, and once
`SpawnExpr` is gone the `Actor<T>` producer semantics (`ExprKind::Spawn` →
`synth_actor_spawn`) must be re-expressed over the static-call path — real work,
not a front-end subtraction. Until then `spawn` keeps its keyword and `SpawnExpr`
stays exactly as-is.

## 4. The runtime is CkLang. The floor is one grain wider than the syscalls — deliberately.

Every runtime unit is real CkLang over `Floor.*` / `Alloc.*`: `Mailbox.ck` (the
bounded FIFO ring, straight-line word ops), `Clock.ck`, `Scheduler.ck` (the kernel
*policy* — drain order, per-dispatch arena reset, park, drain-exit), `Supervisor.ck`.
The compiler holds **no** actor runtime logic.

The floor is `Floor.ck` — the OS syscalls, the raw `mmap`/`munmap`, and the memory
machine-ops (`load`/`store`/`handle_at`) — **plus exactly one sanctioned exception**:
the **recurring tick** (`Floor.tick`, the
`setInterval` grain). Its *emission* grounds in an OS clock/nanosleep-family
syscall (`clock_*` / `nano*`) — an OS-floor way to deliver a message on a tick;
what makes it the one sanctioned **grain** rather than an ordinary syscall leaf is
the **fire-indefinitely** recurrence. Every CkLang loop carries a declared bound
(`while<N>`, `rec<N>` — the bounded-everything lock); anything that must run
indefinitely is not a loop but a handler registered on a tick (`Clock::tick(handler,
ms)`, §1b — `handler` inlined, never a function pointer), and that recurrence is
the one form the surface *deliberately cannot spell*. This is **owner-locked**.
There is **no scheduler `cycle` / loop-head**; the tick is the only non-syscall
grain, and it stays.

## 5. The `= intrinsic`s in `Supervisor.ck` are feature-gaps, not design — they retire, they don't earn a channel.

Four `Supervisor.ck` operations are `= intrinsic` today
(`supervisor_facts.rs:4-11`): `dispatch` (route a message to a handler),
`adopt`/`evict` (write the current-arena cell), `raise_word` (read the
raise cell). None is a permanent floor primitive; each is a placeholder for a
language feature not yet lifted:

- **`dispatch` → a static tag → handler match, no function pointer.** CkLang has
  **no function pointers and no fn-typed values** (owner, 2026-07-09): the only
  concurrency is actor-to-actor via receivers, and intra-actor calls are ordinary
  (aggressively inlinable) direct calls. An actor's receive set is *statically
  known*, so `dispatch` lowers to a **tag → direct-call match** (a switch to the
  handler for the message tag), never a `CallIndirect` through a pointer. This
  **removes the LC8 dependency entirely** — the special form is deleted once the
  match is lowered, not gated on fn-typed values.
- **`adopt`/`evict`/`raise_word` → the mutable cell is `state`.** A written
  arena/raise cell is a mutable persistent word — which the language already names
  exactly one way: an actor's `state`. The end state folds these into ordinary
  `state`-field reads/writes on the supervisor actor (the same generic law
  `state_lower.rs` already lowers), deleting the intrinsics.

Until those features land the intrinsics stay — but as **ordinary intrinsic
leaves in the one registry** (`ck_resolve/intrinsics.rs`), *not* as a bespoke
driver fact-table (§6). Their removal (§6/Step 6) is the tail of this plan —
`dispatch` by the static tag → direct-call match, the cells by `state` — tracked,
never worked around by growing surface. **No LC8 gate.**

## 6. Where the code must change to obey this file

The code currently treats "actor" as a first-class compiler concept in four
descending layers. Every item is closed by **deletion + reuse of an existing
generic law** — never by adding a case. Paths are relative to `src/rust/crates/`.

- **Lexer — DONE (owner, 2026-07-21): only `despawn`/`http` die.** `ck_lex/keywords.rs`:
  `despawn` and `http` deleted; **`spawn` and `receive` KEEP keyword status** (§2);
  `uses` already gone; `actor`/`state` kept. The `Despawn`/`Http` `SyntaxKind`
  token variants are removed with them.
- **Parser — DONE: only `despawn`/`http` productions die.**
  `ck_parser/actor_decl.rs`: `parse_despawn_slot`/`parse_http_slot`/
  `parse_actor_method_slot` deleted; **`parse_spawn_slot` and `parse_receive_slot`
  KEPT** (each now consumes an optional leading `fn`). The body loop routes
  `Spawn`/`Receive` (bare or after `fn`) to their productions; `fn despawn`/
  `fn http` fall through to `parse_fn_decl`. The `DespawnSlot`/`HttpSlot`
  `SyntaxKind`s are deleted; **`SpawnSlot`/`ReceiveSlot` KEPT** (`ck_syntax`).
- **Parser — `SpawnExpr` SURVIVES this slice** (§3): its deletion is coupled to
  `spawn`'s de-keywording, deferred to the spawn-kernel slice. Left byte-for-byte
  as-is.
- **Resolver — recognize `despawn`/`http` by name (the `from_name` move).**
  `ck_resolve/actors.rs` recognizes `{ despawn, http }` by name at the accessor;
  `spawn`/`receive` stay node-kind-keyed. E0306 (duplicate `spawn`/`despawn`) and
  E0737 (duplicate `receive` per message type) stay — E0306 now anchors on the
  `Spawn` keyword token for `spawn` and the name `Ident` for the de-keyworded
  `despawn`.
- **Lowering — three driver fact-tables that name-probe stdlib symbols.**
  `ck_lower/lower/scheduler_facts.rs`, `supervisor_facts.rs`, `state_facts.rs`
  locate `FnId`s by their stdlib symbol name (the scheduler's recurrence,
  `Supervisor::dispatch/adopt/evict/raise_word`) and desugar the call sites — the
  exact `resolve(...) == "Name"` probe `CLAUDE.md` forbids. Fold each into the one
  intrinsic registry (`ck_resolve/intrinsics.rs`): the sanctioned `tick` grain
  (§4) is an ordinary intrinsic leaf; the four `Supervisor` forms are ordinary
  intrinsics until §5 retires them. **No bespoke fact channel survives.**

There is **one** slot-declaration form (`fn`), **one** slot-call form (static
call), **one** intrinsic-recognition path (the registry), and **one** floor grain
beyond the syscalls (the tick). If a fix introduces a second path for "actor,"
it is wrong.

---

# Implementation plan — the simplest route

*All paths relative to `src/rust/crates/`. Working policy is `plan_values_02.md`'s:
delete wrong code unceremoniously, no backwards compatibility, reducing code beats
keeping tests green — a test encoding the old (actor-is-special) model is itself
wrong and is deleted, not preserved.*

## Reduction budget — this refactor only subtracts

1. **Lines go down.** Every step is a net deletion: five keywords, four+ parser
   productions, one expression node, three fact-tables. The only additions are the
   resolver's closed-name recognition (which *generalizes* the existing per-kind
   dispatch, not new surface) and the registry entries the folded intrinsics move
   into (a re-home into the existing path, not a new one). A step whose diff is
   net-positive skipped a deletion — find it before merging.
2. **No new keyword, no new intrinsic, no new name-probe.** The floor stays pinned
   at the sanctioned ISA (the `tick` grain, already counted). No step may add a
   `match`/`if` arm keyed on a **stdlib symbol name** — that is the precise drift
   this plan deletes. Mechanize it: extend `ck_driver/tests/architecture/main.rs`
   with a forbidden-`resolve()==Name`-probe check so the fact-table pattern cannot
   grow back.

## Step 0 — delete `uses` (trivial, uncoupled)

`ck_lex/keywords.rs`: delete the `uses` keyword and its `SyntaxKind`. Zero grammar
consumes it, zero usages remain. Pure deletion, lands alone, proves the budget.

## Step 1 — resolve `receive`'s binder fork (owner)

Before any parser change: settle §2's fork — `fn receive(msg: CounterMsg)`
(parameter-typed, the ordinary-`fn` end state) vs. keeping `receive<T>(msg)`. The
parameter form is what unlocks the uniform-slot grammar in Step 2; the generic
form keeps `receive` distinguishable only by a residual rule. Owner decides;
nothing downstream is written until this is pinned.

## Step 2 — uniform slot grammar: slots are `fn`s (parser + lexer + syntax)

Land as one commit (de-keywording without the grammar leaves `spawn(` ambiguous):

- Delete `spawn`/`despawn`/`receive`/`http` from `ck_lex/keywords.rs` and their
  `SyntaxKind`s.
- `ck_parser/actor_decl.rs`: the actor body loop parses each fn-shaped slot as a
  `FnDecl`; delete `parse_*_slot`/`parse_actor_method_slot` and the four slot
  `SyntaxKind`s. `state` and `test` blocks and `const` are unchanged.
- Update `ck_syntax` projections (`ActorMethodSlot`, `ReceiveSlot`) to read the
  slots as `FnDecl`s carrying a recognized name.

## Step 3 — delete `SpawnExpr` (parser + syntax)

`ck_parser/expr.rs`: delete `parse_spawn_tail` and the spawn-branch in
`parse_path_or_spawn` (`:338-361`); `Foo::spawn(args)` falls through to the
universal static-call parse. Delete the `SpawnExpr` `SyntaxKind` and its
`ck_syntax/bodies.rs` projection. Depends on Step 2 (spawn must no longer be a
keyword the path parser chokes on).

## Step 4 — recognize slots by name (resolver)

`ck_resolve/actors.rs`: dispatch the closed name set
`{ spawn, despawn, receive, http, verbs }` to lifecycle/dispatch roles by name
instead of by `SyntaxKind`. Re-key E0306 and E0737 onto the recognized name. This
is the `from_name` move — the actor resolver shrinks to "which recognized name is
this `fn`," and everything else is ordinary body resolution it already runs.

## Step 5 — fold the fact-tables into the intrinsic registry (lowering)

The deepest cut. `scheduler_facts.rs` / `supervisor_facts.rs` / `state_facts.rs`
locate stdlib `FnId`s by symbol name and special-desugar the call sites. Move each
recognition into the one registry (`ck_resolve/intrinsics.rs`):

- The scheduler's recurrence becomes the `tick` intrinsic leaf — the sanctioned
  grain (§4) — recognized like `Floor.*`, its registration emission owned by
  codegen keyed on the intrinsic, not a driver name-probe. There is no `step` and
  no loop-head: the scheduler is an ordinary actor whose ticks arrive as messages.
- The four `Supervisor` forms become ordinary intrinsic leaves in the same
  registry (their §5 retirement is Step 6). `state_facts`' layout is data the
  resolver already computes off the `state` block; the driver channel goes.

Delete all three `*_facts` modules. This is where "the compiler stopped knowing
about actors" becomes literally true — after it, the only actor-specific Rust is
the resolver's name recognition (Step 4) and the one sanctioned intrinsic.

## Step 6 — retire the `Supervisor` intrinsics

Tracked, not worked around. **No LC8 gate:** `dispatch` retires by lowering the
static tag → handler match to **direct calls** (§5) — there are no fn pointers to
wait on. When the `state` law covers the supervisor's arena/raise cell,
`adopt`/`evict`/`raise_word` become ordinary `state` reads/writes — delete those.
End state: zero `= intrinsic` in `Supervisor.ck`; the floor is `Floor.ck`'s syscall
+ memory-op leaves + the one `tick` grain, and nothing else.

## Ordering & test policy

Step **0** lands first, alone. Step **1** (owner fork) gates Step **2**; Step
**3** depends on Step **2**; Step **4** depends on Step **2**'s node shape. Steps
**2-4** are the de-keywording spine and can land in sequence over three commits.
Step **5** depends on nothing in 2-4 (it is a lowering-side re-home) but is
sequenced after so the surface is settled first. Step **6** is strictly last (the
tag → direct-call lowering + the `state` fold; **no LC8 gate**).

As tests break: a test asserting the **old model** — a `SpawnSlot`/`ReceiveSlot`
node kind, `spawn` as a keyword token, a `SpawnExpr`, a `*_facts` name-probe — is
**deleted or rewritten to the settled model**, never kept alive. Corpus `*_run.rs`
gates that prove real runtime behavior (an actor spawns, a message dispatches, the
scheduler ticks and drains) are **updated** to the new surface and must still pass
end-to-end — the runtime semantics do not change; only the compiler's knowledge of
"actor" shrinks.

## Not yet covered *(open)*

- The `send` / serialize boundary (`send` lowering, MA3c-3) — the message-payload
  half; cross-references `plan_values_02.md` §4 (every value crosses by **one
  copy-and-rebase rule** — positions are relative to the region base, so a
  `String`'s bytes travel inline and there is no codec-vs-copy split). Orthogonal
  to this plan's machinery teardown.
- **The ring-fence memory calculation (§1a)** depends on `plan_values_02.md` §2's
  bounded value types (`String<N>` / `List<T,N>` give each `sizeof` its bound); it
  is **spec-only until that value-bound law lands**, and its open sub-problem is
  the tight `transient(H)` analysis over `while<N>` bodies.
- `ActorId<T>` / `Actor<T>` representation and the `Type::spawn` return shape per
  lifetime (`docs/actors.md:58-59`) — behaviour, not machinery.
- HTTP verb slots (`get`/`post`/…) as recognized names — the same §2 law applied
  to the verb set, once the verb-slot grammar lands (`http` is today's stand-in).