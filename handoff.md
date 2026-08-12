# Handoff — CkLang actors

## Start here

**The work is on `wip_v2`**, never on `master`. The `actors` branch is merged and
deleted.

```sh
cd /home/baudin/Projects/CkLang
git worktree add .worktrees/<task> -b <task> wip_v2
```

Work in that worktree, merge back `--no-ff`, delete the branch and worktree.
Read `CLAUDE.md` (project + global) first; this file assumes it.

The spec is `reports/actors/report.html` — **T1–T16 all done**. That closed the
plan's scope (*who decides when an actor runs*), not actors.

## State

```
unset RUSTUP_TOOLCHAIN && ./scripts/test.sh     # exit 0
  cargo fmt --check                             clean
  cargo clippy --workspace --all-targets -- -D warnings    0 warnings
  cargo test --workspace                        1429 passed · 0 failed · 1 ignored
```

`tests/capability/` = **149 cells** (`CELL_COUNT` 149, asserted both directions).
`tests/corpus_test_run/` = 124 apps. `tests/corpus_parked/` = 2 (`route`,
`todo`), reasons in that directory's `README.md`.

The toolchain guard proves rustup selected the compiler by asking it for its own
sysroot (`/toolchains/…` vs `/usr`). Just `unset RUSTUP_TOOLCHAIN`; do not
hand-check versions.

---

# What is missing

**Actors run.** 124 corpus apps compile and execute. What does not work is how
actors *address each other*: messaging is **tree-shaped with page-local message
types**. Every item below is a capability cell — read the cell, not this list.

## 1 · No reply channel — the biggest gap

