# Orchestrator handoff — CkLang actors

## Start here

**The work is on branch `actors`**, never on `master`.

```sh
cd /home/baudin/Projects/CkLang
git checkout actors
git worktree add .worktrees/actors-<task> -b actors-<task> actors
```

Work in that worktree, merge back `--no-ff`, delete the branch and the worktree.
Read `CLAUDE.md` (project + global) first; this file assumes it.

The spec is `reports/actors/report.html` — decision log **D1–D7**, task list
**T1–T16**, all owner decisions. **All sixteen are done.**

**That does not mean actors are finished.** The plan's scope was *who decides when
an actor runs*, and that is settled: the drive, the mailboxes, sizing, teardown
and crash reporting all hold. **How actors address each other does not** — there
is no reply channel, a send cycle does not compile, and union and generic message
types do not route. See "the messaging surface" below; that is the next subject.

## State

```
unset RUSTUP_TOOLCHAIN && ./scripts/test.sh     # exit 0
  cargo fmt --check                             clean
  cargo clippy --workspace --all-targets -- -D warnings    0 warnings
  cargo test --workspace                        1429 passed · 0 failed · 1 ignored
```

`tests/capability/` = **149 cells** (`CELL_COUNT` 149, asserted both directions).
`tests/corpus_test_run/` = 124 apps. `tests/corpus_parked/` = 2 (`route`,
`todo`), each with a reproduced reason in that directory's `README.md`.

**The toolchain is guarded; stop hand-checking it.** `scripts/lib/toolchain-guard.sh`
asks the compiler where its own sysroot is — a rustup-selected `rustc` reports a
path containing `/toolchains/`, a distro one reports `/usr`. That is a positive
proof rustup selected the compiler, and it is the same check
`ck_driver/tests/toolchain_pin.rs` applies to `$RUSTC`, so all three layers
enforce one contract. It replaced an inode comparison of `rustc` against `rustup`
that a stale `mise` shim walked straight through — both shims resolved to
`/usr/bin/mise`, the identity test passed, and both fell through to Arch's
`rustc`. **Ask the compiler about itself; never ask two launchers whether they
are related.** Still `unset RUSTUP_TOOLCHAIN` before cargo.

## The actor model, as it stands

**An actor is a runtime boundary. Nothing else.** State is a value passed to the
functions; there is no ambient cell. Inside the actor, functions are just
functions.

### The floor grew by exactly one leaf and will not grow again

```ck
fn tick(handler: Fn(Region, Int) -> Int, cell: Region, id: Int, interval: i64) -> TickHandle
```

- **Registers and returns immediately.** Not a loop. A second registration does
  not nest inside the first.
- The handler is **inlined at its registration site** — the compiler numbers
  registration SITES and emits a static tag → direct call. Never a stored
  function pointer.
- Captures ride as **ordinary arguments**. There is no closure.
- Exactly **one** recurrence exists, in the entry shell, emitted only when the
  program has tick sites. **Program exit is the last active row going away.**
- `SANCTIONED_OPCODES` holds exactly `tick`. A second opcode is an owner
  decision, not yours.

`Fn(T, U) -> R` is real type syntax. It may be *named* at a boundary and never
stored: a record field of fn type is refused at lowering, a call *through* a
fn-typed value is refused at codegen. Both pinned as cells.

**Teardown.** `Tick::stop(h)` writes 0 through the handle; `Tick::arm(h)` writes
1. The handle **is** the row's active-word address, which is why no second opcode
was needed. A function releases its own registration with `defer Tick::stop(h)`.
An actor's registration outlives the call that made it, so it keeps the handle in
`state` and releases it in `despawn` — **`defer` cannot serve there**, being
block-scoped, it would fire the instant `ActorSpawn::spawn(c)` returned.

**The rows live in ONE program-wide table**, 64 rows × 56 B + 16 B header =
**3600 B**, reported by `ckc sizes` as a program-level line — never inside an
actor's region, because an actor holds a *row*. A program with no tick site pays
nothing.

