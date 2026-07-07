# prompt.md — handoff: uniform `<Actor>::spawn()` + Supervisor as a real actor

**Role:** ORCHESTRATOR for `plan_lowering_supervisor.md`. You validate + integrate;
sub-agents implement one slice each; you run gates + acceptance before landing; one
slice per commit to `wip`.

## 1. THE GOAL

Build **`<Actor>::spawn()` as a UNIFORM actor-instantiation mechanism**.
`Foo::spawn(args)` instantiates *any* declared actor — allocates its arena, its actor
id, installs its **one mailbox**, runs its `spawn` body under its supervisor lifecycle.

**`Supervisor` is itself a real `actor`.** `Supervisor::spawn()` is that same mechanism
applied to the **root** — the root's self-spawn (`spawned_root`, no parent, no scheduler
above it) is a *lifecycle detail of one instance*, NOT a special form.

**Mailboxes:** one mailbox per actor (a bounded FIFO ring). An actor's many `receive<T>`
functions are **dispatch arms over that single ring**, selected by the envelope
`(tag, payload)` — NOT one mailbox per message type. "Plural" is *across* actors (each
owns its ring), never per-`receive`; multiple rings inside one actor would break the
deterministic-FIFO scheduler lock.

**`Bootstrap.ck`** is the compiler-synthesized entry shim for an app whose entry is an
`actor Main` and has **no `fn main`** of its own. It supplies the `fn main`:

```
fn main() -> Unit {
    let supervisor = Supervisor::spawn()   // the FIRST bootstrapped actor
    supervisor.run(Main)                    // method call on the actor INSTANCE
}
```

**Topology:** `Bootstrap.ck` → `Supervisor` (root actor, spawned first) → every other
actor (e.g. `tests/corpus/helloWorld`), all through the one uniform `<Actor>::spawn()`.
Doorway to MA4 (`send`/`receive`).

**Target gate:** `Bootstrap.ck` runs → `Supervisor::spawn()` brings up the root first →
the Supervisor spawns `helloWorld` and it runs. A bare `Foo::spawn()` detached from the
Supervisor is NOT the gate.

**Discipline (last session diverged here — reverted):** follow the owner's explicit
direction; design + get sign-off before building anything non-trivial; take pushback the
first time; mark Claude-synthesis vs owner-decision. The corrected direction is
Supervisor-as-actor + uniform spawn — NOT the special-cased `spawn_root` singleton the
previous session built.

## 2. WHAT EXISTS — slice 1.0 front end (keep it)

`<Actor>::spawn()` parses + resolves + typechecks; lowering is deferred
(`LowerError::SpawnUnsupported`). This is the real front end, not the divergence.
- **Parse:** `<TypePath>::spawn(args)` → `SpawnExpr` CST → `ExprKind::Spawn { args }` HIR;
  reserved `Spawn` token after `::` (`ck_parser/src/expr.rs`). `spawn` = hard keyword,
  text-less parser KEPT.
- **Resolve:** `ck_resolve/src/lower/mod.rs` `lower_spawn`.
- **Typecheck:** `ck_types/src/actor_spawn.rs` `synth_actor_spawn` → `Ty::Actor(Declared(id))`;
  args vs spawn slot via `ck_types/src/spawn_sig.rs` `SpawnSigTable`. Non-actor target = E0738.
- **Lowering deferred:** `ck_lower/src/lower.rs`. Gate: `tests/corpus/spawn_pending` +
  `spawn_pending_run.rs`.

## 3. SALVAGE FROM `backup-diverged-1.1` (lift verbatim, don't rebuild)

Correct + direction-agnostic; reverted only for riding in the same commit as `spawn_root`:
- **`tests/corpus/stdlib/Bootstrap.ck`** — the source entry unit.
- **`Main` behavior special form** — `const Main: Int = 0` rewritten by the pass to
  `FuncAddr(<hoisted behavior>)`; `SupervisorFacts::with_bootstrap` / `bootstrap_func_addr`
  (`ck_lower/src/lower/supervisor_facts.rs`), rewrite in `payload_lower.rs` `lower_ref_expr`.
  NO ISA leaf.