`sender` has no desugar target (**E0307**, the compiler's own words). Request/reply
is unavailable, which is the pattern most actor code reaches for first. `todo` is
parked on it.

Likely needs the message block to carry the sender's identity — a change to what a
block *contains*, so an **owner decision** about the memory model, not a
rewrite-pass repair. Cell: `sender_reply_in_receive`.

## 2 · No shared protocol page

Routing is keyed to the **spelling** while the send fn lives with the **receiver**:
`h.send(Mod::Msg { … })` → `Mod::ck_send_Msg`, module = the payload head's first
segment (`desugar/rewrite.rs` `send_payload_head`), and that fn is generated only
into a page declaring an actor that receives it. Hoist message types to a neutral
page and routing cannot resolve — **E0301** ×2.

The loader *does* hold the whole-program receive set (`loader::finish` →
`check_unhandled_sends`), but only after `Ctx::ingest` has desugared and re-parsed
every page. Honouring it means resolving the send target **after discovery** — a
loader re-architecture, and an **owner decision**. Cell:
`actor_shared_protocol_page`.

## 3 · No peer cycle — and (2) will not fix it

The module edge is the payload **literal**, not the generated call. With every
`send` deleted, `Ponger::Pong { … }` on Pinger's page still raises **E0601**, while
the peer's `ActorRef<Peer::Peer>` fields alone check clean. **A cross-module record
literal is the module edge.** Post-discovery routing leaves this exactly as it is;
the escape is the neutral page in (2). Cells: `actor_mutual_send_cycle`,
`actor_peer_message_literal_makes_the_cycle`.

## 4 · No union message type — refused by the slot, not by routing

Delete the sends and `receive<Cmd>` still fails: **E0307** ×2 (no calculable value
layout to copy into a block) + **E0728** (no `Receive` row to select on a union).
One `receive` per variant is the working spelling (`counter_inc`). Cells:
`send_union_variant_payload`, `receive_union_message_type`.

## 5 · Generic message types stop at codegen

The name defect is fixed — `receive<List<Item, 4>>` emits `ck_send_List_Item_4` and
type-checks. It now hits Cranelift verifier errors. A generic *inside* a message
record runs fine; only naming one as the **slot key** does not. Cell:
`receive_generic_message_type` (`codegen: Backend`).

## 6 · Purity tiers are computed but nothing dispatches on them

Two calls overlapping on one thread needs **`await`**, which does not exist.
`concurrency(R)` already declares how many concurrent calls a receiver allows and
already reserves their blocks — **the blocks exist, the suspension point does
not.** Threads are not the answer; they import the nondeterminism "no blocking, no
waiting" refuses.

*Awaiting ratification:* a handler touching no state but reaching an effect fits
none of D6's three definitions. Classified **reading**, as the residue. Inert
today.

## Smaller, owed

- **Codegen refuses the explicit `return` statement**; `ckc check` calls such a
  program clean. Cell: `explicit_return_statement`.
- **`ckc sizes`' call-stack region is hardcoded 0.**
- **Stdlib *body* resolution is not run on the app path** (92 ms → 237 ms if
  added). `tests/stdlib_type_clean.rs` covers the corpus stdlib.
- **A redundant `E0301` rides alongside `E0736`**, and the generated trait
  *declaration* drops a helper's `effect` clause while the impl keeps it.
- **`route`** needs `String::from_chars`, and behind it list patterns must LOWER.

## UNRESOLVED — the capability harness SIGSEGV'd once

```
capability-<hash> --quiet   (signal: 11, SIGSEGV: invalid memory reference)
```

Once, under full-suite parallelism (2026-08-12). Passed in isolation and on
immediate re-run. **Not reproduced, cause unknown, do not assume it is benign.**

Not the same class as the two known flakes — those give empty stdout from a
container timing artifact; this crashes the harness **process**, which compiles
every cell in-process. Cheapest hypothesis: stack exhaustion on a 2 MB test thread
— one `RUST_MIN_STACK` run would settle it. Toolchain already ruled out.

**If it recurs, capture the core and say so.**

---

# The actor model, as it stands

**An actor is a runtime boundary. Nothing else.** State is a value passed to the
functions; there is no ambient cell. Inside the actor, functions are just
functions.

### The floor grew by exactly one leaf and will not grow again

```ck
fn tick(handler: Fn(Region, Int) -> Int, cell: Region, id: Int, interval: i64) -> TickHandle
```

Registers and returns immediately — not a loop. The handler is **inlined at its
registration site** (the compiler numbers registration SITES and emits a static
tag → direct call); captures ride as ordinary arguments, so there is no closure.
Exactly **one** recurrence exists, in the entry shell. **Program exit is the last
active row going away.** `SANCTIONED_OPCODES` holds exactly `tick`.

The rows live in **one program-wide table**, 64 rows × 56 B + 16 B header =
**3600 B**, reported by `ckc sizes` as a program-level line — an actor holds a
*row*. A program with no tick site pays nothing.

**Teardown.** `Tick::stop(h)` writes 0 through the handle, `Tick::arm(h)` writes 1
— the handle **is** the row's active-word address. A function releases its own
registration with `defer`; an **actor** keeps the handle in `state` and releases it
in `despawn`, because `defer` is block-scoped and would fire the instant
`ActorSpawn::spawn(c)` returned.

**The interval** is `const tickInterval: Int` in `project.ck` — nanoseconds,
default **1 ms**, floor 100_000 ns (**E0605**). Below ~500 µs a wall-clock
assertion measures timer slack, not ticks.

### Mailboxes

One per receive fn, depth = **`concurrency N`** — **the ring size: how many
concurrent calls that receiver allows. It means nothing else.**

A `Slots` array, not a `Ring`: the slot word IS the arrival stamp and its **sign is
the state** (`0` free, `s>0` filled, `s<0` running). Marked running for the
handler's duration, released after. Selection is the **globally oldest stamp**
across the actor's mailboxes.

**The ONE mailbox crash condition:** all blocks in use and another call arrives
(`Slots::claim`). There is no other; do not invent one.

### The drive

Every actor with a receive set registers one tick in its generated `ck_start` and
drains **its own** mailboxes (`ck_load/src/desugar/drive.rs`):

```
ck_start  mmap → seat → install mailboxes → register → spawn → ck_arm
ck_beat   the handler, at the leaf's Fn(Region, Int) -> Int
ck_serve  is this instance still live?
ck_turn   DISARM → ck_drain → re-arm if the actor survived
```

`ck_arm` is the **last** statement of `ck_start`, so no tick fires before `spawn`
completes. Reentrancy is guarded **by construction**: while a handler runs its row
is disarmed. A self-stopping handler leaves it disarmed, which *is* the teardown.

**A drain services the messages RESIDENT when the tick begins.** A send made
during a drain waits for the next tick. The loop reads the resident count once and
steps exactly that, so `Σ concurrency N` is the ring's **capacity** and the bound
**provably cannot be reached** — the drain can never raise. A tick is therefore
`resident × worst handler`.

`ck_more` asks `Supervisor::peek_base` **before** the count, because a handler may
lawfully `stop()` its own actor and `stop` munmaps the region.

### Raises are loud

An untrapped raise escaping a handler reports on stderr and exits **101** —
byte-for-byte a raise escaping `fn main`. The check lives where control returns to
the **emitted shell** (`ck_codegen::tick_drive`); it cannot live in `drive.rs`'s
generated CkLang, because `ck_turn`'s statements after `ck_drain(…)` are inside the
unwind.

### Purity tiers

`ckc sizes` reports a tier per mailbox: `receive<Peek> x 4 slots of 8 B · reading`.

One CST walk per body yields `takes_c`, `mutates` (a `WithMutExpr` rooted at a
binding or `self`, or `stop()`), `effectful` — each closed over the helper call
graph. **Pure** if no touch AND not effectful; else **mutating** if it writes; else
**reading**.

`stop()` is mutating (it munmaps the region the state *is*). The effect row is
closed over the call graph, not read off the handler's own row — a row names only
DIRECT effects. The tier is **metadata**: a `receive` keeps `c: T`, which IS the
dispatch ABI.

### The compiler now checks impl bodies

An ill-typed `impl` method body used to compile clean. Three passes each re-derived
the module's function list and two lacked the `Impl` arm, with `_ => continue`
fallthroughs. **`ck_resolve::module_fns` is the single enumeration.**

**A generic record could not be constructed at its own type — anywhere.** Every
record literal typed as `Ty::nominal(id, [])` against an invariant `assignable`. It
survived because the stdlib declares exactly one generic record (`ActorRef<T>`), so
only unchecked impl bodies used it. A literal is now pinned by its head path's
turbofish through the same `lift_generic_args` the type-position spelling takes;
unpinned → E0706, wrong arity → E0708.

---

# Laws that cost real time — do not re-derive them

1. **`concurrency N` is ring size.** A slice treating it as a work limit was built
   and rejected.
2. **`while<K>` RAISES on overrun** — it does not stop and defer. A bound is only
   safe when it provably cannot be reached.
3. **`defer` is BLOCK-scoped**, running at the enclosing block's normal exit.
4. **Generated code must obey the language.** E0146 (unparenthesised
   same-precedence chaining) once capped actors at two receive fns. Use `sum_fold`.
5. **Codegen sees the whole program; the desugar does not.** Never fake a
   whole-program fact with a page-local text scan — banned by arch rule **R10**.
6. **"The type doesn't exist" usually means "the spelling doesn't exist."**
7. **When something is missing, write CkLang** — never a compound intrinsic, a
   codegen arm keyed on a stdlib name, a driver-settled fact table, or a
   `resolve(…) == "Name"` probe.
8. **Do not invent language surface to unblock yourself.** Stop and ask.

# Method

- **One worktree per slice**, merged `--no-ff`, branch and worktree deleted.
- **Two building agents maximum.** `jobs = 12` is pinned; never generate synthetic
  load.
- **Probe before you assert.** Three confident claims died to six-line programs in
  one day. Confirm the probe compiled the thing you changed.
- **Verify the subtraction personally.** Grep the KILL-list. A lone threshold
  constant moving in an otherwise clean diff is a gate being widened.
- **Always add capability cells.** `CELL_COUNT` is asserted from both sides.
- **The matrix outranks prose.** Where a doc, a `trap.md`, or this file disagrees
  with a cell, the cell is right.

# Gates before landing anything

```
unset RUSTUP_TOOLCHAIN
./scripts/test.sh          # fmt + clippy -D warnings + cargo test --workspace
```

Baseline: **1429 passed · 0 failed · 1 ignored, 0 clippy warnings**, `CELL_COUNT`
149. **No LoC cap raised** — split the module. Report exact counts.

Capture the script's exit code directly; do not pipe it through `tail`, and do not
end the chain with a command whose own exit code masks it.

Known flakes under full-suite parallelism, both passing in isolation and both
showing as empty stdout: `interface_spawn_body_dispatches_and_prints` and
`ml_tictactoe_run::scripted_game_…`.