**The interval** is `const tickInterval: Int` in `project.ck` — nanoseconds,
optional, **default 1 ms**, floor 100_000 ns (**E0605**). Read from the *entry*
project only. Below ~500 µs a wall-clock assertion measures timer slack rather
than ticks, so do not lower the default.

### Mailboxes

One per receive fn, typed to one message, depth = **`concurrency N`** (default 4,
cap 1024). **`concurrency N` is the ring size: how many concurrent calls that
receiver allows. It means nothing else** — not a work limit, not a budget, not a
quantum.

A mailbox is a **`Slots` array, not a `Ring`** — the slot word IS the arrival
stamp and its **sign is the state** (`0` free, `s>0` filled, `s<0` running). The
slot is marked running for the duration of the handler and released after it
returns.

Selection is the **globally oldest stamp** across the actor's mailboxes (D5).

**The ONE mailbox crash condition:** all blocks in use and another call arrives —
`Slots::claim` raises. There is no other mailbox failure mode; do not invent one.

### The drive

Every actor with a receive set registers one tick in its generated `ck_start` and
drains **its own** mailboxes. Generated CkLang in `ck_load/src/desugar/drive.rs`:

```
ck_start  mmap → seat → install mailboxes → register → spawn → ck_arm
ck_beat   the handler, at the leaf's Fn(Region, Int) -> Int
ck_serve  is this instance still live?
ck_turn   DISARM → ck_drain → re-arm if the actor survived
```

`ck_arm` is the **last** statement of `ck_start`, so no tick fires before the
user's `spawn` body completes. Reentrancy is guarded **by construction**: while a
handler runs its row is disarmed, so the recurrence cannot pick it. A
self-stopping handler leaves it disarmed, which *is* the teardown.

### The drain services what is RESIDENT (T14)

**A drain services the messages resident when the tick begins. A message sent
during a drain lands in a slot and is serviced on the NEXT tick.**

The loop reads the resident count once and steps exactly that. `Σ concurrency N`
is the loop's static bound **as the ring's capacity** — the ring cannot hold more
than the ring, so the bound **provably cannot be reached** and the drain can
never raise.

This is what makes a tick calculable: `resident × worst handler`, with
`resident ≤ Σ concurrency N`, a number the program already declared and
`ckc sizes` already reports.

**Liveness is why the loop is not purely counted.** A handler may lawfully
`stop()` its own actor and `stop` munmaps the region, so the generated `ck_more`
asks `Supervisor::peek_base` **before** it asks the count.

A CkLang program cannot otherwise observe this rule — order, count and exit code
are identical either way — so the discriminating cell
(`actor_drain_defers_a_self_send_to_the_next_tick`) reads `Time::now()` at the
first and last arrival and raises unless a tick period elapsed.

### A raise escaping a handler is reported

An untrapped raise in a `receive` handler reports on stderr and exits **101** —
byte-for-byte the shape a raise escaping `fn main` produces.

The check lives where control returns to the **emitted shell**
(`ck_codegen::tick_drive`), running the same `raise::emit_crash_check` the entry
wrapper runs. **It cannot live in `drive.rs`'s generated CkLang**: `ck_turn`'s
statements after `ck_drain(…)` are inside the unwind and do not run — the same
fact as the skipped re-arm.

### Purity tiers — every `receive` is classified (T15)

`ckc sizes` reports a tier on each mailbox line:

```
receive<Bump> x 4 slots of 8 B · mutating
receive<Peek> x 4 slots of 8 B · reading
receive<Free> x 4 slots of 8 B · pure
```

One CST walk per body yields three facts, each closed to its fixpoint over the
helper call graph by `close_over_calls`: `takes_c` (reads a binding / `self` /
`stop` / a send / a child start), `mutates` (a `WithMutExpr` rooted at a binding
or `self`, **or** `stop()`), `effectful` (wrote an `EffectClause`).

Tier, in D6's order: **pure** if no touch AND not effectful; else **mutating** if
it writes; else **reading**.