- **`ck_driver/src/compile/bootstrap.rs`** `lower_bootstrap_entry` — locate + resolve +
  typecheck + lower `main`, arm `Main`.
- **`entry_body` deletion + routing** — `emit_freestanding_actor` compiles `Bootstrap.ck::main`.

**Rebuild ONLY the spawn mechanism:** replace the backup's `spawn_root` singleton +
`Supervisor::spawn_root()` with the uniform `<Actor>::spawn()` where `Supervisor` is a real
`actor` and Bootstrap calls `supervisor.run(Main)`.

## 4. MECHANISM TO SETTLE (vision decided; only wiring open — get sign-off before building)

1. **How spawn lowers to a running instance.** Generalize the single driver-hoisted app
   behavior (`compile/supervisor.rs` `emit_freestanding_actor` / `ck_actor_behavior` hoist /
   `Supervisor::run`): hoist the *target* actor's `spawn` body, take its `FuncAddr`, alloc
   arena + id + mailbox, run. NO new ISA leaf — fact-armed pass rewrites.
2. **How the Supervisor's intrinsics** (`dispatch`/`adopt`/`evict`/`raise_word` + `run`/
   `teardown`) live once `mod Supervisor` (`Supervisor.ck:58`) becomes an `actor`.
3. **How `supervisor.run(Main)` resolves** — method-call on an actor INSTANCE, a NEW path
   vs. today's `mod` free-function `run`.
4. **The root's distinguished bring-up** (`spawned_root`, no parent/scheduler) on the general
   spawn path.

## 5. LOCKS

- **`spawn`** = reserved hard keyword; token-kind parse; text-less parser KEPT.
- **`Supervisor` is a real `actor`**, spawned first via uniform spawn, no special-case
  (§4 Q2 = the intrinsics' internal wiring).
- **`Bootstrap.ck`** = synthesized entry shim for `actor Main` / no `fn main`; body
  `let supervisor = Supervisor::spawn(); supervisor.run(Main)` — instance method call.
  RETIRES the old qualified `Supervisor::run(Main, s)` (that was conditioned on `mod`).
- **One mailbox per actor; many `receive<T>`** = arms over the one ring.
- **NO new floor ISA leaf; prefer reducing.** Pinned **23** (`ck_driver/tests/floor_isa.rs`).
  `Main`/spawn add NO leaf (fact-armed rewrites: `ArenaFacts`/`SupervisorFacts`/`SchedulerFacts`).
- **`Meta.ck` = sole emitter** of lifecycle events; 5-event stream stays byte-shape-identical
  to `ck_driver/tests/goldens/*.meta` — NEVER re-bless.
- Synthesis-only typing; per-dispatch arena reset; cooperative FIFO scheduler; no-GC
  actor-local arenas; bounded-everything (`docs/decisions/decisions-scheduler-model.md`).
- Commit to `wip`; one slice per commit; footer
  `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`. Decisions land in
  canonical docs the same session. Do NOT touch `docs/ui/`.

## 6. GATES (run ALL every slice)

```
cd src/rust
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings   # 0
cargo test --workspace                                   # exit 0 is AUTHORITATIVE
```
- `test result: FAILED …` from `one_equals_two`/`strings_differ` are intentional soft-assert
  echoes, not cargo failures. Exit 0 = genuinely green.
- Key gates: `floor_isa` (23), `freestanding_actor_run`, `freestanding_actor_events_run`,
  `scheduler_tick_run`, `fs8_default_run`, `greeter_test_run`, `architecture`, `conformance`,
  `spawn_pending_run`. No pre-commit hook — YOU are the gate.

## 7. DON'T (without sign-off)

- Arena-backed timing bracket / `ProgramExecuted` — adds a record to the actor stream,
  breaks the shape-identical golden lock.
- Free-fn receiver-last method sugar (separate slice).

## 8. SOURCE OF TRUTH

`docs/bootstrap.md`, `plan_lowering_supervisor.md` (this goal), `plan.md` (order),
`docs/decisions/decisions-scheduler-model.md`, `docs/current-state.md`, `docs/stdlib.md`,
`MEMORY.md`. The doc wins on ordering.