- **`stop()` is mutating** — it deregisters the instance and munmaps the region
  the state *is*. A `send` or child start only reads `c.sup`, so those are
  reading.
- **The effect row is closed over the call graph, not read off the handler's own
  row.** `docs/effect-rows.md`: a row names only DIRECT effects, so a handler
  reaching `Log` through a helper legally writes none. Reading the own row alone
  would call such a handler pure.
- **The tier is METADATA.** No generated signature changed; a `receive` keeps
  `c: T` because `ck_dispatch` calls it with the record — that IS the ABI
  (`pure_receive_handler_still_takes_the_receiver`).

### An `impl` method is a function — its body is checked (2026-08-12)

`ckc check` used to report **clean** on an ill-typed `impl` method body while the
identical body as a top-level `fn` reported E0722. Three passes each re-derived
which functions a module declares and each one's `FnId`; two lacked the
`DeclHead::Impl` arm, and every fallthrough is `_ => continue`, so forgetting the
case removed a check and **nothing observed it**.

**`ck_resolve::module_fns` is now the single enumeration** — top-level, `test fn`
inner fn, `impl` method — flat and already paired with its `FnId`. No consumer
matches on `DeclHead` any more. Six functions deleted.

**A generic record could not be constructed at its own type — anywhere.**
`construct::synth_record` typed EVERY record literal as `Ty::nominal(id, [])`,
and `assignable` is invariant on type arguments, so
`fn f() -> Box<Thing> = Box { id: 1 }` was E0722 in a plain top-level fn and the
turbofish changed nothing. It survived because the stdlib declares exactly ONE
generic record (`ActorRef<T>`, phantom in `T`), so only compiler-generated impl
bodies exercised it — and those were the bodies not being checked. **Two holes
hiding each other.**

A record literal is now pinned by its head path's turbofish, lifted through the
SAME `lift_generic_args` the type-position spelling takes; unpinned → E0706,
wrong arity → E0708. `R::<T> { … }` already parsed — no new surface. The desugar
emits `Actor::ActorRef::<Name> { id: ckid }`. Locked in
`docs/impl/type-system/TY6-construction-and-projection.md`.

**377 real diagnostics** were sitting in unchecked stdlib impl bodies — genuine
violations of the 2026-07-02 "arguments never pin" lock, which the stdlib
predates. Fixed at the SOURCE, not by weakening the lock.

## What remains

### The messaging surface — the next subject

**The runtime substrate is done. How actors address each other is not.** These
were filed as ONE subject — "the send rewrite runs per page, before the loader
has the whole-program receive set". **Probed 2026-08-12: only item 1 is that.**
Each is machine-checked; read the cell, not this list.

1. **Routing is keyed to the SPELLING while the send fn lives with the
   RECEIVER.** `h.send(Mod::Msg { … })` → `Mod::ck_send_Msg`, module = the
   payload head's first segment (`desugar/rewrite.rs` `send_payload_head`), and
   that fn exists only in a page declaring an actor that receives it. Hoist the
   message types to a neutral page and routing cannot resolve — E0301 x2. The
   loader DOES hold the whole-program receive set (`loader::finish` →
   `check_unhandled_sends`), but only after `Ctx::ingest` has already desugared
   and re-parsed every page, so honouring it means resolving the send target
   after discovery. Owner decision. Cell: `actor_shared_protocol_page`.
2. **There is no reply channel.** `sender` has no desugar target — E0307, in the
   compiler's own words. `todo` is parked on this. Cell:
   `sender_reply_in_receive`.
3. **A mutual send cycle is NOT fixed by (1).** The module edge is carried by
   the payload LITERAL, not by the generated call: with every `send` deleted,
   `Ponger::Pong { … }` on Pinger's page still raises E0601, while the peer
   `ActorRef<Peer::Peer>` fields alone check clean. Post-discovery routing would
   leave this exactly as it is; the escape is the neutral page in (1). Cells:
   `actor_mutual_send_cycle`, `actor_peer_message_literal_makes_the_cycle`.
4. **A union message type is refused by the SLOT, not by routing.** Delete the
   sends from `send_union_variant_payload` and `receive<Cmd>` still fails —
   E0307 x2 (no calculable value layout to copy into a block) + E0728 (no
   `Receive` row to select on a union). One `receive` per VARIANT is the working
   spelling (`counter_inc`). Cells: `send_union_variant_payload`,
   `receive_union_message_type`.
5. **A generic message type — FIXED.** `msg_ident`
   (`ck_load/src/desugar/msg_name.rs`) spells the generated symbol as an
   identifier, so `receive<List<Item, 4>>` emits `ck_send_List_Item_4` and the
   page parses and type-checks. It stops at codegen now (Cranelift verifier
   errors) — a generic INSIDE a message record runs fine; only naming one as the
   slot key does not. Cell: `receive_generic_message_type`
   (`typecheck: E0022` → `codegen: Backend`).

### The dispatch half of D6 — downstream of `await`

The tiers are computed and reported; **nothing dispatches on them yet.** Two
calls overlapping on one thread requires `await`, which does not exist.
`concurrency(R)` already declares how many concurrent calls a receiver allows and
already reserves `concurrency(R) × block_size(R)` for them — the blocks exist,
the suspension point does not. **Threads are not the answer**: they would import
the nondeterminism "no blocking, no waiting" refuses. The report names the
dependency itself — the receiver analysis is "load-bearing at T15, and at
whatever slice introduces `await`".

**One judgement awaiting ratification.** A handler that touches no state but
reaches an effect satisfies none of D6's three definitions — not pure (output is
observable), not a writer, reads nothing. It is currently classified **reading**,
as the residue of the ordered test. Inert today (the tier is report-only); it
becomes consequential when `await` lands.

### Owed, not blocking

- **Codegen refuses the explicit `return` statement** (`codegen: Unsupported`),
  and `ckc check` calls such a program clean. Cell: `explicit_return_statement`.
  It is why `tests/corpus/calc`, written on the `docs/errors.md` boundary
  pattern, lives in the resolution-only corpus.
- **A `spawn`-body local named `c` collides with the generated receiver** — now
  refused at the TYPE stage, `E0718` "no field `sup` on type `ActorRef<Sink>`",
  naming the field and the shadowing binder's own line (it used to reach
  lowering as `UnknownField`, citing a construct the source does not contain).
  Cell: `spawn_binder_named_c_shadows_the_receiver`.
- **A never-stopping actor runs forever** — correct for a server, gated only by a
  timeout probe.
- **`ckc sizes`' call-stack region is hardcoded 0** (pre-existing).
- **Stdlib *body* resolution is not run on the app path** — the one stage not
  computed for non-app files (92 ms → 237 ms if added).
  `tests/stdlib_type_clean.rs` covers the corpus stdlib.
- **A redundant `E0301` rides alongside `E0736`**, and the generated trait
  *declaration* drops a helper's `effect` clause while the impl keeps it. Both
  benign today.
- **`route` and `todo` stay parked.** `route` needs `String::from_chars`, and
  behind it list patterns must LOWER (`UnsupportedMatch`). `todo` needs `sender`.
  Reasons and cells are in `tests/corpus_parked/README.md`.

## Laws that cost real time — do not re-derive them

1. **`concurrency N` is ring size.** Nothing else. A slice that treats it as a
   work limit was built and rejected.
2. **`while<K>` RAISES on overrun** (`ck_lower::lower::loop_lower` —
   `Bounds::exceeded` → `IterationBound::Exceeded`). It does not stop and defer.
   A bound is only safe when it provably cannot be reached.
3. **`defer` is BLOCK-scoped**, running at the enclosing block's normal exit in
   reverse order. Not lifetime-scoped.
4. **Generated code must obey the language.** CkLang refuses unparenthesised
   same-precedence chaining (E0146); a `join(" + ")` in the desugar once capped
   actors at two receive fns. Use `sum_fold`.
5. **Codegen sees the whole program; the desugar does not.** `desugar_actors`
   runs per file during module discovery and cannot number actor KINDS. Codegen
   links one object and numbers registration SITES. Never fake a whole-program
   fact with a page-local text scan — banned by arch rule **R10**.
6. **"The type doesn't exist" usually means "the spelling doesn't exist."** Look
   in the type model before declaring a design gap.
7. **When something is missing, write CkLang.** A compound intrinsic, a codegen
   arm keyed on a stdlib name, a driver-settled fact table, or a
   `resolve(…) == "Name"` probe is the failure mode this project refuses.
8. **Do not invent language surface to unblock yourself.** If the fix needs new
   syntax, **stop and ask**.

## Method

- **One worktree per slice, off `actors`**, merged `--no-ff`, branch and worktree
  deleted on merge.
- **Two building agents maximum.** `jobs = 12` is pinned; the owner shares the
  machine. Never generate synthetic load.
- **Probe before you assert.** A claim about what the compiler does is worth
  nothing without the program that produced it. Confirm the probe compiled the
  thing you changed.
- **Verify the subtraction personally.** Grep the KILL-list; never trust a
  self-report. Watch for a lone threshold constant changing in an otherwise clean
  diff — that is a gate being widened. Split the file instead.
- **Always add capability cells.** They are the documentation the next agent
  reads instead of guessing, and `CELL_COUNT` is asserted from both sides, so
  adding cells forces the number in the same commit.
- **The matrix outranks prose.** Where a `trap.md`, a doc, or this file disagrees
  with a cell, the cell is right — it reconciles against the compiler on every
  `cargo test` and the prose does not.

## Gates before landing anything

```
unset RUSTUP_TOOLCHAIN
./scripts/test.sh          # fmt + clippy -D warnings + cargo test --workspace
```

Baseline to beat: **1429 passed · 0 failed · 1 ignored, 0 clippy warnings**,
`CELL_COUNT` 149. **No LoC cap raised** — split the module. Report exact counts.

Capture the script's exit code directly; do not pipe it through `tail`, and do
not end the chain with a command whose own exit code masks it.

Known flakes under full-suite parallelism, both passing in isolation:
`ck_driver::actor_behavior_run::interface_spawn_body_dispatches_and_prints` and
`ck_driver::ml_tictactoe_run::scripted_game_…`. Both show as **empty stdout** — a
container timing artifact. If only those fail, re-run them alone and say so.

**UNRESOLVED — the capability harness SIGSEGV'd once (2026-08-12, at `24e8a621`).**

```
process didn't exit successfully: capability-<hash> --quiet
  (signal: 11, SIGSEGV: invalid memory reference)
```

Seen once under full-suite parallelism; the same binary passed in isolation
(`cargo test -p ck_driver --test capability`, 1 passed, 17.5 s) and the full
suite passed clean on immediate re-run. **Not reproduced, cause unknown, do not
assume it is benign.**

This is NOT the same class as the two flakes above. Those produce empty stdout;
this crashes the harness PROCESS, which compiles every cell **in-process** before
running it — so it is either the compiler faulting on some cell under memory
pressure, or something unsound in the harness under concurrency. A plausible
first hypothesis worth testing is stack exhaustion: the harness runs on a test
thread (2 MB default, versus 8 MB for main), the compiler recurses over cell
source, and the matrix is now 145 cells. `RUST_MIN_STACK` would settle that in
one run.

Ruled out already: the toolchain. `rustc` resolved to `~/.cargo/bin/rustc` with
sysroot `~/.rustup/toolchains/1.97.1-…`, which is the guard's own criterion — this
is not the historical Arch-rustc fault returning. Also note the four gates before
it (1410 / 1412 / 1413 / 1425 passed) were clean, so it first appeared after the
send-symbol merge — one data point, not a diagnosis.

**If you see it again, capture the core and say so; it is the highest-value
unexplained fault in the tree.**
