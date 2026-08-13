# CkLang — current state (updated 2026-07-05, MA3c-2b)

> **THIS PAGE IS NOT THE CURRENT STATE (marked 2026-08-12).** Despite its name
> it is a **dated log**, frozen at 2026-07-05 / MA3c-2b, and its headline
> describes an architecture that has since been deleted: the kernel cycle
> (`Scheduler::cycle`) and `Scheduler.ck` went at `4f918d37`, and the
> 2026-07-10 floor ruling made that permanent — *"there is no scheduler cycle /
> loop-head."* Decisions D4/D7 replaced it with a **per-actor** tick.
>
> **Where the current state actually lives:**
>
> | question | authority |
> |---|---|
> | what the compiler does with a construct today | `tests/capability/` — machine-checked, reconciled every `cargo test` |
> | what runs end to end | `tests/corpus_test_run/` · `tests/corpus/` + each app's `trap.md` ratchet |
> | what is still missing | `handoff.md` |
> | the scheduler/execution ledger | [decisions-scheduler-model.md](decisions/decisions-scheduler-model.md) |
> | the architectural rules | `src/rust/crates/ck_driver/tests/architecture/` |
>
> Kept, unedited below, as the record of the MA-era design and the reasoning
> that produced it. **Do not cite it for present-tense behaviour.**

> **WHERE WE ARE (2026-07-05).** The scheduler RUNS: a CkLang actor driven
> by `Clock::tick` messages, dispatched by the kernel cycle
> (`Scheduler::cycle` — the sanctioned floor form, ISA now **23**), parked in
> `nanosleep` between ticks, per-dispatch arena reset live. Landed this
> session (plan.md row 14c / MA3): **MA3c-0** (Clock catch-up = coalesce +
> re-anchor) · **MA3c-1** (receive-slot lowering — hoisted handlers +
> tag→handler table, E0737) · **MA3c-2a** (actor `state` at the arena base,
> `with mut` the sole state mutation) · **MA3c-2b** (the KERNEL + Scheduler
> actor — `corpus/scheduler_tick` runs end to end). Off-ladder: `corpus/primes`
> (sieve to 1M, ~4.8 ms/pass) + the `ckc run` exec-timed line for `fn main`.
> **NEXT: MA3c-3** — `send` lowering (`target.send(msg)` → `Mailbox::enqueue2`
> with statically-stamped tags; `send_pending` graduates), which CLOSES row
> 14c; then the **MA4 phase boundary** (spawn surface + serialize codec; gate
> = `corpus/counter`).
>
> **BRANCH:** all MA3c work + the two off-ladder slices are on branch **`wip`**;
> **`master` is frozen at the root `5a2806c`** (owner-requested safe base,
> 2026-07-05). Detail records for every slice above are in the §"since FS8"
> narrative below; the ordering authority is `plan.md` row 14c.

---

Handoff after **FS8 — the `ck_rt` deletion**. As of today, *everything that
runs is CkLang*: the Rust `ck_rt` runtime crate, `libck_rt.a`, and
`tests/corpus/stdlib_old/` are **deleted**; every binary — `fn main`, actor,
`ckc test` — links `-nostdlib -static` against the hand-asm `ck_start.o` only
(ONE link mode), and the runtime floor (arena, supervisor, meta emit, test
floor) is lowered CkLang from `tests/corpus/stdlib` (now the compiled-in
default):

```
ckc run tests/corpus/helloWorld
# → hello, world          (a 10 000-byte freestanding static ELF:
#                          empty NEEDED, nm -u empty, no libc/std/ck_rt)
```

No tree-walker, no interpreter, no Rust runtime. Source → typed HIR → Floor IR
→ Cranelift → freestanding static ELF → long-lived Alpine container → stdout +
a meta-event stream written by the lowered CkLang `Meta.ck`. This document is
the map for writing **larger** applications next.

**Phase 2 Definition of Done — MET (slice E5, 2026-07-01).** The greeter's
`test fn greet_uses_the_name` now passes under `ckc test tests/corpus/greeter`:

```
ckc test tests/corpus/greeter
# → test greet_uses_the_name ... ok   (exit 0)
```

`greet("Vincent")` calls `Log::info("Hi, " + name)`, which dispatches to the
stdlib `Log` effect's bundled `test { }` mock `fn info(msg)` (the effect-call
argument threaded into `msg`), appending a `LogLine { level: Info, message: "Hi,
Vincent" }` record to the mock's owned `List<LogLine>`; the test reads both
record fields back off the region list (`l.entries[0].message` /
`.level`) and both `Assert::equal`s reconcile as passed on the meta stream. This
closes the effect-mock cascade (E2–E5) end-to-end on the real greeter corpus app
— gated by `ck_driver/tests/greeter_test_run.rs`.

---

## 1. How to build, run, clean

| | |
|---|---|
| **Install the compiler** | `./scripts/deploy.sh` (release; `debug` arg for fast iteration). Installs `ckc` to `~/.local/bin` (a thin launcher) + the real binary and the freestanding crt `ck_start.o` to `~/.local/libexec` (no staticlib — `libck_rt.a` died at FS8). Distinct from the unrelated `ck` menu — never clobbered. |
| **Run a program** | `ckc run <file.ck \| project-dir>`. A directory loads the project closure (app + injected stdlib). Stdlib default = repo `tests/corpus/stdlib` — the live CkLang stdlib, THE stdlib since FS8; override with `--stdlib <path>` or `$CK_STDLIB`. |
| **Front-end only** | `ckc check <path>` — diagnostics for one file (no run). |
| **Tear down** | `./scripts/clean.sh` (removes `ckc` containers + `/tmp/ck-work/*`; `--build` also `cargo clean`). |
| **Tests / gates** | from `src/rust`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, `cargo build --workspace`. All four are green. Container fixtures need Docker. |

### Where artifacts live
- **Compiler:** `src/rust/target/{debug,release}/ckc` + `ck_start.o` (assembled by `ck_driver`'s build.rs). Deployed: `~/.local/libexec/ckc` + `ck_start.o`, launcher `~/.local/bin/ckc`.
- **Compiled programs:** `/tmp/ck-work/<container>/` (host) ↔ `/work/` (container, bind-mounted). Per run: `<App>` (a ~5–15 **KB** freestanding static ELF), `<App>.o` (Cranelift object), `meta.stream`. The binary persists; re-run with `docker exec <container> /work/<App>`.

---

## 2. The pipeline (and which crate owns each stage)

```
.ck source
  │  ck_lex / ck_parser / ck_syntax        lex → parse → CST
  │  ck_load                               discover + pair files, inject stdlib (closure)
  │  ck_resolve                            name resolution, effect table (N2),
  │                                        provider table (C2), intrinsic registry
  │  ck_types                              type checker (TY1–TY8)  — NOT run by `ckc run` yet
  ▼
owned typed HIR (ck_hir)                   the semantic reference
  │  ck_lower::lower_body                  the desugaring PASS (LC2–LC4): literal folding,
  │                                        scalar-op selection, block flattening,
  │                                        match → decision tree, records/destructure/
  │                                        `with` → frame primitives (layout law in
  │                                        ck_lower::layout), lists → Alloc + strided
  │                                        Stores, index → Offset + Load, String `+` →
  │                                        Alloc + byte-copy loops
  ▼
Floor IR (ck_lower::floor_ir)              since LC2 NOT a near-identity rename: a
  │                                        block-based body (params/stmts/terminator)
  │                                        with a primitive scalar tier (Const, ScalarOp,
  │                                        Call, Branch/Jump/Return/Trap), the LC3
  │                                        memory tier (FrameAlloc/Load/Store/Offset),
  │                                        and the LC4 arena/String tier (Alloc,
  │                                        StrValue, back-edged copy loops); the
  │                                        transitional nodes that remain are the
  │                                        mock-region residue (retires LC5/mock typing)
  │  ck_codegen                     F2 — Floor IR → Cranelift → object (mechanical
  │                                 CFG walk; per-feature modules only for the
  │                                 transitional tier)
  ▼
object  →  ck_driver::link (cc -nostdlib -static -no-pie + ck_start.o)
  │  ck_driver::container / run            F3 — drop in /work, docker exec
  ▼
runs in the `ckc` Alpine container — a freestanding static ELF
  │  the CkLang floor (lowered from tests/corpus/stdlib): Arena.ck,
  │  Supervisor.ck (lifecycle), Meta.ck (event framing), Test.ck/Assert.ck
  ▼
stdout  +  /work/meta.stream (length-prefixed MetaEvents, written by Meta.ck,
           read back host-side by ck_wire's codec)
```

The **floor is CkLang** (FS8): the Rust `ck_rt` crate is deleted; the only
native crossings a program touches are the hand-asm `ck_syscall` trampoline
(`crt/ck_start.s`, ~9 instructions) and the single-Cranelift-op machine leaves
(`Memory::load/store/...`). Host-side, the tiny `ck_wire` crate holds the
`MetaEvent` model + wire codec the driver READS the stream back with — Rust
compiles and observes; CkLang runs.

---

## 3. What the executor supports TODAY (read this before writing apps)

`ckc run` executes a **deliberately narrow vertical** — we beelined to
`hello, world` and skipped the general "pure behavior" slices. What actually
runs:

**Entry forms**
- `actor Main { spawn() -> Unit { <body> } test {} }` — boots supervisor, spawns
  Main, runs the spawn body, despawns; lifecycle on the meta stream. The actor
  runs with a real **per-actor arena** for its lifetime; at despawn the floor
  emits `ArenaHighWater { actor, bytes }` (the measured peak) and
  `ArenaReclaimed { actor }` (wholesale reclaim) after `ActorDespawned` — so an
  actor run is a five-event stream (three lifecycle + two arena).
- `fn main() -> Unit { <body> }` — runs the body, exits 0.
- `fn main() -> Int { <int-literal arithmetic> }` — exits with that value (F2).
- **`ckc test <dir>`** (slice P2.1; freestanding since FS-test) — discovers
  every top-level `test fn` in the app, compiles them into one binary, runs it
  in the container, and reconciles the meta stream into a pass/fail report.
  Each test emits `TestStarted` → one `AssertEvaluated` per assert →
  `TestPassed`/`TestFailed`. **Soft `Assert` is a non-fatal meta observation**
  ([[assert-as-meta-observation]]): the codegen assert tier emits the real
  evaluated boolean + predicate text + hint + site, then RETURNS — a failed
  assert never abandons the body; `Assert::equal(a, b, hint)` desugars to
  `check(a == b, hint)` with Int `==` → `icmp eq`. The suite exits non-zero if
  any test failed. **Two link modes (FS-test, 2026-07-02):** against the
  **live** `stdlib/` the whole test lifecycle runs in the lowered CkLang
  `Test.ck`/`Assert.ck` over `Meta.ck`/`Arena.ck`/`Supervisor.ck` and the
  binary links FREESTANDING (10–15 KB, no `ck_rt`/libc, mocks included —
  gated by `freestanding_test_run.rs` with a libc-event-identical stream);
  against `stdlib_old` (the default) the observation sinks stay the `ck_rt`
  leaves (`ck_rt_run_test`/`ck_rt_assert_check`) bit-identically until FS8.
  Gated by `tests/corpus/soft_asserts` + `ck_driver/tests/soft_assert_run.rs`.
  Out of scope still: `Assert::guard` (fatal), `equal`'s operand diff.

**Bodies** (`spawn`/`fn main`) currently lower **only**:
- A `Block` of **expression statements** and/or **`let` bindings** (no `return`,
  no `for`; a value-position `match` tail lands this slice — see R2b below).
  **MA1.1 (2026-07-03): `for` + `while<N>` have a full FRONT-END** — parse
  (`while<N>` bound mandatory, bare `while` = E0123; since MA1.1b BOTH loops
  are block-bodied STATEMENTS — closing `}` terminates, no `;`, `while`'s
  slice-22 expression production retired), resolve (binder scoping),
  HIR (`While`/`For`/`Range`, the bound CARRIED), and typecheck (E0732–E0735;
  iterable = `List<T, N>` or a manifest-Int range) — and since
  **MA1.2a (2026-07-03) `while<N>` RUNS**: the pass desugars it to LC2
  Floor-core blocks with a back-edge (head(i) counter param, per-iteration
  condition re-evaluation, the ENFORCED `i < N` guard — exceeding calls the
  live stdlib's `Bounds::exceeded`, a REAL
  `Panic::raise(IterationBound::Exceeded, …)`, exit 101 untrapped; ZERO new
  codegen), and arena sizing prices loop-body allocation sites × the declared
  bound (plan §4's multiplier — condition ×(N+1), nested loops multiply,
  `FrameAlloc` ×1). Gates: the capability cell
  `while_bound_condition_reads_memory` (exit 42)
  + `while_bound_exceeded` (the `arena_oom`-twin crash, still an app — it
  asserts a crash message on stderr, which a cell has no form to declare).
  **MA1.2b: `for`
  RUNS too** — over a literal-endpoint range (static trip count; `..`/`..=`)
  or a LIST LITERAL of one-word scalar elements (static count, strided
  loads into the binder), both statically bounded (no runtime guard); gates
  the capability cells `for_over_range` (10) + `for_over_scalar_list_literal`
  (32), one per iterable rather than one exit code over both.
  Honest scope (plan §4's residue bullet): a list value carries NO runtime
  length, so `for` over a list-typed local/param — and runtime-endpoint
  ranges, and wide elements — is the real spanned `LowerError::ForIterable`
  until the list-length materialization slice. **MA1.3 (2026-07-03):
  recursion EXECUTES** — `tests/corpus/fib_runs` runs a `rec<10>` double
  self-call to exit fib(10) = 55 freestanding (5 000 B; `fib_runs_run.rs`);
  the declared depth stays compile-time machinery (FS5.2's sizing +
  E0901/E0902 — runtime overflow is FS9's deferred StackOverflow raise).
  **MA1.4 (2026-07-03): the `U8` byte width** — `Memory::{load,store,
  size_of,handle_at}::<U8>` (spelled `U8`, the `U16` precedent):
  `uload8`/`istore8` at codegen (zero-extend in, truncate out — one byte,
  neighbors untouched), `size_of::<U8>` = 1; `U8`-position literals carry
  the coercion (`42::U8`, letter-led — §1b). Gate `tests/corpus/u8_roundtrip` (both
  widths proven by full-width `==`; exit 42 freestanding). **MA1.5
  (2026-07-03, the row-14a closer): `Bytes.ck`** — pure-CkLang byte copy
  (`while<65536>` of `::<U8>` loads/stores; the enforced ceiling raises)
  + the `of_str`/`str_len` String ABI-word leaves; **`Meta.ck`'s
  `append_str`/`str_len` are real CkLang over it** (the pass special forms
  RETIRED; every meta golden byte-identical). The floor ISA is now
  ENUMERABLE AND PINNED: 20 `= intrinsic` leaves (`floor_isa.rs` gate +
  the stdlib.md §2 table) — cells, `dispatch`, `raise_word`, the `Memory`
  tier, the syscall leaves, the `Bytes` ABI-word pair. Gate
  `tests/corpus/bytes_roundtrip` (exit 42 freestanding). **MA2a
  (2026-07-03): the union-ABI copy** — a mixed-union value crosses a
  USER-FN call boundary BY COPY (arg → fresh caller-side frame; return →
  ARENA copy, the String-result lifetime precedent; pointer ABI unchanged,
  zero codegen). Remaining LC5 scope-outs stay real spanned errors:
  effect-op args, record fields, list elements, `==`, nested payloads.
  Gate `tests/corpus/union_copy` (round-trip through a user fn, exit 42
  freestanding). **MA2b (2026-07-03, the parse half): receive slots parse
  FULLY** — `receive<T>(msg) -> Ret? effect …? { … }` (the fn-shaped-slot
  tail); snake `World.ck`'s trap block ratcheted 38 → 5 lines. **MA2c
  (2026-07-03): send/receive TYPING — row 14b COMPLETE.** The manifest
  actor-reference type `Ty::Actor` (an annotation naming a declared actor —
  `w: World`, the mock-as-parameter surface — lifts to `Actor<World>`;
  identity-only, no inference); the driver-built receive-set table
  (`ck_types::build_receive_sets`, actor → lifted `receive<T>` message
  types); `target.send(msg)` types `Unit` ahead of TY5's trait tables iff
  the message is assignable to some receive-set entry — a miss is **E0736**
  (`docs/errors/E0736.md`); receive BODIES type-check with seeded binders
  (`check_receive_body`: the message binder from the declared `receive<T>`,
  the ambient `sender` resolver-bound + seeded as the opaque `Actor<_>` —
  fire-and-forget replies type, opaque sends deliberately unchecked). Sends
  still do NOT lower: `LowerError::SendUnsupported` is the honest spanned
  stop (`tests/corpus/send_pending` + `send_pending_run.rs` pin it live on
  `ckc run`) until MA3's `Mailbox.ck`/`Scheduler.ck`. Declared gaps:
  `stop()`/`self` unbound (E0301 stays in
  counter/todo trap.md), actor state/mock field reads off an actor
  reference fail-soft to `Unknown` (mock typing's slice).
  **`<Actor>::spawn()` FRONT END (2026-07-07): the actor spawn expression
  PARSES + RESOLVES + TYPECHECKS → `Actor<T>`** (the producer of a
  `Ty::Actor`, the `.send` consumer's exact mirror). `spawn` stays a
  RESERVED hard keyword: the parser recognizes `<TypePath>::spawn(args)` by
  the `Spawn` token after `::` and wraps the target `PathExpr` + `ArgList`
  in a new `SpawnExpr` CST → HIR `ExprKind::Spawn { args }` (token-kind
  driven — `fn spawn`/`let spawn`/`x.spawn`/bare `spawn(...)` stay parse
  errors). The type stage manifest-reads the target path off the CST, lifts
  a declared-actor head to `Ty::Actor(Declared)` (the exact `lift.rs` lift
  a `w: World` annotation takes) and checks the args against the target's
  `spawn` slot from the driver-built `ck_types::build_spawn_sigs` table —
  arity **E0701**, per-arg type **E0702** (the shared call-arg machinery),
  a non-actor / unknown target **E0738** (`docs/errors/E0738.md` +
  `spawn_target_not_actor.cktest`). Spawn does NOT lower yet:
  `LowerError::SpawnUnsupported` is the honest spanned stop
  (`tests/corpus/spawn_pending` + `spawn_pending_run.rs` pin it live) until
  the spawn-kernel slice. Goldens: `spawn_well_typed` (→ `Actor<Widget>`
  proven via the return boundary), the E0738 / E0701 / E0702 fixtures, and
  four `spawn_reserved_*` protection fixtures. No new floor ISA leaf.
  **MA3a (2026-07-03): `Mailbox.ck` — the bounded FIFO ring in pure
  CkLang** (plan row 14c's first checkpoint). `Mailbox::install(capacity,
  slot_width)` pre-allocates ONE region — five header words
  (capacity/width/head/tail/count) then the slots — and
  `enqueue`/`dequeue`/`len` recycle those slots by head/tail advance with
  wraparound: the mailbox NEVER bump-allocates per message (plan §4's
  owner-flagged shape). Full = the REAL locked raise
  (`MailboxFull::NoFreeSlot` — no backpressure, no silent drop); empty
  dequeue = `MailboxEmpty::NothingQueued` (misuse — the MA3b drain probes
  `len` first; parking is the scheduler's job). No loop in the unit, NO
  new `= intrinsic` leaf (the floor ISA stays the pinned 20); generic-free
  bootstrap like `Arena.ck` (install-time header words, single-`Int`-word
  payloads until MA4's codec). Landed with it: the LC10 **cross-module
  may-raise closure** — the driver computes a closure-global may-raise fn
  set (`ClosureAnalysis::may_raise`, `raise::closure_may_raise`) and
  unions it into every per-module `RaiseFacts`, so an app's call to
  `Mailbox::enqueue` gets the post-call cell check and the raise BREAKS
  the caller's stack (before, a cross-module raise only surfaced at the
  entry boundary — the crash twin's tail `Sys::write` still ran). Gates:
  `tests/corpus/mailbox_ring` (FIFO + double wraparound + live count via
  an exact-value proof chain → exit 42 freestanding, 9 904 B) +
  `tests/corpus/mailbox_full` (capacity+1 → stderr
  `MailboxFull::NoFreeSlot: <hint>`, exit 101, EMPTY stdout) via
  `mailbox_run.rs`. The scheduler drain + `send` lowering are the
  scheduler checkpoint's half (MA3c — resequenced: the clock landed first).
  **MA3b (2026-07-03): `Clock.ck` + `Time.ck` + the time syscall pair —
  the tick stone.** The floor ISA grew 20 → 22 DELIBERATELY (the
  checkpoint's one sanctioned addition): `Sys::clock_gettime`(228) +
  `Sys::nanosleep`(35), both pass-through — the kernel `timespec` in/out
  structs are built and read back in PURE CkLang word ops (16 bytes of a
  scratch region; no new marshal shape, no pass special form;
  `floor_isa.rs` re-pinned at 22). `Time::now()` = ns since the epoch
  (CLOCK_REALTIME): NANOSECONDS are THE time unit everywhere — the meta
  wire envelope is locked ns-since-epoch (stamping is the unit's primary
  consumer) and integer `/` does not lower yet, so no second unit could
  even convert. `Time::sleep(ns)` = the park (`nanosleep`; sub-second
  bootstrap domain — a bigger `ns` RAISES `SleepBound::SubSecondOnly`
  because the sec/nsec split needs division; an early `-EINTR` is ignored,
  the FS2 result-discard precedent — deadline loops re-check).
  `Clock.ck` = the timer queue as pure CkLang data over
  `Memory`/`Time`/`Mailbox`: a fixed 8-entry table, `install` /
  `register(clock, interval, mailbox, msg)` (returns the entry index — the
  handle for `defer Clock::deregister(clock, t)`, the recorded
  tick-lifecycle law: both exits deregister, no orphaned tick) /
  `next_due` / `check_due` (a DUE tick enqueues an ORDINARY message via
  `Mailbox::enqueue`, at most once per pass, in REGISTRATION order — the
  deterministic tie-break; next_due advances by one interval — a stalled
  caller ticks late, never bursts). **Real meta timestamps**: every
  `Meta.ck` emit + `Test.ck`'s verdict stamps `Time::now()` at wire
  offset 4 — the FS6 "timestamp 0" residue is CLOSED (plan §4); the
  golden diffs compare decoded events (envelope dropped by construction),
  new raw-wire asserts pin nonzero + non-decreasing stamps, and `ckc run`
  now prints a real `app execution` span. Compiler half (Rust only
  compiles): `::<Region>` turbofish lifted `Unknown` outside `Memory`'s
  own module (bare cross-module type names have no type-position
  resolution yet), blocking `store::<Region>` in `Clock.ck` — fixed as a
  driver width-map by-name floor-type fallback (`Region` → one pointer
  word, `ck_types::read_call_turbofish_head`; the `Error`-existential
  by-name precedent, retired when qualified type paths land). Gate:
  `tests/corpus/clock_tick` (30 ms tick × 4 → exit 4 freestanding
  16 448 B, wall-clock ≥ 120 ms around the container exec — parked, not
  spun) via `clock_tick_run.rs`. The scheduler itself is MA3c's (owner's
  sequencing: the clock BEFORE the scheduler).
  **MA3c-0 (2026-07-05): multi-period catch-up — coalesce + re-anchor**
  (owner, LOCKED — decisions-scheduler-model.md §"Multi-period catch-up").
  A caller stalled past more than one interval gets ONE fire and
  `Clock::check_due` RE-ANCHORS the entry: `next_due = now + interval`,
  using check_due's `now` PARAMETER, never a fresh clock read (determinism
  within the pass) — superseding MA3b's bootstrap `next_due += interval`
  (which drained missed periods one-per-pass as late back-to-back ticks).
  Missed periods are SKIPPED, never a burst: a post-stall burst is exactly
  the load shape that fills a mailbox at the worst moment (full = raise),
  and a consumer that needs elapsed time reads `Time::now()`, never counts
  ticks. At-most-once-per-pass and REGISTRATION-order tie-breaks unchanged;
  one store operand in `Clock.ck::fire_entry`, no new leaf (`floor_isa.rs`
  stays pinned at 22). Gate: `tests/corpus/clock_coalesce` — a 20 ms tick
  stalled 70 ms (three intervals missed), then the exact-value proof chain:
  ONE pass → exactly ONE enqueue + the payload dequeued, a SECOND immediate
  pass → NOTHING (the discriminator the superseded semantics fails — its
  entry would still be due), `next_due` strictly in the future → exit 42
  freestanding (16 368 B), wall-clock ≥ the stall around the timed
  container re-exec, via `clock_coalesce_run.rs`, `RUNTIME_TESTED`.
  **MA3c-1 (2026-07-05): receive-slot LOWERING — a declared `receive<T>`
  slot COMPILES** (the first slice of the scheduler-is-an-actor
  re-slicing, decisions-scheduler-model.md §"The scheduler is an actor").
  Each receive body hoists into a handler fn (the FS7a spawn-body
  precedent — an ordinary emitted user fn that joins the run path's
  user-fn set: callee discovery, effect dispatch, mem types, emission)
  under the forward-looking two-word ABI `(state_region, msg_word)`:
  word 0 is the actor's state region (in the signature, unread until
  MA3c-2's state bootstrap), word 1 the message word bound to the
  declared binder (the E5 `param_base` convention over the resolver's
  `[actor items…, sender, binder]` order — the region word lands on
  `sender`'s never-read slot, the message word EXACTLY on the binder);
  the handler returns `Unit`, or one `Int` word when the slot declares
  `-> Int` (the gate's observation channel — the kernel dispatch discards
  it). The entry actor gets a per-actor **tag → handler dispatch table**
  (`ck_driver::compile::receive::ReceiveDispatch`, the driver-settled
  fact-table precedent; tag = the slot's 0-based declaration index —
  sends are compile-time typed, so MA3c-3 stamps the target's tag
  statically), and the ONE-slot-per-message-type law is machine-checked:
  a duplicate `receive<T>` is **E0737** (`docs/errors/E0737.md` + the
  `receive_slot_duplicate.cktest` golden; the same lift the E0736 send
  check reads). Honest scope-outs, each a real spanned `LowerError`
  naming its closing slice: non-one-word messages (`ReceiveMessage` —
  MA4's codec; the MA3a bootstrap is an `Int` word or an all-bare-union
  tag), destructuring binders (`ReceivePattern` — MA4), `sender` in a
  lowered body (`ReceiveSender` — MA3c-3; `stop()`/`self` stay honest
  front-end E0301s), actor-item reads (`ReceiveState` — MA3c-2), declared
  returns outside `Unit`/`Int` (`ReceiveReturn`). Floor ISA untouched
  (pinned 22): dispatch rides LC7's `FuncAddr` + `CallIndirect`. Gate:
  `tests/corpus/receive_dispatch` via `receive_dispatch_run.rs` — the
  LC7 synthetic-gate precedent through the REAL path
  (`compile_receive_probe`): each table row's handler called with a
  distinct word, `receive<Int>` 19 → 21 + `receive<Cmd>` tag word 1 → 21
  (exact-value discrimination — swapped handlers cannot reproduce it) →
  exit 42 freestanding (5 032 B, `nm -u` empty), the table's shape
  asserted, the stone also compiled through the ordinary run path, and
  the three scope-out errors pinned live on `compile_project_object`
  (`ck_driver/tests/fixtures/receive/`), `RUNTIME_TESTED`. Nothing
  dispatches at runtime yet — the kernel + the Scheduler actor are
  MA3c-2's, `send` lowering MA3c-3's (`send_pending` untouched).
  **MA3c-2a (2026-07-05): the actor-STATE bootstrap — `state { … }` is
  REAL.** One word per field at the BASE of the actor's arena bump space
  (bytes 16, 24, …, declaration order — right after Arena.ck's two header
  words); the spawn-side init reserves the block by writing the cursor to
  `16 + 8·n` (install just set it to 16, so state is the first carve by
  construction and the reservation cannot fail) — the cursor after init IS
  the **post-state watermark** MA3c-2b's per-dispatch arena reset rewinds
  to. An actor WITH state dispatches a driver-synthesized wrapper behavior
  (reserve → `Int`-literal defaults in declaration order → the user `spawn`
  body, hoisted as an ordinary emitted user fn `ck_spawn_body`); an actor
  WITHOUT state keeps the exact pre-slice shape (meta goldens untouched —
  no golden covers a stateful actor). State I/O rides `Memory`-tier word
  ops over the region the ABI already carries (floor ISA UNTOUCHED at 22):
  a bare-name field read in `spawn` goes through the current-arena cell
  (`Load(ArenaSlot)` — Supervisor::run adopted the region first), in a
  hoisted `receive` handler through the MA3c-1 ABI's first word (the
  `state_region` param is now READ; `ReceiveState` retired for state
  fields, re-scoped to actor `const`s/helper `fn`s); reads type at the
  field's DECLARED type (`ck_types::actor_state_seeds` seeds the slot /
  receive body checks — the fail-soft `Unknown` retired for the
  internal-read case only). **`with mut` landed for this shape**: `mut` is
  a hard keyword now (the lexer holds no text — the receive/despawn
  precedent; route's `let mut` trap lines re-cascaded via the reconciler),
  `target with mut value` parses (`WithMutExpr`, the `with` operator's
  binding power), resolves (`hir::WithMut`), types (target's declared type
  checks the value, E0702 reused, result `Unit`), and lowers to the
  matching `Store` on a state-field target — any other target is the
  honest `LowerError::WithMutTarget` (`let mut`/`Buffer` are the
  M4-ownership/buffer slices), and **bare `=` stays exactly today's
  E0036-family parse error** (fixture-pinned). Honest frame: field types
  `Int`/`i64`/by-name `Region` (`StateWidth` → MA4's codec), defaults
  `Int` literals (`StateDefault` → MA4). Gates (`actor_state_run.rs`,
  `tests/corpus/actor_state`, `RUNTIME_TESTED`): the stone through the
  ORDINARY path — spawn reads a nonzero default, `with mut`-stores,
  re-reads both fields into a `verify` that raises unless exact
  (crash-or-clean: exit 0, 10 232 B, `nm -u` empty) — and the state probe
  (`compile_state_probe`: real `Arena::install` → adopt → wrapper → the
  handler dispatched TWICE with the SAME region word): 3+7+4=14 then
  `acc with mut acc + m`, 7+7+14=28 — **the write persisted across
  dispatches**, exit 42 exact-value, 9 512 B freestanding, watermark 32
  asserted; width/default/target scope-outs + bare-`=` pinned live.
  **MA3c-2b (2026-07-05): the KERNEL CYCLE + the Scheduler actor — the
  locked model runs end to end.** The floor ISA grew 22 → 23 DELIBERATELY
  (the slice's one sanctioned form): `Scheduler::cycle(ctx) = intrinsic`,
  pass-lowered at its call site (`ck_lower::lower::scheduler_lower` over
  the driver-armed `SchedulerFacts` — the `Supervisor::dispatch`
  special-form precedent) to a Floor-IR loop head with NO bound guard
  around one `Call(Scheduler::step)` plus the LC10 post-call raise check
  (a handler crash breaks OUT of the cycle), branching back while `step`
  returns 1 and out on 0 — the drain-exit word; ZERO new codegen (the leaf
  is the missing EDGE, not a node), `floor_isa.rs` re-pinned at 23,
  `lowering_scheduler.rs` unit goldens. `Scheduler.ck`/`.ckh` live: the
  kernel POLICY is 100% CkLang — `run` packs a 6-word ctx, applies the
  spawn-end reset (spawn = the zeroth dispatch), `defer`s the exit fold,
  and enters the cycle; `step` = bounded drain (`while<8>` = the mailbox
  capacity) → `Clock::check_due` → park or drain-exit (`Mailbox::len` +
  the new `Clock::active` probe); `dispatch_one` peeks the (tag, payload)
  envelope by value, stages it at the watermark words, dispatches the
  compiler-built ROUTER via `Supervisor::dispatch`, folds the cursor peak,
  then **the LOCKED per-dispatch arena reset** — cursor ← the post-state
  watermark (the crash path breaks out BEFORE the rewind, so the reset
  never masks the pending cell; `finish` writes max(peak, cursor) back so
  teardown's `ArenaHighWater` stays measured); the park is
  `Time::sleep(chunk(Clock::next_due(…)))` behind a `while<1>` gate,
  `chunk` clamping to sleep's sub-second domain (a longer wait sleeps one
  clamped chunk and the CYCLE re-checks — never a widened sleep, never a
  spin). The envelope rides TWO-WORD Mailbox slots (`enqueue2`/`peek`/
  `consume`, `MailboxMisuse` guards — one envelope, one slot, one count
  unit); `Clock.ck` entries widened to a 6-word stride-48 shape with a
  kind word — `register` unchanged for its callers, `register2(clock,
  interval, mailbox, tag, msg)` fires the pair per due tick (the tag
  hand-stamped until MA3c-3 stamps it statically). The handler-address
  wiring is `ck_receive_router` — a driver-BUILT no-arg Floor body (the
  driver-settled-data precedent, NO second leaf): region ← the arena cell,
  envelope ← the watermark offsets, a tag-chain of `CallIndirect`s into
  the landed `ReceiveDispatch` table under the MA3c-1 two-word ABI
  (declared `-> Int` words discarded), unknown tag → `Scheduler::bad_tag`
  RAISES. Wired by a manifest bootstrap convention: an actor declaring
  BOTH `mailbox: Region` + `clock: Region` state fields gets the kernel
  (handles installed + stored BEFORE `spawn`, the kernel tail gated on a
  clean raise cell, `Scheduler::run` entered INSIDE the one
  `Supervisor::run` lifecycle — `defer teardown` fires after drain-exit,
  a handler crash yields the full crash pair); only one field = an honest
  error; no fields = the EXACT pre-slice shape (every existing gate and
  meta golden green UNCHANGED, no re-bless). Honest bootstrap notes: the
  stone deregisters at K=4 in the handler — a spawn-frame `defer` would
  stop the tick before the first park; the sketch's spawn-`defer` spelling
  lands with the actor-frame-defer sugar slice. Gate:
  `tests/corpus/scheduler_tick` via `scheduler_tick_run.rs` (NO `fn main`
  — the recurrence IS messages arriving): 25 ms tick ×4 through the
  kernel → exit 0 crash-or-clean (K=4 `verify` + the poison `receive<Int>`
  slot + the `must_tick` payload guard), wall-clock ≥ 4×25 ms around the
  timed container re-exec (~100.4 ms measured), **`ArenaHighWater`
  EXACTLY 64 = state (40) + ONE dispatch's 24 B list transient** (a
  reset-less kernel reports 136 — the reset's discriminating observable),
  the full 5-event lifecycle stream with live timestamps, freestanding
  28 304 B (`nm -u` empty), every container run under a hard deadline (an
  unbounded cycle must fail loudly, never hang), `RUNTIME_TESTED`.
  `send_pending` untouched (send still does not lower — MA3c-3 graduates
  it onto `enqueue2` with statically-stamped tags).
  **primes (2026-07-05, off-ladder): the first COMPUTATIONAL-SCALE stone —
  the Primes drag-race seed.** `tests/corpus/primes`: the sieve of
  Eratosthenes to 1,000,000 in pure CkLang over the Memory floor (~3.1M
  `while<N>` iterations, every bound the loop's exact arithmetic, over a
  1,000,001-byte `::<U8>` flag region; no `/`/`%`/bit ops, no in-loop
  allocation) proves `count == 78498` + four marked/unmarked spot checks →
  exit 42 freestanding (9 560 B, ~35 ms container round-trip) via
  `primes_run.rs`, `RUNTIME_TESTED`; zero compiler surface (`floor_isa.rs`
  stays pinned at 22). The stone's `README.md` carries the measured baseline
  (~4.9 ms per full pass in-container) + the ratchet-ordered performance
  roadmap toward a drag-race entry (measure-first harness, bit-ops leaves,
  guard elision BY PROOF, wider strides, per-core actors).
- **`let <ident> = <expr>;` bindings (slice R2a):** the initializer's word(s) are
  emitted and inserted into the body's local-slot map, so later statements and the
  block tail read the local back **exactly like a parameter** (the `Ref`-to-local
  read path is unchanged). A scalar (`Int` literal, integer arithmetic, an
  `Int`/variant local, a scalar call) binds one `i64` via `emit_scalar_value`; a
  `String` binds the two-word `(ptr, len)` pair via `emit_arg`. **Dependent lets**
  work — `let b = a + 22;` reads the earlier `a` out of the map (integer arithmetic
  is now locals-aware: `emit_scalar_value` recurses on operands, sharing the
  operator application `apply_int_binop` with the context-free `emit_value`). The
  LC2 CFG walker (`ck_codegen::emit_cfg_body`) threads one **mutable** local-slot
  map through statements, block params, and terminators. Compound
  patterns now RUN too — record destructure + pure `[..rest]` (see R2c-cg below);
  an out-of-frame shape (`_` wildcard, a not-yet-lowered pattern) stays a real
  `CodegenError::Unsupported` — never silently dropped.
- **Value-position `match` on a scalar (slice R2b — the branch primitive; mechanism
  re-homed by LC2):** `match` is CkLang's ONE branch primitive, in value / tail
  **and statement** position. Surface `if` is sugar over it, not a second
  primitive: the resolver rewrites `if cond { … } else { … }` to
  `match cond { g when g -> …, _ -> … }` (`ck_resolve`'s `lower/if_lower.rs`,
  which explains why it binds-and-guards rather than testing `true` / `false`),
  so it adds no `SyntaxKind`, no `ck_hir::ExprKind`, no Floor IR form and no
  codegen arm. A `match` over a scalar scrutinee (a `Bool` from a comparison, or
  an `Int`) with **Literal** (`0`/`1`/`true`/`false`), **Wildcard** (`_`), and
  **Binder** (`x`, binds the scrutinee's word) arms runs. Since **LC2** the
  desugaring lives **in the pass**: `ck_lower` lays the decision tree as Floor IR
  blocks — the scrutinee evaluated once into a synthetic local, a `ScalarOp::Eq`
  compare + `Branch` per literal arm, arm values merging through a **block param**
  — and codegen walks it mechanically (block → Cranelift block, `Branch` → `brif`,
  `Jump` → `jump`). There is **no high-level `Match` node in the Floor IR** any
  more; an exhaustive match with no catch-all traps its impossible fallthrough
  (exhaustiveness stays the front-end's TY7/E0719 guarantee). Typed-scalar
  comparisons (`<`/`>`/`<=`/`>=`/`!=`/`==`) fold to the primitive `ScalarOp` in the
  pass; untyped ones (the mock sliver) keep the transitional `BinaryOp` +
  `apply_int_binop` path.
- **The statement form — a branch that carries no value (2026-08-10):** an arm
  body that is a block with no tail expression produces **nothing**, because
  `Unit` is *absence* in the Floor IR and not a zero-width value (a `Unit` fn is
  `Terminator::Return(None)`; `ValueRepr` has no `Unit`). When every arm is
  valueless the merge block takes **no value param** and the match itself yields
  no value — the CFG is otherwise identical, and codegen needed no change at all.
  This is what makes an **`else`-less `if` — a guard —** lower: it needs a
  branch, not a value. In-scope `let mut` locals still thread through the merge
  (the register law), so the not-taken edge carries the old value out. Arms
  cannot mix value with valueless (TY7's arm-type union proves it; the pass
  refuses with `LowerError::MixedArmValues` rather than merging a branch that
  has no value). In statement position a brace-terminated `match` / `if`
  **self-terminates on its `}`** and needs no `;` — the `BlockExprStmt`
  production (owner ruling 2026-08-10, `docs/syntax.md` §Statements); a written
  `;` stays legal.
- **A merge param binds the value's WORDS (2026-08-10):** a block param is a
  binding, so it takes exactly the word list a `let` takes — the *register*
  list, not the flattened call ABI: one word for a scalar or a record's frame
  base, the `(ptr, len)` PAIR for a `String`. One law, `ck_codegen`'s
  `binding::value_words`, now shared by both slot-binding positions; `Jump`
  materializes each argument through it and records the per-argument split, and
  `bind_block_params` reads that split back. Before this, the jump asked every
  arm value for a single word, so a `String` arm — two words — was
  `codegen: Unsupported` on its own literal while a `String` `let` bound fine on
  the line above. The split is the argument's, never re-derived, for the same
  reason the param *types* are the argument's. `ck_codegen/src/lib.rs` split its
  whole Floor CFG → Cranelift walk to a sibling `cfg.rs` to stay under its R3
  cap. Pinned by `match_string_arm_result` / `if_string_result`.
- **Bare-variant match arms + `when` guards (slice R2d — R2 branch layer complete):**
  the value-position `match` now also covers **bare-variant head arms** and **`when`
  guards**. A bare variant value IS its P2.3 integer tag (one word), so a
  `Color::Red -> …` arm dispatches by comparing the scrutinee's tag to the arm's tag
  — the same `icmp eq` + `brif` shape a literal arm uses, only the constant is the
  variant tag. The head `TypeId` is not in the HIR (read off the CST at check time),
  and `ck_lower ↛ ck_resolve`, so the **driver** resolves each arm head to its tag
  (`ck_types::read_variant_pattern_head` → `VariantTags`) and threads the fact table
  (`ck_lower::VariantFacts` — since LC2 built from the HIR *before* lowering and
  consumed by the PASS, which folds the tag into the decision tree's compare
  constant; codegen never sees it. It absorbed the old `MatchArmTags` at LC5 and
  also carries the mixed-union tagged-record layouts). A `when` guard inserts a
  guard block after the pattern test: on a `false` guard, matching **falls through to
  the next arm** (not the merge), so a guarded catch-all does not end the dispatch
  chain (TY7 guarantees a following unguarded cover; a guarded arm never counts toward
  exhaustiveness). A bare-variant `data` parameter (`c: Color`) passes as one `i64`
  tag word (`abi_types`). Gates: the capability cells
  `match_bare_variant_tag_arms` (exit 42) + `match_when_guard_falls_through` (exit 43 =
  `classify(20)=1` guard-TRUE + `classify(5)=42` guard-FALSE fall-through) corpus apps
  via `ck_driver/tests/match_variant_run.rs` / `match_guard_run.rs`.
  Variant-**payload** destructuring (`Maybe::Some(x)`) landed at **LC5** (the
  tagged-record layout — see the P2.3 bullet); still **out of frame:** list /
  type-assert / String-literal / nested (non-binder payload) patterns.
- **Destructuring `let` — RUNS, desugared in the pass (R2c-cg, re-homed at
  LC3):** an irrefutable **record destructure** `let Point { x, y } = Point {
  x: 20, y: 22 };` is now fully desugared by `ck_lower` (`lower/record_lower.rs`):
  the RHS materializes once (`FrameAlloc` + `Store`s), then each pun binder
  becomes a simple `let` of a `Load` at its field's pass-planned offset — the
  `LetBinding::Record` shape is **gone from the Floor IR** and codegen sees only
  simple binds. Offsets are correct **past a wide field**: `let Tagged { label,
  lo, hi } = …` reads `lo`/`hi` past the leading `String`'s two words. The RHS
  may be an inline record literal, a `with`-update, or a **record-bound local**;
  anything else — or missing binder names — is an honest pass-level
  `LowerError::Destructure` (never a guessed offset). The pure **`[..rest]`**
  `let [..rest] = xs;` aliases the whole list value's word (its arena buffer
  pointer) into `rest` — a trivial bind, no per-element work (reading `rest`
  back through an index needs index-on-a-local-list plumbing, deferred with the
  full list-value slice, so `[..rest]` in a freestanding `-> Int` main can't yet
  link — a list literal pulls in `ck_rt_alloc`). The field name → binder-local
  reduction reads the driver-threaded per-`LocalId` binder-name slice (the
  resolver's `LocalData.name`, `ck_lower` has no interner).
  Gates: the capability cells `let_record_destructuring_binder` +
  `let_destructure_past_wide_field` (freestanding
  `-> Int` main, exit 42) via `ck_driver/tests/let_destructure_run.rs`, plus
  `ck_lower` lowering goldens over the desugared `FrameAlloc`/`Store`/`Load`
  shape (`tests/lowering_let.rs`).
- **`with`-update — now RUNS (slice LC3, 2026-07-02):** the record copy-override
  `r with { f: e, … }` — the language's SOLE mutation surface — executes. The
  pass desugars it to a fresh `FrameAlloc` of the base's layout, a word-for-word
  copy of the source frame (`Load` + `Store` per field), then one `Store` per
  overridden field; the base record is **provably untouched** (the gate reads it
  back). Overrides past a wide `String` field hit the right offsets. The base
  may be a record literal, a record-bound local, or a nested `with`; the
  `with`-**projection** forms (`Q {} with src`, incomplete shells) do not lower
  yet and stay honest errors. Front-end (`with` parse + TY6 typing) predates
  this slice — only the lowering was missing. Gate: `tests/corpus/with_update`
  (freestanding `-> Int` main, exit 42, ~9 KB, `nm -u` empty) via
  `ck_driver/tests/with_update_run.rs` — the snake Rung-1 `with_update` stone.
- **Destructuring `let` — front-end (slice R2c-fe):** destructuring is a
  **language primitive** — the same `Pattern` binds in
  `let`, `match` arms, and (eventually) function params. The HIR `StmtKind::Let` now
  carries the full `Pattern`, so `let Point { x, y } = p;` (record) and
  `let [..rest] = xs;` (pure rest) **type-check** clean — each binder's type flows
  from the value's type (`x, y: Int`; `rest: List<Int, N>`), reusing the TY7
  match-binder machinery. A `let` pattern must be **irrefutable** (`[pattern]` alone
  exhaustive over the value's type). For **lists** this is subtle: a `List<T, N>`
  value has a *dynamic* length `0..=N` (`N` is a **maximum**, not a fixed count), so
  the **only** irrefutable list pattern is a pure `[..rest]` (`match_list` cover
  `Open(0)` — matches every length, empty included). A **refutable** `let` is the
  hard error **E0731**: a multi-variant `data`-union pattern (`let Maybe::Some(v) = m`
  when `Maybe` also has `None`); a **fixed-arity** list pattern (`let [a, b] = xs`),
  which matches only length 2 and misses every other length **regardless of the
  declared bound**; or a **non-empty-prefix** rest pattern (`let [a, ..rest] = xs`),
  which misses the empty list. List refutability is decided off `match_list::list_cover`
  — the single source of list coverage — so a `let` and a `match` can never disagree.
  Runtime destructure-to-locals landed in **R2c-cg** (above); simple `let x = e;`
  (R2a) runs exactly as before.
- Each expression statement is a **call to an effect/provider operation that
  bottoms out in an `= intrinsic`** (e.g. `Log::info(...)` → `StdoutLog::info`,
  or the concrete `StdoutLog::info(...)`), resolved via the provider table
  (sole-impl, or the `config.{env}.ck` tie-break for 2+ providers — E1) or a
  direct fn ref.
- **Arguments:** `String` and `Int` literals, **references to parameters**
  (a `Ref` to a body-local, slice S1), **and `String` `+` concatenation**
  (slice S2; **re-homed into the pass at LC4, 2026-07-02** — `concat.rs` is
  DEAD) — a `String` is the `(ptr,len)` pair, an `Int` one `i64`, and a
  parameter flows through a call verbatim. `"a" + name` (operands may be a
  literal, a `String` parameter, or a nested concat) now desugars **in
  `ck_lower`** (`lower/str_lower.rs`): `Alloc(len_l + len_r)` (the same one
  `ck_rt_alloc` call, now a pass-emitted Floor primitive) + two **CFG
  byte-copy loops** (Floor-core `Offset`/`Load`/`Store` — no libc `memcpy` on
  this path anymore), yielding a fresh `(ptr,len)` `StrValue`.
  `ck_rt_alloc` is now **arena-backed** (slice M-start): it bumps within the
  running actor's **per-actor arena** (`ck_rt::arena`, a growable `Box<[u8]>`
  block-chain), which `ck_rt_run_actor` installs for the behavior's span and
  **reclaims wholesale on despawn** (one drop, no per-object free) — so runtime
  allocations live exactly as long as the actor and never leak across a
  spawn/death cycle. The C-ABI signature is unchanged, so codegen is untouched.
  **Since FS5-Arena (2026-07-02) `ck_rt_alloc` serves the LIBC paths only**
  (actor / `ckc test` / `stdlib_old`, incl. the host-`std::alloc` fallback for a
  libc-linked bare `fn main`): the freestanding `fn main` path allocates
  through the lowered **CkLang `Arena.ck`** instead (the pass retargets
  `Alloc` → `Call(Arena::alloc)`; entry installs via `Arena::install()`). It is
  one general leaf — Phase 2's records / collections reuse it, not a
  concat-specific primitive. Integer `+` still lowers to `iadd` on the `-> Int`
  return path.
- **User function calls (slice S1):** a `spawn` / `fn main` body may call a
  user-defined `fn` that takes parameters and uses them. The driver
  (`ck_driver::user_fns::collect_user_fns`) discovers the entry body's transitive
  non-intrinsic `fn` callees (same-module), lowers each to its own
  `Linkage::Local` Cranelift function with real parameters read manifestly off
  its signature, and threads an `FnId → FuncId` map into codegen
  (`ck_codegen::user_fn`); the call site emits an ordinary
  `fb.ins().call(...)`. One uniform path for n≥0 parameters — a 0-param call is
  just the `n = 0` case. Callees return `Unit` (value returns land later).
- The only intrinsic with a lowering target wired is `StdoutLog::{trace..fatal}`
  → `ck_rt_write_stdout`. So in practice: **a body can print string literals or
  passed-through parameters to stdout, directly or via a user function.**

- **Record construction + field projection (slice P2.2):** an **inline** record
  `R { f: e, … }` is built into a Cranelift **stack slot** as *static frame
  layout* (`docs/impl/memory-model/arenas.md`): field size = its value's width
  (`Int` one `i64`, `String` the 16-byte `(ptr, len)` pair), offset = the running
  byte sum in field order, record size = the sum — no header, no GC, no
  per-object free. A projection `r.field` loads the value(s) at the field's known
  offset. Both flow through `emit_scalar_value` / `emit_arg`, so a projected
  field is a valid `Assert::equal` operand and effect-op argument. **Re-homed to
  the pass at LC3 (2026-07-02):** construction and projection now desugar **in
  `ck_lower`** (`lower/record_lower.rs`) into the memory primitives — a record
  is a `FrameAlloc` (codegen maps it 1:1 to a Cranelift stack slot) bound to a
  base local plus per-field `Store`s; a projection is a `Load` at the field's
  pass-computed offset. The layout law (offsets/widths/reprs, value-shape first,
  LC1-type-enriched) lives in **`ck_lower::layout`**; `ck_codegen::record` is
  **deleted** and codegen never re-derives an offset. Records may now also be
  **`let`-bound** (`let p = R { … }; p.x` — the pass tracks the local's frame
  layout) and **`with`-updated** (below). Out of frame: `String`-field
  **equality** (P2.5), nested-record fields, records as call arguments.

- **Bare-variant `data` types (slice P2.3):** a **bare** (no-payload) `data T { A,
  B, C }` / or-union assigns each variant a distinct integer **tag** in
  declaration order (`A = 0`, `B = 1`, …) — a variant value *is* that tag: one
  `i64` word, no header, no GC (`docs/impl/memory-model/arenas.md`, the
  max-of-cases layout collapsing to a tag when every case is empty). **Codegen
  only**, no new Floor IR node — the front-end already resolves `T::Variant` to
  `Ref(Resolution::Variant(type_id))` and `lower.rs` copies it verbatim.
  **Construction** `Color::Red` lowers to that tag constant; **equality** `==`
  between two `T`s is an integer compare of tags (the desugared
  `Assert::equal(a, b, hint)` emits `icmp eq` over the two scalar tags, so
  `Assert::equal(x, LogLevel::Info, …)` works); **as a record field** a variant
  embeds the one tag word (`FieldRepr::Variant`, identical layout to `Int`), so a
  `record Marker { color: Color, n: Int }` lays out with `n` one word past the
  tag and the field projects back to its variant. The tag is a nominal fact of
  the interner, so the driver settles it into a `VariantTags` map (`TypeId → i64`,
  built off the new `Interner::variant_tags()` iterator in
  `ck_driver::compile::maps`) and threads it through codegen alongside
  `IntrinsicTargets` / `OpDispatch` (`ck_lower` never re-derives it).
  **Extended at LC5 (2026-07-02) — MIXED unions construct and `match`-destructure
  at RUN time:** the repr rule is **per-UNION, from the declaration** — a union
  where every variant is payload-free keeps the lone-tag repr above (bit-for-bit);
  a union with ANY payload-carrying variant is a **tagged record** (word 0 = tag,
  then the payload slots, width = tag + max-of-cases — `arenas.md`; a payload-free
  variant of a mixed union, `Maybe::None`, takes the frame too, slots unused).
  Both desugar **in the pass** as compositions of the LC3 primitives (**zero new
  codegen**): construction `Maybe::Some(42)` → `FrameAlloc(union size)` + `Store`
  tag + payload `Store`s (the value = the one-word frame base); a payload arm →
  tag `Load` at offset 0 + `ScalarOp::Eq` `Branch`, binders → payload-slot `Load`s.
  The nominal facts ride the driver-built `ck_lower::VariantFacts`
  (`compile/maps.rs::build_variant_facts`, from the interner + the TY7
  `PayloadTypeTable`; it **retired `MatchArmTags`**). Layout law covers
  monomorphic positional payloads of `Int` / `String` / bare-variant shape;
  generic parents (LC6), named payloads, and nested payload unions are honestly
  inexpressible (`LowerError::PayloadLayout`). Gate: the capability cell
  `match_variant_payload_binder`
  → **exit 42 freestanding** (4 912 B, `nm -u` empty) via `match_payload_run.rs`.
  Out of frame (real spanned `LowerError::PayloadValue`, never a guess): a
  mixed-union value across a **call boundary** (argument — incl. `Assert::equal`),
  in a record field / list element (would alias the frame pointer), or under
  `==` (`equals_struct` is a later stone); returning one from a user fn stays
  blocked at discovery. Also still out: the turbofish variant slot at RUN time
  (generic unions), `String`-field equality (P2.5).

- **List construction + index-read (slice P2.4; re-homed into the pass at
  LC4, 2026-07-02):** a `[a, b, c]` / `[]` list literal builds an
  **arena-backed** element buffer and `xs[i]` reads an element back — both now
  desugared **in `ck_lower`** (`lower/list_lower.rs`): the literal is a Floor
  `Alloc(count * stride)` bound to a buffer local + strided `Store`s (a record
  element stores per-field in place), the index an `Offset` + `Load`, and
  `xs[0].field` a `Load` at the field's planned offset off the element
  address; `ck_codegen/src/list.rs` shrank to the mock-region residue. The
  bootstrap list stays the **growable interim** — no static `N` sizes a
  `List<T, N>` slot yet — so the element buffer is `ck_rt_alloc`'d in the
  actor arena (element **stride** = the element type's width by the shared
  `ck_lower::layout` law: `Int` 8, `String` 16, variant 8, record =
  sum-of-fields), elements stored contiguously, and the whole buffer reclaimed
  **wholesale** with the arena (no header on the data, no GC, no per-object
  free — `docs/impl/memory-model/arenas.md`).
  Conceptually the list value is a `(ptr, len, cap)` header with `len = cap =
  count`; since a list literal is only ever the inline receiver of an index-read
  this slice (never bound / passed / stored — `let` is R2), only the buffer
  pointer + the statically-known `count` are materialized (the header is not
  spilled yet). An index-read loads at `buffer + index * stride`; it flows
  through `emit_scalar_value` / `emit_arg`, so `xs[i]` is a valid `Assert::equal`
  operand, effect-op argument, and record-element value — and `xs[0].field`
  projects the indexed record element's field (the greeter path). The Floor IR
  `List { elements }` / `Index { receiver, index }` nodes survive **only as
  the mock-region residue** since LC4 (a mock `state { }` initializer's bare
  root; an index off a region `List` field) — every run-path position arrives
  in codegen as primitives. Gate: `tests/corpus/lists` + `ck_driver/tests/lists_run.rs`
  (Docker) — `[10, 20, 30][0] == 10`, `[…][2] == 30`, and `[Point { x: 1, y: 2 }][0].y == 2`.
  List **mutation** (`.append`/`.clear`) landed for a **mock-owned `state { }`
  list field** (E4, below) — the mock-owns-state growable-interim case; a general
  bound-variable list `.append` still needs a binding (R2). **Out of frame:**
  **static-N bounded sizing + bounds enforcement** (needs run-path type-check),
  **out-of-bounds behavior** (a designed `Panic::raise(IndexOutOfBounds)` is R5 —
  undefined for now), list methods (`map`/`filter`/`len`), and `String`-element
  equality (P2.5).

- **String equality (slice P2.5):** `==` between two `String` values (each a
  `(ptr, len)` pair, S2) lowers to a **byte comparison** — value equality is a
  real byte compare ([[project_type_vs_value_operators]]), not a pointer compare.
  It **first compares lengths** (`icmp eq` on the two `len`s); unequal lengths
  short-circuit to `false` without touching the bytes; equal lengths decide on
  `memcmp(lptr, rptr, len) == 0` (libc `memcmp`, imported the same way `concat`
  imports `memcpy` — static libc, no new floor leaf). Empty strings (`len 0`)
  compare equal for free (`memcmp(_, _, 0)` reads neither pointer). The `==` is
  **dispatched by operand value form** (manifest typing): each operand flows
  through the shared `emit_arg` value frame, so its Cranelift word count decides —
  **two words → String** (byte compare), **one word → scalar** (`Int` / variant
  tag → `icmp eq`, P2.1/P2.3 unchanged). Every String source is therefore a valid
  `==` operand: a **literal**, a **`String` param/local**, a **`+` concat** (S2),
  a **projected record `String` field** (P2.2), or an **indexed list `String`
  element** (P2.4). Wired through the desugared `Assert::equal(a, b, hint)` →
  `check(a == b, hint)`. **Codegen-only, and deliberately left so at LC4**
  (the `==` is synthesized inside the assert desugar, which is codegen's
  op-id-keyed tier — it did not fall out of the pass naturally, so it stays
  the documented codegen-transitional piece): the length-check + branch live
  in `ck_codegen::assert` (`emit_eq` / `emit_string_eq`), the `memcmp` import
  in `codegen::leaf` (the leaf module that outlived the deleted `concat.rs`).
  Out of frame: String ordering (`<`/`>`/`Ord`), other String methods, a general
  value-position `String !=`.

**`fn rec<N>` recursion (FS5.2, 2026-07-01) — compile-time landed, execution not.**
The `rec<N>` marker parses, the call-graph cycle check runs (every cycle must
declare a bound → **E0901**; a `rec<N>` on a non-recursive fn → **E0902**), and
the arena call-stack sizes to `frame × (N+1)` (`fib rec<10>` ⇒ 11 frames;
`ck_types::{analyze_recursion, deepest_chain_rec}`, wired in
`ck_driver::compile::recursion`, enforced in `compile_project_object`). **Not**
yet: *executing* recursion (needs the `match`/arithmetic run-path, R2) and the
runtime overflow trap `Panic::raise(StackOverflow)` (FS9).

**Not yet supported in bodies — the wall for larger apps:**
list / type-assert / nested `match` patterns at RUN time (payload destructuring
`Maybe::Some(x)`, `when` guards, and variant arms all RUN now — R2d + LC5;
irrefutable `let` destructuring — record + pure `[..rest]` — RUNS, R2c-cg) ·
`for` · ranges · lambdas · recursion *execution* (the `rec<N>` compile-time
story above is landed) · cross-module user calls · value-returning user
fns · **payload-union values across fn boundaries** (construction + `match`
destructure RUN at LC5 — mixed unions are tagged records; what remains is the
arg/return ABI, record-field/list-element embedding, and `==` —
`LowerError::PayloadValue`, needed by FS6's `MetaEvent`) · generic payload-union
*layouts* + named-payload variants (`LowerError::PayloadLayout`; generic **fn**
calls RUN now — LC6 stamps one copy per manifest instantiation on the `fn main`
path, and a generic call in an actor / test / mock **entry body** or a
cross-module template is an honest discovery error) ·
collection **mutation** / methods (`.append`/`map`/`len`; list literals
+ index-read land in P2.4) · using an effect
call's **return value** · non-`String`/`Int` values · explicit `return` ·
`send`/`receive` · multiple actors · supervision/restart ·
effect ops other than the stdout leaf. **`defer` / `trap` / `Panic::raise`
RUN (LC10, 2026-07-02):** the keyword is `trap` (`catch` renamed, never
shipped — decisions §0); defers run on both exits (normal tail, reverse
order + the raise-propagation path); a raise breaks the stack via the
error-return transform over the raise cell, dispatches into a matching
`trap` by error type, and an untrapped raise CRASHES the actor as a valid,
observed outcome (`ActorCrashed` + `Despawned{Crashed}` on the meta stream,
exit 101). Residue: three-arg raise cause, record payloads past the 32-byte
cell, may-raise calls in operand position, `trap` on unfactored paths
(test/mock/mem) — each an honest spanned `LowerError`.

**Also true today (important):**
- **`ckc run` / `ckc test` type-check the closure (A1) — and the lowering reads
  the results (LC1, 2026-07-02).** The run and test paths run the *same*
  `ck_types` cascade the single-file path runs, project-global over the whole
  closure (app + injected stdlib), **before** lowering: a
  type/effect/coherence/field error in an app-owned `fn` (run path) or `fn` +
  `test fn` (test path) surfaces as a rendered `FrontEnd` diagnostic and blocks
  the run — it is no longer a codegen "Unsupported" panic. The old caveat is
  closed: an actor's `spawn`-slot body is now checked too, through the new
  `ck_types::check_slot_body` public entry (the TY2-actor-extension sliver — a
  mechanical no-`FnDecl` walker over the slot body; the slot's declared `-> Ret`
  boundary is still not asserted, since slots have no lifted signature). And the
  results are no longer discarded: every run/test/actor/mem lowering site
  re-checks the exact HIR body it lowers against the project-global tables and
  hands the real `TypeckResults` to `ck_lower::lower_body{,_with}` — the Floor
  IR type side-table is real on those paths. The one surface still lowered
  untyped: mock op / `seed fn` / `state { }` initializer bodies (the A1 pass
  does not check mock members — no lifted signature, outer-frame resolution),
  documented in `compile/mock.rs`.
- **Provider resolution:** sole-impl **and** config-based multi-provider DI (E1).
  A sole `provides Log` (`StdoutLog` in the stdlib) resolves with no config. When
  an effect has **two+** providers in the closure, the driver consults the active
  environment's `config.{env}.ck` (default env `dev`) — a `config { Effect <-
  Provider }` binding breaks the tie; an absent/silent config is `E0504`, a
  binding to a non-provider is `E0505`. (Sole-impl apps like greeter still resolve
  without consulting config: greeter's `config.dev.ck` is present but unread.)
- **`ckc test` routes effect-parameter ops to the bundled `test { }` mock (E2).**
  When a `test fn` names an effect as a parameter (`test fn t(b: Beacon)`), the
  ops the test (transitively) calls on that effect dispatch to the effect's
  bundled `test { }` mock op fn — **not** to a production provider (`docs/effects.md`
  · "Mocks as parameters"). So a mocked effect needs no provider: an effect with
  no `provides` (an `E0503` in a run) resolves cleanly under test. The driver
  resolves each parameter effect's mock op fns (`ck_resolve::resolve_effect_mock_op_bodies`),
  lowers each as a user fn under a fresh `FnId`, and pre-binds `OpId → mock FnId`
  ahead of the provider tree-search in `dispatch::build_op_dispatch` (the E2
  binding source composing with E1's config tie-break). Mechanism only: collection
  mutation (E4) and mock ops that take parameters are later slices — a
  parameterised mock op is rejected here.
- **A mocked effect's `state { }` region is allocated, initialized, and READABLE
  (E3).** Each mocked effect parameter gets a per-instance state region laid out
  record-style (field size = value width, contiguous offsets — reusing
  `record.rs`'s static-frame writer), `ck_rt_alloc`ed in the arena at test entry,
  initialized from the `state { }` field initializers (a `List` field stores a
  buffer pointer word), with its base pointer stored into a per-effect **global
  handle** (`ck_mock_state_<effect>`, declared once and shared by every `test fn`
  that mocks the effect — P2.6; re-inited at each test's sequential entry, so state
  is fresh per test invocation with no bleed). It is then read
  two ways: in the **test
  body** via `param.field` (`s.count`, `s.items[0]`) and in a **mock op body** via
  a bare sibling ref (`count`, resolved to `LocalId(i)` = state-field index). No
  front-end change: `s.field` on an effect-typed param fail-softs to `Ty::Unknown`.
  Resolution stays in `ck_resolve` (`resolve_effect_mock_state`); layout / global /
  region-init / reads are `ck_lower`'s (`codegen/mock_state.rs`). The global handle
  is the base pointer E4 mutates through.
- **A mock op / `seed fn` MUTATES its state list field, and `seed fn`s EXECUTE
  (E4).** A `List` state field is now a mutable `(ptr, len)` header (`ptr` still
  first, so E3 reads are unchanged); `xs.append(e)` / `xs.clear()` method-call
  sugar (which resolved to `MethodCall` but did not lower) lowers to a new
  `floor_ir::ExprKind::ListMutate` (F1 classifies the interned method name — the
  driver supplies `append`/`clear` via `ck_lower::lower_body_with` + `ListMethods`,
  so codegen needs no interner). `.append` is **copy-grow** (a fresh
  `(len+1)*stride` arena buffer per append, `memcpy` the old bytes, store the new
  element, advance `ptr`+`len`) and **element-stride-generic** (stride read from
  the appended value's `value_width`, not hard-coded — E5 appends a record). The
  empty `[]` element type comes from the declared `List<T>` annotation (the driver
  lifts it), so an empty list still lays out. `seed fn`s lower like op fns (bare
  sibling state access) and run **once at test entry, after region init, before
  the test body** (`seed_keyword` / `mock_testing_model`: setup-only, never called
  by the test). Resolution stays in `ck_resolve` (`resolve_effect_mock_seed_bodies`).
  Gate: `tests/corpus/mock_mutate` + `ck_driver/tests/mock_mutate_run.rs`. Still
  the **growable interim** — no capacity amortization, no bounded `List<T,N>`
  static-N slot (shortcut C).
- **A mock op takes PARAMETERS, and a `List` field's RECORD element reads back
  (E5 — the greeter, Phase 2 DoD).** (1) A mock op `fn info(msg: String)` is
  lowered like an S1 user fn — its parameter types lifted off the signature
  (manifest) — and the effect call `Log::info("Hi, " + name)` threads its argument
  into `msg` (dispatch + arg-threading were already E2/`emit_user_call`). A mock op
  body is resolved with the `test { }` items bound as an outer frame first, so its
  own parameters start at `LocalId(item_count)`; the driver supplies that
  `param_base` so `ck_lower` binds `msg` above the state fields' locals
  (`entries` = `LocalId(0)`). (2) `entries: List<LogLine>` is a region list of
  **records**; `entries.append(LogLine { … })` rode E4's stride-generic append, and
  `l.entries[0].message` / `.level` now read back — the **driver** computes each
  `List<T>` field's element layout from the declared element type (`ck_types` + the
  interner's record / `data` tables) into an `ElemLayout` (`Scalar(Int|Str|Variant)`
  or `Record(fields)`), and `ck_lower` turns a record layout into contiguous field
  slots + a `try_emit_region_record_field` that computes `buffer + index*stride`,
  finds the named field, and loads it (a `String` field → `String ==` P2.5, a
  variant field → tag compare P2.3). Also: a **module-qualified variant path**
  `Log::LogLevel::Info` (three segments) now resolves to `Resolution::Variant` in
  `ck_resolve` (`paths.rs`), where it was previously deferred to `Unresolved`.
  Gate: `tests/corpus/greeter` + `ck_driver/tests/greeter_test_run.rs`. Out of
  frame: bounded `List<T,N>` static-N (shortcut C); nested-record / payload-variant
  record elements; multi-test mock-instance freshness.
- **`Log::info` writes the exact bytes, no trailing newline.**
- **Float literals + arithmetic RUN (plan_values A3, 2026-07-08):** a `FloatLit`
  (`3.14`, default `f64`; `::F32` pins the width) lowers via the one generic
  scalar-word path to a float `ConstVal::Float { bits, ty }` — the
  `lower.rs:331` `Float → Unsupported` is **retired**. Float `+ - * / == <` (and
  the other comparisons) fold to Cranelift `fadd`/`fsub`/`fmul`/`fdiv`/`fcmp` at
  the **primitive-op tier** — the SAME type-directed fold the integers use, into
  the ONE generic `ExprKind::ScalarOp { op, ty, a, b }` (B0: `ScalarBinOp` +
  `layout::ScalarTy`, one node for int and float alike), selected on the operand's
  float tag (no `match type_name`), **never a floor leaf** (the ISA stays pinned
  at 23; `fdiv` folds — unlike integer `/`). A tag-driven
  `ValueRepr::Float(ScalarTy)` joins the scalar-word vocabulary; codegen emits
  `f64` today (`f8`/`f16`/`f32` are representable but their byte-exact crossing is
  A4/A5). The op-fold moved to `ck_lower/src/lower/binop_lower.rs` and the
  scalar-tier vocabulary to `ck_lower/src/floor_ir/scalar.rs` (an architectural
  split under the R3 cap, no cap raise). Gate: `tests/corpus/float_arith` proves
  `2.0+2.0==4.0`, `4.0-1.5==2.5`, `3.0*0.5==1.5`, `1.0/4.0==0.25`, `0.25<1.0`
  (all exactly-representable dyadic) → **exit 42, freestanding** (5 296 B) via
  `ck_driver/tests/float_arith_run.rs`. Out of frame: precision (`f64<precision:
  N>` — A2), a float crossing a `fn`/actor boundary byte-exact (A5), and
  `Char`/`Bool` literal lowering.
- **Float WIDTH CONVERSION runs (plan_values A4, 2026-07-08):** the **coercion
  turbofish** `expr::T` (letter-led — §1b) converts a float from
  its source width to a different target width (`let n = a::f32` narrows the
  `f64` `a` to `f32`). Typing rides the existing value-turbofish path
  (`ck_types::value_turbofish::synth_local_ref`): a float local with a
  float-width coercion synthesizes as the **target** width, so `n == 12.0::f32` ties
  same-width — no invented `Convert` trait, no `as` cast. It lowers
  **type-directed** (source = the local's checked width, target = the reference's
  checked width; on `Primitive::is_float`, never a `match type_name`) to the
  generic scalar-tier `ExprKind::ScalarConvert` (B0), which codegen emits as a single Cranelift
  `fdemote` (narrow) / `fpromote` (widen) at the **primitive-op tier — no floor
  leaf** (ISA stays 23). A same-width `::same` coercion is an identity (folded away).
  Gate: `tests/corpus/float_convert` → **exit 42, freestanding** via
  `ck_driver/tests/float_convert_run.rs` (discriminates). *(A4's original gate
  narrowed the exactly-representable `12.0`/`0.5` and — with the lowercase-pin
  fallback bug — passed WITHOUT any conversion running; **A4c rewrote it** to a
  real precision-loss gate over the inexact `0.1`.)* Decomposed into
  `ck_codegen::value::emit_float_scalar` (no cap raise). **f8/f16 are an honest
  backend error** (deferred): `f32`/`f64` are the freestanding-native SSE widths;
  `f8` has no IEEE-8 machine type and `f16`'s x86 conversion needs soft-float
  libcalls a freestanding binary can't link. (An annotated run-path `let x: T =`
  is a separate pre-existing codegen gap — fails for `Int` too — so the gate uses
  manifest inference; the width comes from the literal default + turbofish.) Out
  of frame: a float crossing a `fn`/actor boundary byte-exact (A5).
- **f8 / f16 RUN as a lowered `f32` repr (plan_values A4b, 2026-07-08):** `f8`
  and `f16` are now REAL, **distinct** manifest types (`f8 is not f16 is not
  f32`, A1's `Primitive` distinctness) whose **machine repr is a lowered `f32`**
  (§3a lock — no IEEE-8 type, no `__truncsfhf2`/`__extendhfsf2` soft-float
  libcall a freestanding binary can't link; **memory efficiency is not a goal**,
  so an f8/f16 occupies a full 4-byte f32 slot). `ValueRepr::Float(ScalarTy::F8)`/
  `Float(ScalarTy::F16)` map to Cranelift **F32** (retiring A4's F8→I8 / F16→F16 and the
  deferred backend error): `ScalarTy::byte_width` is now the repr footprint
  (F8/F16/F32 = 4, F64 = 8), `value::clif_type` the one repr→Cranelift-type
  map (F8/F16/F32→F32, F64→F64), and `emit_float_const` emits an `f32const` for
  all three narrow widths. Literals + arithmetic ride the SAME native
  `fadd`/…/`fcmp` as f32; conversions are **type-directed on the repr footprint**
  — f8↔f16↔f32 fold to repr-identity **at lowering** (`convert_lower`: same
  `byte_width` ⇒ no `ScalarConvert`, no emitted op), f8/f16↔f64 emit one
  `fdemote`/`fpromote` over the f32 repr. **No new op kind, no floor leaf — ISA
  stays 23.** Gate: `tests/corpus/float_narrow` proves f8 `fadd`, f16 `fadd`,
  f8→f64 + f16→f64 `fpromote`, f64→f8 + f64→f16 `fdemote` (each against a pinned
  exactly-representable literal, distinct failure codes, discriminates) →
  **exit 42, freestanding** (5 392 B) with **no soft-float / undefined symbol**,
  via `ck_driver/tests/float_narrow_run.rs`. Caps NOT raised (the removal of
  `binding::float_ir_type` net-shrank `ck_codegen`). *(At A4b width pins were
  spelled uppercase and the lowercase float spellings in `float_convert`
  silently fell to the F64 default — a latent weak gate; **fixed by A4c below**.)*
  Out of frame: a float crossing a `fn`/actor boundary (A5 — the `fn` half
  since closed by A5a below; the actor half is A5b).
- **Lowercase scalar resolution + no silent F64 fallback (plan_values A4c,
  2026-07-08):** the fixed-width scalars are **lowercase-only canonical** —
  `f8`/`f16`/`f32`/`f64`, `i32`/`i64`, `u8`/`u16` (`docs/types.md`);
  `Int`/`Bool`/`Char` stay capitalized. `Primitive::from_name` resolves the
  lowercase spellings and **drops the uppercase** ones (no dual spellings),
  `Primitive::name` returns the canonical lowercase (round-trip preserved). This
  closes the two defects the A4/A4b `float_convert` weak gate hid: (1) a
  lowercase `::f32` coercion now really resolves — it used to lift to `Unknown` and,
  in `value_turbofish::synth_local_ref`, silently fold to the local's own width,
  so `12.0 == 12.0` passed with NO `fdemote`/`fpromote` emitted; (2) a
  value-turbofish pin resolving to **no type** is now a loud **E0739**, never a
  silent F64 default (a generic `::<T>` → `Ty::Var` and a nominal `::<Region>` →
  `Ty::Nominal` still resolve, unaffected). `float_convert` is **rewritten** to a
  real precision-loss gate: it round-trips `0.1` (INEXACT in f32) f64→f32→f64 and
  requires the equality to **break** (`b == 0.1` FALSE — the conversion is
  genuine) while an exact `0.5` round-trip stays TRUE — discriminating in both
  directions → **exit 42, freestanding**. Uppercase **scalar** pins migrated to
  lowercase across the corpus (`u8_roundtrip`, `float_narrow`, `primes*`,
  `bytes_roundtrip`, `Bytes.ck`, the `type Size = u16` fixtures, `8::i32`);
  nominal `::<Region>`, `::<Int>`, and generic `::<T>` untouched. **Pure
  resolution + gate rewrite — no codegen leaf; ISA stays 23; R3/R4 caps NOT
  raised.**
- **A float crosses a `fn` boundary as one scalar word (plan_values A5a,
  2026-07-08):** a float now crosses a user-`fn` boundary — **both as a param and
  as a return** — byte-exact. A float is ONE machine word (f64 = 8 bytes;
  f8/f16/f32 the lowered 4-byte f32 repr, A4b), so a float param/return is a
  **single-word crossing** (NOT the multi-word POD case — that is A6). The
  mechanism mirrors `Int`'s single-word crossing: the driver's **return-repr
  allow-set** (`is_scalar_return`, `ck_driver/src/user_fns.rs`) is **retired for
  floats** (a float return joins `Unit`/`Int`/floor-handle/union in frame), and the
  codegen ABI (`abi_types`, `ck_codegen/src/user_fn.rs`) maps a float param/return
  to its native float word through the **one repr law** (`value::repr_types`),
  **type-directed on the width — never a `match type_name`, never a floor leaf**.
  Arithmetic on a param (`x + x` where `x: f64`) folds to the native `fadd` (A3's
  tier) off the param's **declared** width — no extra wiring. Gate:
  `tests/corpus/float_fn_cross` — `id(x: f64) -> f64 { x }` round-trips a f64,
  `dbl { x + x }` returns `2·x`, `dblf32` proves the narrow f32 repr crosses too;
  each proven against a pinned exactly-representable literal → **exit 42,
  freestanding** (5 288 B, empty NEEDED, `nm -u` empty, no libc/`ck_rt`), via
  `ck_driver/tests/float_fn_cross_run.rs` (a `dbl → x` mutation discriminates to
  exit 2). **ISA stays 23; R3/R4 caps NOT raised.** Out of frame: a float crossing
  an **actor** boundary (A5b), and a multi-word POD crossing a `fn` (A6).

---

## 4. To write LARGER applications — the next slices

The canonical plan is **`docs/impl/runtime/README.md`** (the R-cascade). We
landed Foundation (F1–F4) + the smallest semantic vertical, then jumped ahead to
effects to reach `hello, world`. The "pure behavior" middle is what unlocks
real programs, roughly in this order:

1. **Bindings & control flow (R2):** `let`, blocks with multiple statements,
   `if`/`else`, `for`, `match` (decision tree), ranges. → variables, branching,
   loops. *This is the single biggest unlock.*
2. **Calls & recursion (R3):** user function application, call frames, lambdas
   (explicit captures), recursion-depth bounds. → real functions, not just
   intrinsic leaves.
3. **More value types:** records, `data`/variants, collections, and **using
   effect-call results** (the executor currently discards return values). →
   data modeling.
4. **Unhappy path (R4) + raise (R5):** typed errors + explicit `return`
   remain; **`trap` / `defer` / `Panic::raise` landed (LC10, 2026-07-02)** —
   raise breaks the stack, `trap` intercepts by type, an untrapped raise is
   an observed actor crash. → error handling.
5. **More real effects:** wire lowering targets for registered intrinsics beyond
   stdout (`Time::now` → `clock_gettime`, etc.), and add providers. → I/O.
6. **Type-checking in the run path:** ✅ **DONE (A1).** `ckc run` / `ckc test`
   run the full `ck_types` cascade project-global over the closure before
   codegen, so type/effect errors are `FrontEnd` diagnostics. Remaining sliver:
   an actor `spawn`-slot body itself (a non-`fn` slot `ck_types` has no public
   entry for yet) — its `fn` callees are checked.
7. **Later:** `send`/`receive` + multiple actors (R8), supervision (R9),
   config-based provider tie-break, the as-if optimizer (R10).

Each slice is "one new Floor IR form + one new Cranelift lowering + one gating
fixture." The pattern is established by the landed slices; mirror them.

**Practical advice for tomorrow:** the fastest path to "larger apps that
actually run" is **R2 (control flow + let) then R3 (user function calls)** —
with those, the executor stops being print-only. Until then, apps are limited to
sequences of string-printing effect calls.

---

## 5. Slice ledger (this session, on `master`)

| Commit | Slice |
|---|---|
| `53c8eb8` | **F1** Floor IR scaffold (`ck_lower`) |
| `b56a2f2` | **F2** Cranelift backend → native binary (exit code) |
| `563bfcc` | **F3** container scaffold (Alpine, bind-mount, `ckc run`) |
| `75f253a` | **F4** meta-stream wire (`emit_meta_event` + host reader) |
| `5df26b5` | **order-5a** compiled actor lifecycle on the file wire |
| `9f561b7` | **C2** provider table (effect → provider, resolve side) |
| `48ef9a0` | **intrinsic body form** `fn f() -> R = intrinsic` (closes Gap 3) |
| `c66bd21` | **Cleaf** `ck_rt_write_stdout` floor primitive |
| `3326afa` | **closure-routed run** (`ckc run <dir>`; helloWorld lifecycle) |
| `ee356f7` | **first stdout** (`fn main` calls intrinsic provider op + string) |
| `208643b` | **effect dispatch** (`Log::info` → sole provider's fn) |
| `8c7c769` | **actor behavior execution** — helloWorld prints `hello, world` |
| `5d6615f` / `abafc98` | `scripts/deploy.sh` / `scripts/clean.sh` |
| _(committed)_ | **S1** user function application with parameters — a `spawn` / `fn main` body calls a user `fn` that takes + uses parameters (transitive callee discovery in `ck_driver::user_fns`, per-fn Cranelift emit + `LocalId`→value slots + `Ref`-to-local arg path in `ck_lower::codegen::user_fn`; gating test `user_fn_call_run.rs` prints `world`). Non-recursive subset of the R3 cascade; recursion bounds still ⬜. Codegen `codegen.rs` split into `codegen/{strings,user_fn}.rs`; driver `compile.rs` split out `dispatch.rs` + `user_fns.rs`. |
| _(committed)_ | **S2** `String` `+` concatenation — `ckc run tests/corpus/greeter` prints `Hi, world`. New floor leaf `ck_rt::entry::ck_rt_alloc(n: usize) -> *mut u8` (interim host allocator, `std::alloc`, no `free`; M1/R8 supersedes it — one general primitive, reused by Phase 2 records/collections). Codegen `BinOp::Add`-over-`String` arm composes `ck_rt_alloc` + two libc `memcpy`s into a fresh `(ptr,len)` and threads the result as an argument (`codegen/concat.rs`, which also absorbed `emit_arg` to keep `codegen.rs` under the file-LoC cap). Gating runtime `#[test]` `greeter_concat_run.rs` (real corpus greeter, `Hi, world` + `Main` lifecycle) + two `ck_rt_alloc` unit tests. Integer `+` still `iadd`. |
| _(committed)_ | **P2.1** `test fn` execution + soft `Assert` — `ckc test <dir>` discovers, compiles, and runs a project's `test fn`s in the container, emitting the `TestStarted` / `AssertEvaluated` / `TestPassed`\|`TestFailed` observation triad; a harness (`ck_driver::harness`) reconciles pass/fail off the meta stream. New floor leaves `ck_rt::assert::{ck_rt_run_test, ck_rt_assert_check}` (soft assert = non-fatal meta observation, execution continues); `Assert::check`/`equal` lower in `ck_lower::codegen::assert` (equal desugars to `check(a == b, …)`); Int `==` → `icmp eq`. New crate deps: none. New/split files: `ck_rt/src/assert.rs`, `ck_lower/src/codegen/{assert,resolution,test_object}.rs` (codegen.rs split under the 809 cap), `ck_driver/src/{harness.rs, compile/mod.rs + compile/test_compile.rs}` (compile.rs → dir module). Gate: `tests/corpus/soft_asserts` + `ck_driver/tests/soft_assert_run.rs` (Docker). `MetaEvent` unchanged (`AssertEvaluated`/`Test*` already in the closed sum). |
| _(committed)_ | **P2.3** bare-variant `data` types — construction + equality + as a record field. A **bare** (no-payload) variant is its **tag**: its 0-based declaration index, one `i64` word, no header/GC (`arenas.md` max-of-cases collapsing to a tag). **Codegen-only, no new Floor IR node** — the front-end already resolves `T::Variant` to `Ref(Resolution::Variant(type_id))`. Construction → `iconst(tag)`; `==` → integer compare of tags (desugared `Assert::equal` emits `icmp eq` over the two scalar tags); a variant record field embeds the one tag word (`FieldRepr::Variant`, identical layout to `Int`). The driver settles the tag into a `VariantTags` map (`TypeId → i64`) off the new `Interner::variant_tags()` iterator and threads it through codegen alongside `IntrinsicTargets`/`OpDispatch` (`ck_lower/src/codegen/{resolution,record,concat,user_fn,test_object}.rs` + `codegen.rs`). New driver module `ck_driver/src/compile/maps.rs` (the two interner-derived codegen maps — `build_intrinsic_targets` moved there with `build_variant_tags` to keep `compile/mod.rs` under the 809 LoC cap). Gate: `tests/corpus/variants` + `ck_driver/tests/variants_run.rs` (Docker) — `Color::Red == Color::Red`, `Blue == Blue`, and a `Marker { color: Color, n: Int }` whose variant field projects back to `Green` with the trailing `Int` reading past the tag. Out of frame: payload-carrying variants, `match` (R2), turbofish variant slot, `String`-field equality (P2.5). |
| _(this slice)_ | **P2.4** lists — construction + index-read. A `[a, b, c]` / `[]` list literal builds an **arena-backed** element buffer (`ck_rt_alloc`, element **stride** = the element type's width — the same static-frame law records use) and `xs[i]` reads at `buffer + index * stride`; `xs[0].field` projects an indexed record element. The bootstrap list is a **growable interim** `(ptr, len, cap)` with `len = cap = count`, reclaimed **wholesale** with the actor arena (no header on the data, no GC — `arenas.md`); the static-N bounded slot lands with run-path type-checking. New Floor IR nodes `List` / `Index` (`ck_lower::floor_ir` + `lower.rs`); `ck_resolve` lowers `IndexExpr` → new `ck_hir::ExprKind::Index`, `ck_types::synth_index_at` types it to the receiver's element type. Emit in new `ck_lower::codegen::list`, reusing `codegen::record`'s extracted static-frame writers (`value_width` / `store_value_at` / `word_offset`, `FieldRepr`/`value_repr` made `pub(super)`; `emit_field_values` accepts an `Index` receiver); `emit_arg` / `emit_scalar_value` gained an `Index` arm; `concat::emit_alloc` made `pub(super)`. Gate: `tests/corpus/lists` + `ck_driver/tests/lists_run.rs` (Docker) — `[10, 20, 30][0] == 10`, `[…][2] == 30`, `[Point { x: 1, y: 2 }][0].y == 2`. Out of frame: list **mutation** (`.append`/`.clear`, P2.6), static-N sizing + bounds enforcement (run-path type-check), OOB behavior (`Panic::raise(IndexOutOfBounds)`, R5), list methods, `String`-element equality (P2.5). |
| _(this slice)_ | **P2.5** `String` `==` — byte-comparison equality between two `String` values (each a `(ptr, len)` pair, S2), so `Assert::equal` on strings works. **First compares lengths**, then `memcmp(lptr, rptr, len) == 0` (libc `memcmp`, imported like `concat`'s `memcpy` — static libc, **no new floor leaf, no new Floor IR node**); unequal lengths short-circuit `false`, empty strings compare equal without touching the pointers. The `==` is **dispatched by operand value form** (each operand flows through the shared `emit_arg` value frame — two words → `String` byte compare, one word → scalar `icmp eq`), so every String source is a valid operand: literal, param/local, `+` concat, projected record `String` field, indexed list `String` element. Codegen-only: `emit_eq` / `emit_string_eq` in `ck_lower::codegen::assert` (replacing the scalar-only `emit_equal`); `emit_memcmp` in `ck_lower::codegen::concat` beside `emit_memcpy`. Gate: `tests/corpus/string_eq` + `ck_driver/tests/string_eq_run.rs` (Docker) — `"hi" == "hi"` and `"Hi, " + "world" == "Hi, world"` pass, `"a" == "b"` fails non-fatally (both directions). **Also completed P2.4's missing `ck_types::synth_index_at`** — commit `6b2081e` shipped the `ExprKind::Index` call site without the method definition (the tree did not compile at HEAD); added it (walks both sub-exprs, types the read to the receiver's element type via `match_list::list_element_type`, now `pub(crate)`). Out of frame: String ordering (`<`/`>`/`Ord`), other String methods, value-position `String !=`. |
| _(committed)_ | **P2.2** records — construction + field projection. An inline `R { f: e }` builds into a Cranelift stack slot as **static frame layout** (`arenas.md`: size = sum of field sizes, offsets = running byte sum in field order, `Int`=8 / `String`=16, no header/GC/free); `r.field` loads at the field's offset. Reached through a **base pointer** (`stack_addr`), so the layout is arena-placeable later (swap for `ck_rt_alloc`). New Floor IR nodes `Record`/`FieldAccess` (`ck_lower::floor_ir` + `lower.rs`), layout/emit in new `ck_lower::codegen::record` (`emit_record_addr`/`emit_field_values`/`emit_scalar_value`); `Assert::equal`/`emit_arg` thread a projected field through (`assert.rs`/`concat.rs` gained the `locals` context). Gate: `tests/corpus/record_fields` + `ck_driver/tests/record_fields_run.rs` (Docker) — two `Int` fields project at offsets 0/8, and a trailing `Int` reads back past a 16-byte `String` field. `String`-field **equality** is P2.5. |
| _(this slice)_ | **A1** unify the compile pipeline — type-check the run/test path. `ckc run` / `ckc test` now run the **same** `ck_types` cascade the single-file path runs (signature lift + coherence / trait-method / field-type / field-rule / payload tables + `check_fn_body`), **project-global over the whole closure** (app + injected stdlib) and **before** lowering; the resolve-only fork (`TypeckResults::default()` straight into codegen) is gone. A type/effect/coherence/field error in an app-owned `fn` (run) or `fn` + `test fn` (test) is now a rendered `CompileError::FrontEnd` diagnostic (e.g. `E0722` return-surface mismatch) that blocks the run — not a codegen "Unsupported" panic. Integration-only: the driver **calls** `ck_types`' public API (`build_*` already take page iterators), it does not touch `ck_types`. New driver module `ck_driver/src/compile/typecheck.rs` (build project-global tables over an N-page closure + per-`fn` body check keyed by `FnId`/`bodies_by_fn`, never a positional cursor; stdlib-owned diagnostics filtered out, reconciled against their own `trap.md`) split out to keep `compile/mod.rs` under the 809 LoC cap; two call sites in `emit_app_actor` / `emit_app_fn_main` (`Surface::Run`) + one in `compile_tests_object` (`Surface::Tests`). Gate: every runtime `*_run.rs` + `corpus`/`check`/`conformance`/`execution`/`meta` green. Out of frame (residual): an actor `spawn`-slot body itself — a non-`fn` slot `ck_types` has no public check entry for yet (its `fn` callees **are** checked). |
| _(this slice)_ | **E1** config-based multi-provider DI (production path). When an interface effect has **two+** providers in the build closure, the driver consults the active environment's `config.{env}.ck` (default env `dev`) `Effect <- Provider` bindings to break the tie — the locked `project_provider_binding_config` algorithm (1→use, 2+→config, 0→error); sole-impl still resolves without consulting config (greeter unchanged). New driver module `ck_driver/src/config.rs` parses the `config { … }` bindings (loader-separate, like the `project.ck` manifest — config files are excluded from the module closure): tokenises through the lexer (comments/whitespace fall away) and records each `Ident <- Ident` window (`<-` lexes as `LAngle` + `Minus`). `dispatch::build_op_dispatch`'s `many =>` arm now consults the config: a binding to a candidate implementing the op resolves; absent/silent config is `E0504` (message refined; was "not implemented yet"); a binding naming a non-candidate is the new `E0505`. Config threaded `emit_app_{actor,fn_main}` → `resolve_dispatch` → `build_op_dispatch`; test path passes an empty config (mock routing is E2). Gate: `tests/corpus/config_di` (2-provider `Log`, `config.dev.ck: Log <- StdoutLog` → prints the configured `StdoutLog`'s line) + `tests/corpus/config_di_ambiguous` (same app, no config → `E0504`) via `ck_driver/tests/config_di_run.rs` (Docker for the positive run; the negative fails at compile-time DI, before the container); 5 dispatch-algorithm unit tests (config picks the named-not-first provider; absent/unbound → E0504; non-candidate/missing-op → E0505) + 4 config-parser unit tests. Out of frame: `--env`/`CK_ENV` selection (hard-coded `dev`), the `.env` values layer, `config.test.ck` (E2), provider/contract signature coherence. |
| _(this slice)_ | **E2** effect → bundled-mock dispatch (test path, **mechanism**). A `test fn` that names an effect as a parameter (`test fn t(b: Beacon)`) routes the ops it (transitively) calls on that effect to the effect's bundled `test { }` mock op fn — compile-time DI for tests (`docs/impl/runtime/R6-mocked-effects.md`; `docs/effects.md` · "Mocks as parameters"). So a mocked effect needs **no** production provider: `Beacon::ping` with no `provides Beacon` (an `E0503` in a run) resolves cleanly under test, and the mock's soft assert firing is the proof the op reached it. The driver reads each param's type-annotation head ident → resolves it to an effect, finds that effect's `EffectDecl` + `test { }` block across the closure, resolves its mock op bodies (new **public** `ck_resolve::resolve_effect_mock_op_bodies` — resolution stays in `ck_resolve`, the DI algorithm stays in the driver per split-by-responsibility), lowers each op fn to Floor IR as a user fn under a **fresh `FnId`** (`interner.alloc_fn`), and pre-binds `OpId → mock FnId`. `dispatch::build_op_dispatch` gained a `mock_bindings` source consulted **before** the provider tree-search (composing with E1: mock pre-empts sole-impl/config); codegen's `emit_effect` now routes a `Resolution::Op` whose dispatch target is a *user* fn (the mock) to `emit_user_call` (a provider-intrinsic op still falls through). New driver module `ck_driver/src/compile/mock.rs`; `LoweredUserFn` gained a per-fn `src` (a mock body indexes its own effect file's source, so the `DiscoveryCx` split its `'src` lifetime); the test path builds its own mock-aware dispatch (`resolve_test_dispatch`) so `compile/mod.rs`'s production `resolve_dispatch` stays unchanged and under the 809 LoC cap. Gate: `tests/corpus/mock_dispatch` (`effect Beacon` with an Assert-only mock, no provider; `test fn ping_dispatches(b: Beacon) { do_ping() }`) + `ck_driver/tests/mock_dispatch_run.rs` (Docker) — asserts `TestPassed { "ping_dispatches" }` and the mock's `AssertEvaluated { passed: true, hint: "beacon mock dispatched" }` (hint text lives only inside `fn ping`). Out of frame: mock-owned `state { }` (E3), mock op mutation `.append`/`.clear` (E4), **parameterised** mock ops (rejected today), the greeter's real `Log` mock (E5). Mock predicate uses `1 == 1` (the `icmp eq` soft-assert path; a bare `true` literal is a later codegen slice). |
| _(this slice)_ | **E3** mock-owned `state { }` region — allocate, initialize, and **READ** (no mutation). Each mocked effect parameter whose bundled `test { }` mock declares a `state { }` block gets a per-instance state region: laid out record-style (field size = value width, contiguous offsets, no header/GC — reusing `ck_lower`'s `record.rs` static-frame writer `store_value_at`/`value_width`/`word_offset`), `ck_rt_alloc`ed in the arena at test entry, initialized from the `state { }` field initializers, and its base pointer stored into a per-effect **global handle** (`ck_mock_state_<effect_id>`, a writable pointer-sized `Linkage::Local` data symbol) so every body that names the mock reaches the *same* region — the base pointer E4 mutates through. A **scalar** field stores its value words inline; a **`List`** field stores one buffer-pointer word (new `FieldRepr::ListPtr`), its buffer built exactly as a list literal (`super::list::emit_list_buffer`, now `pub(super)`), so `s.items[0]` reaches the buffer through the word (index-read extended to a region list-field receiver). The region is read **two ways**: (1) test body `param.field` (`s.count`, `s.items[0]`) — a projection off the region param through the handle (`record::emit_field_values` region arm); (2) mock op body bare sibling ref (`count`) — the resolver already binds the test-block state fields as `LocalId(i)` in declaration order above every op body, so `emit_arg` reads it through the handle. `Assert::check`'s `==` predicate now routes through the locals/region-aware `emit_eq` (was context-free `emit_value`, which could not read a local/region operand). **No front-end change needed**: `s.field` on an effect-typed param fail-softs to `Ty::Unknown` in `ck_types` (opaque receiver, silent), and an index on it likewise — so resolution + codegen carry it. Resolution stays in `ck_resolve` (new **public** `resolve_effect_mock_state`, parallel to `resolve_effect_mock_op_bodies`); layout / global / region-init / reads are `ck_lower`'s (new `codegen/mock_state.rs`). Driver: `mock.rs` collects each effect's state-field initializers (lowered to owned Floor IR bodies) + the test-fn param `LocalId` naming it + its op-fn ids into `MockStateData`; `test_compile.rs` threads them as codegen `MockStateInput`s (borrow pattern mirroring `user_fn_refs`). Gate: `tests/corpus/mock_state` (`effect Store` with an initialized `state { count: Int = 3, items: List<Int> = [10,20,30] }` mock; `test fn reads_mock_state(s: Store)`) + `ck_driver/tests/mock_state_run.rs` (Docker) — asserts `TestPassed { "reads_mock_state" }` and the three passing `AssertEvaluated` hints (op-body scalar read, test-body scalar read, test-body list-element read). Registered in `corpus.rs::RUNTIME_TESTED`. Out of frame (E4): `state`/collection mutation (`.append`/`.clear`), `seed fn` **execution** (mutates state), parameterised mock ops. |
| _(this slice)_ | **E4** mock-owned `state { }` **MUTATION** (`.append`/`.clear`) + **method-call-sugar lowering** + `seed fn` **execution**. (1) `receiver.append(e)` / `receiver.clear()` resolved to `ck_hir::ExprKind::MethodCall` but did not lower; F1 now classifies the interned method name into a new `floor_ir::ExprKind::ListMutate { receiver, method: ListMethod, args }`. The name→`ListMethod` decision needs the interner, which `ck_lower` lacks — so the driver interns `append`/`clear` and threads them via new `ck_lower::lower_body_with(hir, types, ListMethods)` (`lower_body` = the empty-set wrapper); every non-mock body lowers unchanged. (2) A `List` state field became a mutable **`(ptr, len)` header** (2 words; `ptr` stays first, so E3 index-reads are untouched). `.append` is **copy-grow** — `ck_rt_alloc((len+1)*stride)`, `memcpy` the old `len*stride` bytes (`emit_memcpy` made `pub(super)`), store the element at index `len` via the shared `store_value_at`, advance `ptr`+`len` — and **element-stride-generic** (stride = the appended value's `value_width`, *not* hard-coded, so E5's record element rides the same path); `.clear` resets `len` to 0. The empty-`[]` element `(stride, repr)` comes from the declared `List<T>` annotation (the driver lifts the first type-arg via `ck_types::lift_required_type_ref` into `MockField.elem`), so an empty list still lays out and reads back. (3) `seed fn`s resolve via new **public** `ck_resolve::resolve_effect_mock_seed_bodies`, lower like op fns (bare-sibling state access, `lower_body_with`) under fresh `FnId`s, and are **called once at test entry — after every region init, before the test body** (`emit_behavior_fn`), never by the test (`seed_keyword` / `mock_testing_model`). Codegen: `emit_list_mutate`/`emit_append`/`emit_clear` in `codegen/list.rs`; `field_list_header`/`ListHeader` + header-len init in `codegen/mock_state.rs`; `emit_effect` gained a `ListMutate` arm. Driver `mock.rs`: `lower_mock_seeds`/`lower_mock_helper`, `list_elem_ty`, `MockStateData.seed_fns` + `MockFieldData.elem`; `test_object.rs` `build_op_cx` includes seeds. Gate: `tests/corpus/mock_mutate` (`effect Bag` with `xs: List<Int> = []`, `fn add { xs.append(42) }`, `seed fn wipe { xs.clear() }`; `test fn appends_twice(b: Bag)`) + `ck_driver/tests/mock_mutate_run.rs` (Docker) — `TestPassed { "appends_twice" }` + two passing `AssertEvaluated` (`b.xs[0] == 42`, `b.xs[1] == 42`). Registered in `corpus.rs::RUNTIME_TESTED`. Still the **growable interim**: copy-grow reallocs every append (no capacity amortization), no bounded `List<T,N>` static-N slot (shortcut C); **record-element** read-back (`b.field[0].x` off a region list) is E5; parameterised mock ops/seeds still rejected. |
| _(this slice)_ | **E5** greeter integration — **Phase 2 Definition of Done**. Two pieces made the stdlib `Log` mock work end-to-end (`ckc test tests/corpus/greeter` → `greet_uses_the_name ... ok`). (1) **Parameterised mock op fns:** a mock op `fn info(msg: String)` is lowered like an S1 user fn — its param types lifted off the signature via `ck_types::lift_required_type_ref` (the E2 param-rejection removed) — and the effect call `Log::info("Hi, " + name)` threads its argument into `msg` (dispatch + `emit_user_call` arg-threading were already E2). A mock op body is resolved with the `test { }` items bound as an outer frame first, so its own parameters start at `LocalId(item_count)`; the driver computes that `param_base` (new `test_block_item_count`) and `ck_lower::codegen::user_fn::bind_params` binds param `i` to `LocalId(param_base + i)` (both `UserFn`/`LoweredUserFn` gained a `param_base`, `0` for ordinary callees). (2) **Record-element read-back off a region list:** `l.entries[0].message` / `.level` project fields of the `LogLine` record appended to the mock's owned `List<LogLine>` (the append rode E4's stride-generic path). Codegen has no record-type info and the `[]` init is empty, so the **driver** computes each `List<T>` field's element layout from the declared element type (interner record/`data` tables + `lift_required_type_ref`) into a new codegen-public `ElemLayout` (`Scalar(Int\|Str\|Variant)` / `Record(Vec<ElemField>)`); `MockField.elem` changed `Option<Ty>` → `Option<ElemLayout>`. `ck_lower` turns a record layout into contiguous field slots (`ListElem` now carries `ElemKind::{Scalar(FieldRepr), Record(Arc<[RecordSlot]>)}`) and a new `list::try_emit_region_record_field` computes `buffer + index*stride`, finds the named field, and loads its words — routed from `record::emit_field_values` before the inline-record path. A `String` field flows to `String ==` (P2.5), a variant field to a tag compare (P2.3). Split held: `ck_lower ↛ ck_resolve`, layout computation in the driver (`compile/mock.rs`), emit in `codegen/{list,record,mock_state}.rs`. **Supporting resolver fix:** a **module-qualified variant path** `Log::LogLevel::Info` (three segments) now resolves to `Resolution::Variant` in `ck_resolve` (`paths.rs::resolve_module_variant`, mirroring same-module `LogLevel::Info`) — previously deferred to `Unresolved`. Gate: `tests/corpus/greeter` + `ck_driver/tests/greeter_test_run.rs` (Docker) — `TestPassed { "greet_uses_the_name" }` + two passing `AssertEvaluated` (`"greets the given name"`, `"greeting is logged at Info level"`). Greeter keeps its (empty, front-end-clean) `trap.md` — its formal deletion + `RUNTIME_TESTED` wiring stays coupled to the helloWorld bookkeeping slice (`§6`) — with the trap.md prose now pointing at the new E5 gate. Out of frame: bounded `List<T,N>` static-N (shortcut C); nested-record / payload-variant record elements; multi-test mock-instance freshness. |
| _(this slice)_ | **R2c-fe** destructuring is a language primitive — front-end half. The HIR `StmtKind::Let { binder: Option<LocalId> }` became `Let { pattern: ck_hir::Pattern }` — the **same** `Pattern` a `match` arm binds (lowered through the shared `ck_resolve::lower::match_lower::lower_pattern`, now `pub(super)`). A destructuring `let` now **type-checks**: record destructure (`let Point { x, y } = p`), fixed-arity list (`let [a, b] = xs`), and rest (`let [head, ..rest] = xs`) flow each binder's type from the value's type (record field → declared field type via TY6 `record_field_id`/`field_type_of_id`; list element/rest via TY7's `bind_list_element_binders`; single-case variant payload via `match_check::process_pattern`). A `let` pattern must be **irrefutable** — the single-arm-exhaustiveness equivalence (`[pattern]` alone total over the value's type): tag-set forms drive through the new `match_check::single_arm_covers_all` (reusing the exhaustiveness core); lists take a structural arity-vs-bound / rest rule. A refutable `let` (multi-variant `data`-union pattern, or fixed-arity list whose arity ≠ the value's size bound) is the **new hard error E0731**, on the pattern's span, naming why it is refutable. `let x: T = e` (the `:T` parses as a `TypeAssert`) stays the annotated-binder form (irrefutable). New module `ck_types/src/let_pattern.rs` (+ `check_block.rs` dispatch, `diag::e0731`); the `ck_lower` HIR→Floor-IR adaptor extracts the simple-binder case (`Binder → Some`, else `None`) so R2a's simple-`let` runtime is preserved exactly and a destructuring `let` lowers to a `None` binder codegen rejects as `Unsupported` at run time — runtime destructure is **R2c-cg** (next). Gates: 8 `let_pattern` unit tests (list irrefutability) + 5 `tests/types/` goldens (`let_destructure_{record_binds,list_binds,exact_arity}`, `let_refutable_{multi_variant,list_arity}`); every runtime `*_run.rs` still green (simple `let` unchanged). |
| _(this slice)_ | **R2c-cg** runtime destructuring — the codegen half. An irrefutable destructuring `let` now RUNS. The Floor IR `StmtKind::Let { binder: Option<LocalId> }` became `Let { binding: LetBinding }` where `LetBinding = Simple(Option<LocalId>) \| Record(Vec<FieldBind>) \| RestList(LocalId)` and `FieldBind { field_name: Symbol, local: LocalId }` (the codegen-facing reduction; the full HIR `Pattern` never crosses into Floor IR). `ck_lower::lower` reduces the HIR pattern: `Binder → Simple(Some)`, pun record `Variant{subpatterns}` → `Record` (each binder's field name = its own interned binder name, looked up in a **driver-threaded per-`LocalId` binder-name slice** — the resolver's `LocalData.name`, since `ck_lower` has no interner), pure `[..rest]` `List` → `RestList`; every other shape → `Simple(None)` (codegen `Unsupported`, never a silent mis-bind). Codegen (`codegen/binding.rs`): `Record` materializes the inline-record RHS's frame once (`record::emit_record_addr`, no new allocation) then projects each field into its binder via the **new reusable `record::project_field`** primitive (extracted from `emit_field_values`; R2d reuses it for a matched variant's payload) — offsets correct **past a wide `String` field**; `RestList` aliases the list value's buffer-pointer word. Layout comes from the RHS literal's own fields (`plan_fields` made `pub(super)`, `FieldPlan` fields exposed) — a `let`-bound / projected-record RHS (needing driver-threaded record-type layout) stays `Unsupported`. Driver threads `local_binder_names` (new `compile/mod.rs` helper) into `ck_lower::lower_body_with` (4th arg; `lower_body` passes `&[]`). Gates: `let_destructure` + `let_destructure_wide` corpus apps (freestanding `-> Int` main, **exit 42**; the wide one destructures two `Int`s past a leading `String`) via `ck_driver/tests/let_destructure_run.rs`, registered in `RUNTIME_TESTED`; 4 `ck_lower` lowering unit tests over each `LetBinding` shape. Out of frame: `match`-arm payload destructure + `when` guards (R2d, reuses `project_field`); nested / renaming / list-element field patterns (`Unsupported`); `[..rest]` read-back through `rest[i]` (needs index-on-a-local-list; a list-literal RHS also pulls in `ck_rt_alloc`, so `[..rest]` can't yet link in a freestanding main — gated by a lowering unit test + noted). |
| _(prior slice)_ | **M-start** per-actor arena substrate (single-actor beginning of M1, landed early per owner directive; `docs/impl/memory-model/M1-arena-substrate.md`). New crate module `ck_rt::arena`: a per-actor bump arena (growable `Box<[u8]>` block-chain) installed by `ck_rt_run_actor` for the behavior's span and **reclaimed wholesale on despawn** (one drop, no per-object free). `ck_rt_alloc` retires the host `malloc` for the actor path — same C-ABI, only the backing swaps to arena-bump (codegen untouched); host `std::alloc` survives only as the `fn main` fallback. Two new closed `MetaEvent` variants — `ArenaHighWater { actor, bytes: u64 }` (measured peak) + `ArenaReclaimed { actor }` — wired through `ck_rt::wire` (tags 8/9, new `u64` field rule) and decoded host-side. Gating `#[test]` `arena_reclaim_run.rs` (real greeter: `ArenaHighWater` > 0 — observed **9 bytes** — and `ArenaReclaimed` fires; no leak across spawn/death); five lifecycle goldens updated to the 3+2 event stream + arena unit tests + wire round-trip. |
| _(this slice)_ | **LC1** typed Floor IR on the run path (the LC-cascade precondition; canonical row = repo-root `lowering.md` §4). Every run/test/actor/mem lowering site now hands `ck_lower::lower_body{,_with}` the **real** per-body `TypeckResults` instead of `TypeckResults::default()`: `typecheck_app_closure` returns the project-global `Tables`, and new lowering-site helpers `typecheck::{fn_body_types, slot_body_types}` re-run the body checker against them for the exact HIR body being lowered (diagnostics discarded — the gate already surfaced them). Sites threaded: `compile/mod.rs` (`emit_actor_entry`, both actor paths), `fn_main.rs` (`resolve_fn_main` + dispatched-provider lowering), `test_compile.rs` (test bodies), `user_fns.rs` (transitive callees), `mem.rs` (spawn + sizing). **Spawn-slot entry:** new public `ck_types::check_slot_body` (mechanical no-`FnDecl` walker; return boundary not asserted — no lifted slot signature) — wired into the A1 gate too, closing the TY2-actor-extension sliver. **Minimal `+` synthesis** (`check.rs::add_result`): `String + String → String`, `Int + Int → Int`, all else stays `Unknown` (full operator typing = TY4 traits) — required because the checker recorded `Unknown` for every `+`, which would have made the typed gate unmeetable; paired with an `ck_lower::arena` honesty fix (recorded fail-soft `Unknown` = untyped allocation, never "known non-String"). **Maps NOT retired:** `MemTypes` stays — an effect-op call (`Memory::load::<T>`) still types `Unknown` (effect-op signatures unlifted), so the side-table cannot answer the turbofish width; `VariantTags`/`MatchArmTags` are nominal interner facts (later LC slices). **Remaining untyped sliver:** mock op / seed / state-initializer bodies (A1 doesn't check mock members; documented in `compile/mock.rs`). Gate: greeter `--mem` → `calculated 16 bytes bounded [call_stack 16]` + `stack.call.1 String (bare String content)`, **no `UntypedAllocation`**; helloWorld unchanged (`0 bytes, fully bounded`); all `*_run.rs` + corpus green (binaries behavior-identical — codegen reads no Floor types yet). |
| _(this slice)_ | **LC2** Floor-core scalar spine (canonical row = repo-root `lowering.md` §4). The Floor IR is **no longer a near-identity rename of the HIR**: a `Body` is now a small CFG — `BlockData`s (params + straight-line stmts + exactly one `Terminator`: `Jump`/`Branch`/`Return`/`Trap`) over the expression arena — with a **primitive scalar tier**: `Const(imm)` (Int parsed / String escape-decoded **in the pass**; the value rides the node, never re-read from spans), `IntBinOp`-typed `IntOp` (1:1 Cranelift ops), direct `Call`. The pass (`ck_lower::lower`) now owns the scalar desugaring codegen used to hand-emit: literal folding, typed-scalar operator selection (`+` folds iff typed Int; `==` iff both operands Int/Bool — String `+`/`==` and every untyped-body operator stay the transitional `BinaryOp`), nested-block flattening, and the **scalar `match` → decision tree** (`lower/match_lower.rs`: scrutinee evaluated once into a synthetic local, `IntOp::Eq` compare + `Branch` per literal/variant arm, `when`-guard fall-through blocks, arm values merged through a **block param** — a synthetic local codegen binds like any local — and `Trap` on the impossible exhaustive fallthrough). The high-level `Match`/`Block` Floor nodes are **gone**; a payload `match` is an honest pass-level `LowerError` (`ckc: lowering failed: unsupported `match` … (LC5)`, same span as the old codegen error). `MatchArmTags` moved **into the pass** (`ck_lower::MatchArmTags`; the driver builds it from the HIR *before* lowering — `compile/maps.rs::build_match_arm_tags` — for `fn main` + its same-module callees; actor/test/mock paths thread an empty map, preserving their pre-LC2 failures) and its threading was deleted from every codegen emit signature. **`ck_codegen/src/match_expr.rs` DELETED**; codegen's walk is the mechanical `emit_cfg_body` (Floor block → Cranelift block, `Branch` → `brif`, `Jump` → `jump`, block params appended from the first jump's arg types, `Return` → the entry wrapper's `ReturnMode`); `mock_state.rs` split its layout tier to `mock_layout.rs`. Lowering is now **fallible** (`lower_body{,_with}` take `src` and return `Result<_, LowerError>`); every driver site threads + propagates. Transitional survivors (retire LC3–LC5): `Record`/`FieldAccess`/`List`/`Index`/`ListMutate`/String-`+` `BinaryOp` and their codegen modules, semantics untouched. Caps: `ck_lower` file cap 424→609 (the pass grew), fn cap 76→73 (tightened); `ck_codegen` file cap 694→677 and fn cap 75→73 (both ratcheted DOWN). Gate: all `*_run.rs` + corpus byte-identical (stdout/exit/meta); greeter `--mem` unchanged (16 B bounded [call_stack 16] + bare-String unbounded); fmt/clippy/architecture clean. |
| _(this slice)_ | **LC3** memory primitives + records + `with` (canonical row = repo-root `lowering.md` §4). The Floor IR gained the **memory primitive tier**: `FrameAlloc(size)` (the pass's explicit frame-local allocation decision — codegen maps it 1:1 to a Cranelift stack slot; the *arena* form stays an ordinary `Call` to `ck_rt_alloc`, only where codegen already called it), `Load { addr, offset, repr }`, `Store { addr, offset, value }`, `Offset { base, index, stride }` (in the vocabulary; first producer = LC4). The **pass** (`ck_lower/src/lower/record_lower.rs`) now desugars the whole record tier: construction → `FrameAlloc`-bound base local + per-field `Store`s; projection → `Load` at the field's offset; record destructure → per-binder `Load` `let`s (`LetBinding::Record` + `FieldBind` deleted from the IR); **`with`-update** → fresh frame + word-for-word copy + override `Store`s (copy-override; the `with` front-end — parser/HIR/TY6 — already existed). The **layout law moved to `ck_lower::layout`** (`ValueRepr`/`FieldSlot`/`RecordLayout`/`value_repr`/`value_width`/`plan_record_fields`): value-shape first (byte-identical to the old codegen `plan_fields`, so the untyped mock sliver plans exactly as before), LC1 types only enrich an undecidable local ref; the pass tracks per-local word widths + record layouts (`let p = R{…}; p.x` / `p with {…}` now run). **`ck_codegen/src/record.rs` DELETED** (519 LoC) and the record half of `binding.rs` too; the residual mechanical emit (scalar walk + `Load`/`Store`/`FrameAlloc`/`Offset` + the transitional list/mock `store_value_at`) lives in the new thin `value.rs`, and every remaining width user (`mock_state`, `mock_layout`, `list`, `call` `size_of`/`load<T>`) **imports** `ck_lower::layout` — codegen re-derives nothing. New `LowerError::{RecordLayout, UnknownField, Destructure}` (honest pass errors). New corpus stone `tests/corpus/with_update` (snake Rung-1): build → `with`-update past a `String` field → project back + prove the base untouched → **exit 42 freestanding** (8 992 B, `nm -u` empty, no NEEDED) via `with_update_run.rs`. Caps ratcheted: `ck_codegen` file 677→652 / fn 73→72, `ck_lower` file 609→549 / fn 73→71. Gates: all `*_run.rs` + corpus green (1140+ tests), record_fields/variants/let_destructure(_wide)/lists/greeter(run `stdlib_old` + test)/mock_* behavior-identical; greeter `--mem` unchanged (16 B bounded, bare-String unbounded, measured 9); fmt/clippy clean. |

| _(this slice)_ | **LC4** lists + index-read + String `+` through Floor-core primitives — **`ck_codegen/src/concat.rs` (the flagged `stdlib_is_the_interface` anti-pattern) DELETED** (282 LoC; canonical row = repo-root `lowering.md` §4). The Floor IR gained the LC4 tier: `Alloc { size }` (the pass's explicit **arena**-allocation decision — codegen maps it 1:1 to the one `call ck_rt_alloc(size)` it always emitted, the plan.md §4 scheduled interim until FS5-Arena; typed by the pass so the arena-footprint walk counts it exactly as it counted the old high-level nodes), `StrValue { ptr, len }` (the two-word String value assembled from component words), `LetBinding::StrPair` (split a String value into `ptr`/`len` scalar locals), and `ValueRepr::Byte` (the copy loop's `i8` load granularity). The **pass** now desugars: a list literal (`lower/list_lower.rs`) → `Alloc(count·stride)` bound to a buffer local + strided `Store`s (a record element stores per-field in place; stride by the shared `ck_lower::layout` law); `xs[i]` → `Offset` + `Load`; `xs[0].field` → `Load` at the field's planned offset; `let [..rest] = [..]` → a Simple bind of the buffer word; and a **String-typed `+`** (`lower/str_lower.rs`, trigger = the LC1 side-table, synthesis-only) → operand `StrPair` splits, `total = len_l + len_r`, `Alloc(total)` typed `String`, and **two CFG byte-copy loops** (`Offset`/`Load(Byte)`/`Store` with a `Branch`/`Jump` back-edge — the IR's first loops; freestanding-compatible, **no libc `memcpy` on the run path**) yielding `StrValue`. Codegen shrank to mechanics + the **narrowed mock residue** (the documented rule, `floor_ir.rs` docs): `List` survives only as a mock `state { }` initializer's bare root (the deterministic bare-root-body shape), `Index`/`FieldAccess` only over mock-region receivers, `Record` only as a mock `.append` argument, untyped `BinaryOp` only in the unchecked mock sliver, `ListMutate` whole — `list.rs` 429→352 (mock-region machinery only), `emit_arg` moved to `value.rs`, the three leaf imports (`ck_rt_alloc` / `memcpy` for `.append` copy-grow / `memcmp` for the assert `String ==`) to the new `leaf.rs`, the entry emitters split from `lib.rs` to `entry.rs`. **String `==` deliberately left codegen-transitional** (it is synthesized inside the `Assert::equal` desugar — codegen's op-id-keyed tier — so it did not fall out of the pass naturally; documented in the P2.5 bullet). New honest `LowerError::ListLayout`. Caps: `ck_codegen` file 652→585 (ratcheted DOWN), fn 72 held; `ck_lower` 549 / 71 held at the measured worst. Gates: all `*_run.rs` + corpus green (fmt/clippy/architecture clean, workspace exit 0); lists / string_eq (intentional pass+fail pattern) / greeter run (`Hi, world`) + test (`greet_uses_the_name ok`) + `--mem` **byte-identical** (16 B bounded [call_stack 16], bare-String unbounded, measured 9); every freestanding binary size **unchanged to the byte** (freestanding_main 4848, _mem 5072, _write 9000, _log 9040, with_update 8992); match_payload keeps its LC5 pass error. |
| _(this slice)_ | **LC5** payload variants + payload `match` through Floor-core primitives (canonical row = repo-root `lowering.md` §4; snake Rung-0 `match_payload` stone crossed). **Variants ARE records — the repr rule is per-UNION, decided from the declaration:** an all-bare union keeps the P2.3 immediate lone-tag word (bit-for-bit; `variants`/`match_variant`/`match_guard` unchanged); a union with ANY payload-carrying variant is a **tagged record** — word 0 = tag, then the payload slots, width = tag + max-of-cases (`arenas.md`) — for EVERY variant of it (`Maybe::None` takes the frame too, slots unused). Desugared **in the pass** as a composition of the existing LC3 primitives — **no new Floor IR node and ZERO `ck_codegen` changes** (the LC0 boundary held): construction `Maybe::Some(42)` (`lower/payload_lower.rs`, typed by the landed constructor-Fn synthesis) → `FrameAlloc(union size)` + `Store` tag@0 + per-payload `Store`s, value = the one-word frame base (binds, merges through match block params, re-matches); payload `match` (`lower/match_lower.rs`, new `ArmTest::Payload`) → arm test = tag `Load`@0 + `IntOp::Eq` `Branch` (the LC2 tree shape), matched arm binds each subpattern binder via a payload-slot `Load` (typed from TY7's `locals`); bare arms of mixed unions load the tag off the frame, `when`/wildcard/binder arms compose unchanged. **Threading: `MatchArmTags` RETIRED** into the richer `ck_lower::VariantFacts` (arm span→variant `TypeId` + variant→tag + mixed variant→`Option<VariantLayout>`; `lower/facts.rs`), built per-body by the driver (`compile/maps.rs::build_variant_facts`) from the interner `data_info` + the TY7 `PayloadTypeTable`; actor/test/mock paths thread an empty table (pre-LC5 honest failures preserved). **Honest scope-outs** (new spanned `LowerError`s, never a guessed layout): `PayloadLayout` — layouts cover monomorphic positional payloads of `Int`/`String`/all-bare-variant shape; a generic parent (LC6), named-payload variant, or nested payload union marks the whole union inexpressible; `PayloadValue` — a mixed-union value may not cross a call boundary (argument — also covers `Assert::equal`'s word compare), sit in a record field / list element (would alias the frame pointer), or be `==`/`!=`-compared (`equals_struct` later); user-fn RETURN stays blocked at discovery (non-scalar return). The arg/return ABI is the named residue FS6's `MetaEvent` needs. Caps: **all HELD** (`ck_lower` 549/71, `ck_codegen` 585/72 — the desugaring landed in new under-cap files; `lower_expr`'s variant arms extracted to `payload_lower::{lower_ref_expr,lower_call_expr}`). Gates: `tests/corpus/match_payload` (trap.md **deleted**, its promise fulfilled) → **exit 42 freestanding** (4 912 B, `nm -u` empty, no dynamic section) via new `match_payload_run.rs`, registered in `RUNTIME_TESTED` (`runtime_coverage_is_exhaustive` green); `match_variant` → 42 / `match_guard` → 43; every freestanding binary size **unchanged to the byte** (freestanding_main 4848, _mem 5072, _write 9000, _log 9040, with_update 8992); greeter run (`Hi, world`) + `--mem` **byte-identical** (16 B bounded [call_stack 16], bare-String unbounded, measured 9); 4 new pass goldens (`ck_lower/tests/lowering_payload.rs`); full workspace green (1151 passed, 0 failed; fmt/clippy/architecture clean). |
| _(this slice)_ | **LC6** monomorphization — generics in lowered bodies, as **deterministic template stamping** (canonical row = repo-root `lowering.md` §4; binding guardrails = `plan.md` §5 — NO unification/metavariables/solving, a generic decl is a CLOSED TEMPLATE, same source → same binary). **Back half (driver + pass):** the typecheck records each generic call's closed instantiation (`ck_types::TypeckResults::generic_insts`, keyed by the callee `ExprId`, filled by `synth_generic_call` from the turbofish — a symbolic caller-binder pin stays the caller's `Ty::Var`); the driver (`ck_driver::compile::mono`) walks each body's calls in HIR-arena order (deterministic — never a HashMap iteration), mints one stamped `FnId` per `(fn × concrete type-args)` tuple via `Interner::alloc_fn` (name `pick$Int`, informational; the stamp inherits the template's decl span — projection invariant), and threads the span-keyed `ck_lower::GenericStamps` into `lower_body_with` (the `VariantFacts` discipline: driver settles, pass reads); the pass retargets the call's callee `Ref` to the stamp (`payload_lower::lower_callee`). Discovery (`user_fns::collect_user_fns`) carries `Work::Stamp` items beside plain callees: a stamp lowers the template's ONE HIR body with the type args substituted throughout signature + results (`TypeckResults::substituted` / `ck_types::substitute_ty` — pure `Var`-rewrite, no re-check) and is emitted under its minted id (an ordinary `Linkage::Local` fn — **`ck_codegen` untouched**, the LC0 boundary held). Same-instantiation self-calls dedup on the `(fn, args)` key; cross-instantiation self-recursion = real error (direct detect + per-template cap 32). Scalar-return frame widened: an all-bare variant union returns as its one tag word (mixed unions stay discovery-blocked — LC5 ABI scope-out intact). **Front half (the owner's plan.md §5 lock, enacted):** **arguments never pin** — TY3's per-argument structural-match binding source REMOVED (`ck_types::generic_call` / `instantiate`; args are synthesized + checked post-substitution only); an unpinned generic call is a hard **E0706** per parameter (the `variant_ctor` precedent made uniform); **E0707 retired** (one positional source cannot conflict — `Conflict`/`BindingOrigin`/`close_var_chains` machinery deleted, `08-diagnostics.md` row marked retired, number not reused); goldens flipped (`infer_from_args` + `conflicting_bindings` → `args_never_pin`; `predicate_*`/`ord_stub`/`unsatisfied_predicate`/`variant_turbofish_pin` pin explicitly — TY4b hypothesis-discharge now rides the turbofish naming the caller's binder, `inner::<T>(x)`); the ONE corpus arg-pinned site fixed (`stdlib_old/Buffer.ck` → `Memory::store::<T>(slot, x)`); `inference.md` / TY3 / TY4 / `slices.md` reconciled with dated supersession notes. **Honest scope-outs** (real spanned errors): generic calls in actor / test / mock **entry bodies** (`the generic fn … was called without a monomorphized instantiation on this path`; discovered callees stamp on all paths — test compiles share one registry so shared instantiations emit once), cross-module templates, non-concrete instantiations. Caps: **all HELD** (`ck_lower` 549/71, `ck_codegen` 585/72, global 809 — `ck_types/lib.rs` back at exactly 809 after the `substitute_ty` seam moved into `instantiate.rs`; `resolve_fn_main`/`collect_user_fns` split under the R4 cap). Gates: new `tests/corpus/generic_id` (`RUNTIME_TESTED`) — `fn pick<T>(x: T) -> T` stamped at **Int** and a **bare-variant union** → **exit 42 freestanding** (5 024 B, no dynamic section, `nm -u` empty) via new `generic_id_run.rs`; two same-instantiation call sites share ONE `ck_user_fn_*` symbol; every `*_run.rs` + corpus green; freestanding sizes byte-identical (main 4848 / mem 5072 / write 9000 / log 9040 / with_update 8992 / match_payload 4912); greeter run + `--mem` byte-identical (16 B bounded [call_stack 16], bare-String unbounded, measured 9); fmt/clippy/architecture clean, full workspace green. |
| _(this slice)_ | **LC7** indirect-call ABI (canonical row = repo-root `lowering.md` §4) — the Floor-core **indirect-call tier**, no user-facing feature: `ExprKind::FuncAddr { func }` (materialize a function pointer — Cranelift `func_addr` against an emitted user fn's `FuncId`; an unknown fn is an honest `Unsupported`, never a dangling address), `ExprKind::CallIndirect { fn_ptr, sig, args }` (Cranelift `call_indirect` under the **declared** `IndirectSig` — param/ret word shapes in the `ValueRepr` value law, expanded through codegen's one shared `repr_types` law; a pointer carries no signature at runtime, so the declaration is the whole contract), and the **two-word closure value repr** `ValueRepr::Closure` = `(fn_ptr, env_ptr)` (`ck_lower::layout`, two pointer words — the shape LC8's closure conversion stores a converted lambda as). Emit is mechanical in the new thin `ck_codegen/src/indirect.rs` (value position requires the one declared result word; effect position discards — the FS7a behavior-call shape); dispatch arms added to `value::emit_scalar_value` + `emit_effect` only. **No pass-side producer yet** (LC8 is the first; `Supervisor.ck`'s call-compiled-behavior — FS7a — consumes exactly this pair), so the gate is **synthetic at the driver level**: `ck_driver/tests/call_indirect_run.rs` constructs the shape with the public `BodyBuilder` (the F2-golden discipline extended through the freestanding link + container): hoisted `beh(env, x) -> Int { Load(env, 0) + x }` called through `CallIndirect(FuncAddr(beh), [env_ptr, 32])` with `10` stored in the caller's `FrameAlloc`'d env frame — the LC8 closure calling convention `CallIndirect(fn_ptr, [env_ptr, …args])`, minus only the front-end. Gates: **exit 42 freestanding in the container** (4 936 B, no NEEDED, `nm -u` empty, no libc/`ck_rt` symbols); every existing `*_run.rs` + corpus untouched and green. Caps: `ck_lower` file cap ratcheted **DOWN 549 → 539** (adding the tier pushed `floor_ir.rs` over, so its statement tier — `Stmt`/`StmtKind`/`LetBinding` — split to `floor_ir/stmt.rs`, mirroring `floor_ir/builder.rs`; the crate's worst file is now `lower.rs` at 539); `ck_codegen` 585/72 and `ck_lower` fn 71 held (the emit landed in the under-cap `indirect.rs`). |
| _(this slice)_ | **LC10** `raise` + `defer` + `trap` — non-local control (canonical row = repo-root `lowering.md` §4; semantics OWNER-LOCKED, `decisions-error-and-type-model.md` §0: **the keyword is `trap`, the language never shipped `catch`**; an untrapped raise CRASHES the actor and that is a VALID outcome provided the supervisor observes it and the meta stream records why). **Mechanism (the pass's private choice): an error-return transform over one writable raise cell** (`ck_lower::raise_cell` — tag + error-name + hint + site-span words + a 32-byte payload area; new Floor node `RaiseSlot` = its address; no unwind tables, freestanding-honest). `Panic::raise(payload, hint)` stores the pending raise (tag written last) and the raising fn exits through its registered defers with a dummy return; every **sanctioned** call to a may-raise fn (stmt / `let` init / block tail — an operand position is a spanned `LowerError::RaiseCallPosition`) is followed by a pass-emitted tag check that walks the enclosing scopes newest-first: each `defer` runs, each `trap` tag-compares (wildcard `trap(_)`/`trap(e: _)` matches all; lexically-closest wins), a match jumps into the pre-created handler block (binder bound from the cell — a bare-variant word, or a record copied out under the driver-planned declaration-order frame), no match falls off the frame. **Front-end:** `catch` → `trap` renamed language-wide (lexer keyword + `SyntaxKind::Trap`/`TrapStmt`, parser, `ck_syntax` wrapper, resolver, HIR `StmtKind::Trap`, TY8e typing, E0725 text, goldens `trap_*.cktest`, corpus `calc`); **`defer` gained semantics end-to-end** (new HIR `StmtKind::Defer`, resolver lowering, TY synthesis); **TY8 sliver: the raise payload must `compose Error`** (same relation as the cause slot; new golden `raise_payload_not_error`); live stdlib gained `Panic.ck`. **Driver:** `compile/raise.rs` builds `RaiseFacts` (raise ops by name, transitive may-raise fn set over the resolved reference graph, per-type tag/name/shape facts — `ck_lower` still holds no interner) threaded via new `lower_body_full`; inert (bit-identical lowering) when the module never raises. **Boundary (codegen `raise.rs` + `ck_rt`):** entry wrappers of may-raise programs check the cell at `Return` — freestanding `fn main` writes `error: hint` to stderr and exits 101; libc `fn main` upcalls `ck_rt_main_crash`; an actor behavior upcalls `ck_rt_actor_crash`, and `ck_rt_run_actor` emits the new **`MetaEvent::ActorCrashed { actor, error, hint, site }` (wire tag 10)** before `ActorDespawned { Crashed }`, arena events still following, exit 101. **Honest scope-outs** (spanned `LowerError`s): three-arg raise cause (FS6), payloads past the cell area / mixed-union payloads (LC5 frame pointers) / generic payloads, record-shaped union trap binders, may-raise calls in operand position; `trap` on unfactored paths (test/mock/mem) keeps its pre-LC10 unsupported failure; effect-op provider dispatch is not in the may-raise graph (nothing dispatches to a raising provider yet). Caps: `ck_lower` 549→552 (the `RaiseSlot` vocabulary; the desugaring landed in new under-cap `lower/raise_{facts,lower,prop}.rs` + `lower/literals.rs` split), `ck_codegen` 585→586 (`UnitMainBody`'s crash-sink field; boundary emit in new `raise.rs`). Gates: `tests/corpus/defer_runs` → **exit 42 freestanding** (reverse-order proof `(1+20)*2`), `tests/corpus/raise_trap` → **exit 42 freestanding** (defer observed on the propagation path + trap-by-type conversion), `tests/corpus/raise_crash` → **exit 101** with the 6-event crash stream asserted (`raise_crash_run.rs`); all three in `RUNTIME_TESTED`; every existing `*_run.rs` + corpus + conformance green; greeter `--mem` unchanged; fmt/clippy/architecture clean. |

| _(this slice)_ | **FS5-Arena** — the bump arena as REAL CkLang, consumed by the compiler's `Alloc` (canonical rows = repo-root `plan.md` §3 row 8 + `stdlib.md` §8 FS5; the `lowering.md` §4 `Arena::alloc` seam is **CLOSED on the freestanding path** — HALVED HONESTLY: freestanding flipped, libc `ck_rt_alloc` retirement → FS8). **`Arena.ck` promoted into the live `stdlib/`** — real lowered CkLang, generic-free bootstrap shape (bounded-everything): `install()` = `Memory::os_acquire(65536)` + two header stores (word 0 cursor@16, word 1 capacity), `alloc(arena, bytes)` = header loads + bound-check `match` → `bump(arena, cursor, bytes)` (cursor store + `handle_at` = the carved block) or a REAL **`Panic::raise(OutOfMemory::Exhausted, …)`** through the LC10 machinery (`trait Error` + `data OutOfMemory composes Error` declared in-module). **Seam wiring:** the driver locates `Arena::{alloc, install}` in the closure (`compile/arena.rs`; `stdlib_old` has no `alloc` → every libc path lowers bit-identically) and arms the new Copy `ck_lower::ArenaFacts` through `lower_body_full` (9th fact table); the pass's new `lower/alloc_lower.rs` desugars every arena allocation (str_lower concat + list_lower buffer share it) into `Load(ArenaSlot)` — the new Floor node for the one writable pointer word **`ck_arena_cell`** (`ck_lower::arena_cell` law; the `ck_raise_cell` precedent; THE single-actor interim the FS7a supervisor will own per-actor) — + an ordinary **`Call(Arena::alloc, [base, size])`** + the LC10 post-call raise check (OOM propagates/traps like any raise); `Arena.ck` + its `bump` lower cross-module through the FS3 provider fixpoint **generalized** to arbitrary target sets (`lower_cross_module_fns`), now with per-module `RaiseFacts` (full `lower_body_full` instead of the bare `lower_body`) and per-module `Memory`-turbofish widths merged into the span-keyed FS4 `MemTypes`; the freestanding `ck_entry` prologue calls `Arena::install()` and stores the region base into the cell (`ck_codegen/src/arena.rs`, defined-on-first-touch) — **only when the program references `Arena::alloc`**, so non-allocating binaries are BYTE-IDENTICAL (4848/9000/9040/5072/8992/4912/5024 all unchanged). Codegen's `ExprKind::Alloc` arm (→ `ck_rt_alloc`) survives for the unarmed libc paths only — their `ArenaHighWater`/`ArenaReclaimed` events measure ck_rt's Rust arena, and flipping them now would falsify the meta stream; that half + the libc bare-`fn main` host-alloc fallback die at FS8. Caps: `ck_lower` file 540→545 (the `ArenaSlot` node + honest `Alloc` doc re-scope on the cap-tied `floor_ir.rs`; the desugaring in new under-cap files), `ck_codegen` 586 + both fn caps held (`try_emit_fn_main` split: `lower_support_fns`/`lower_arena_unit`). Gates: **`freestanding_concat` — the headline: FIRST runtime String construction freestanding** (`let s = "Hi, " + "ck"; Sys::write(1, s)` → prints `Hi, ck`, exit 0, **9584 B**, empty NEEDED, `nm -u` empty, `ck_arena_cell` present, NO `ck_rt` symbols) + **`arena_oom`** (12 runtime String doublings exhaust the fixed region → untrapped raise → stderr `OutOfMemory::Exhausted: <hint>`, **exit 101**, empty stdout — the raise broke the stack before the tail write), both `RUNTIME_TESTED` with `*_run.rs` gates; every existing `*_run.rs` + corpus green; greeter run/test/`--mem` byte-identical. |
| _(this slice)_ | **FS6** — the meta-stream wire framing as REAL CkLang (canonical rows = repo-root `plan.md` §3 row 9 + `stdlib.md` §8 FS6). **`Meta.ck` + `Meta.ckh` promoted into the live `stdlib/`**: `Meta::crashed(actor_id)` `openat`s the run's `meta.stream` (relative path against the container CWD — a new `docker exec -w`, since a freestanding binary has no libc `getenv` for `CK_META_STREAM`), frames one **`ActorCrashed`** record (wire tag 10) into an `mmap`'d `Region` with **`Memory::store::<Int>` word writes in strictly-increasing offset order** (the honest word-store encoding — no narrow-store primitive: each 8-byte store's low bytes are the field, its zero high bytes overwritten by the next store; the `MAP_ANONYMOUS` zero-fill covers the skipped-zero fields — timestamp, empty-string lengths, `site.file`), then ONE `Sys::write_bytes(fd, region, 37)`. The Rust `ck_rt::wire::frame` codec is unchanged and still serves the libc paths (dies at FS8); the host reader (`ck_driver::meta` / `ck_rt::wire::read_record`) is **UNCHANGED** — bit-compatibility is the contract. **New leaves:** `Sys::openat`(257, a per-op `Marshal::OpenAt` that passes the path `String`'s `ptr` only — the kernel reads a NUL-terminated C string, the trailing `\0` rides in the source literal) + `Sys::write_bytes`(1, `write` over a raw `Region` = one base-pointer word), added to `ck_codegen::resolution::syscall_spec` + the `ck_resolve` intrinsics registry (E0309). **Driver:** the `fn main` path now lowers **cross-module direct callees** (`cross_module_callees` → the generalized `lower_cross_module_fns` fixpoint, excluding the arena-wiring fns `lower_arena_unit` owns to avoid double-lowering), and marks a cross-module target `done` only after a successful lowering so a bodiless `.ckh` header decl no longer shadows its `.ck` impl body (the first non-intrinsic header/impl fn to lower cross-module). **Timestamp `0`** (unstamped — the reader already treats `0` as "no clock"; no `clock_gettime` this slice). Caps: all held (the FS6 discovery landed in `fn_main.rs`, ratcheted comments to stay under 809/80). Gates: **`tests/corpus/freestanding_crash_meta`** (`fn main { Meta::crashed(7) }`) → a **9040-byte** freestanding static ELF (empty NEEDED, `nm -u` empty, no `ck_rt`/libc symbols) whose `ActorCrashed` record the host decodes with the unchanged reader (actor `7`, site `{1,2}`), `RUNTIME_TESTED` + `LIVE_STDLIB_APPS` via `freestanding_crash_meta_run.rs`; every existing `*_run.rs` + corpus + reconcile green (fmt/clippy/architecture clean). **Residue (honest, deferred):** `error`/`hint` ship EMPTY (a runtime String→region byte copy the surface cannot yet spell); the emit is a direct `Meta::crashed` call in a normal `fn main`, NOT yet wired into the LC10 crash SINK (`ck_codegen::raise` still writes stderr — its interim note stands; FS6 supplies the `Meta.ck` path a later slice wires the sink to); a per-event fn, not the `MetaEvent` union (LC5 ABI residue). |
| _(this slice)_ | **FS7a** — `Supervisor.ck`: the single-actor lifecycle in CkLang, program-substrate half (canonical rows = repo-root `plan.md` §3 row 10 + `stdlib.md` §8 FS7a; meta events → FS7b). **`Supervisor.ck` promoted into the live `stdlib/`**: `fn run(behavior: Int)` = `Arena::install()` → `adopt(arena)` → `defer Memory::os_release(arena, capacity)` + `defer evict()` (LC10 teardown — the crash path reclaims too; capacity read from the region header word 1) → `dispatch(behavior)`. The behavior rides an **opaque `Int` handle** (fn-typed surface values are LC8's): the compiler passes the hoisted spawn body's `FuncAddr`, and `dispatch`/`adopt`/`evict` are `= intrinsic` **pass-desugared special forms** (new `ck_lower::SupervisorFacts` — the `ArenaFacts` twin, 10th `lower_body_full` table; `lower/supervisor_lower.rs`: `dispatch` → LC7 `CallIndirect(b, () -> Unit)` + the sanctioned post-call raise check, `adopt`/`evict` → `Store` on `ck_arena_cell`; registered in the E0309 registry, so `grep intrinsic` still enumerates the floor). **Zero new codegen machinery** — the desugared IR is what LC7/FS5 already emit (one mechanical `emit_arg` arm: a `FuncAddr` argument is one word). **Entry/link:** new `compile/supervisor.rs` — an `actor` app whose closure ships the live `Supervisor.ck` (+`Arena.ck`) hoists its spawn body as an ordinary user fn under a driver-minted `FnId` (the LC7 gate's shape) and emits a synthetic `ck_entry` Floor body `Supervisor::run(FuncAddr(behavior))` via `emit_fn_main_object_freestanding` → **`LinkMode::Freestanding` — the first freestanding actor**; the entry-prologue arena install is gone on this path (`run()` owns the lifecycle). The opt-in is the stdlib: default `stdlib_old` has no `Supervisor` → the libc actor path + full event stream bit-identical; `fn_main_is_freestanding` still falls back (e.g. `Assert::*` in a spawn). The seam facts ride a driver `SeamFacts` bundle (arena + supervisor) through every freestanding lowering site. **`Arena.ckh` added** (`install`/`alloc` public — `Supervisor::run`'s cross-module `Arena::install()` was E0302-private; `bump` stays private). Gates: **`tests/corpus/freestanding_actor`** (spawn RUNTIME-concats + `Sys::write`s — the allocation proves install/adopt preceded the behavior) → prints `actor ran`, **exit 0**, **9 592 B**, empty NEEDED, `nm -u` empty, NO `ck_rt` symbols (`ck_rt_run_actor` OFF this path), `ck_arena_cell` present, disassembly carries `mmap`(9) **and** `munmap`(11) on `run()`'s straight-line path (`freestanding_actor_run.rs`; `RUNTIME_TESTED` + `LIVE_STDLIB_APPS`); 3 `ck_lower` desugar goldens (`lowering_supervisor.rs`: armed CallIndirect + check, inert stays a plain Call, adopt/evict cell stores); every existing `*_run.rs` + corpus green. Honest interims, stated: NO lifecycle meta events freestanding (FS7b); crash boundary = the freestanding stderr sink, exit 101 (observed on `raise_crash --stdlib stdlib`, defers run); no LC6 stamps in spawn bodies (matches the libc actor path); an actor with no spawn body falls back to libc. |

| _(this slice)_ | **FS7b** — the freestanding actor's lifecycle + arena meta events through `Meta.ck` (canonical rows = repo-root `plan.md` §3 row 11 + `stdlib.md` §8 FS7b; the meta-substrate half of FS7a). **`Meta.ck` grew the per-event emit fns** — `spawned_root()`, `spawned(actor, parent)`, `despawned(actor, reason)`, `arena_high_water(actor, bytes)`, `arena_reclaimed(actor)`, `crashed_at(actor, file, start, end)` (`crashed` now delegates with FS6's synthetic `{0,1,2}` site) — each self-contained in the FS6 word-store framing (per-emit `openat` + `O_APPEND` so opens compose into one ordered stream — the CHOSEN fd design; the deferred `ck_meta_fd_cell` stays deferred, it would need a second writable cell + new special forms for ≤7 events; the scratch region is `os_release`d per emit, the fd is a documented bounded leak — no `close` leaf yet; closed at MA1.0, 2026-07-03 — `Sys::close`(3)). **`Supervisor.ck` emits them:** `run()` = spawn pair → install/adopt → `defer teardown(arena, capacity)` → dispatch; `teardown` reads the high water off the region's OWN header (cursor − 16 — the bump arena never frees, so the teardown cursor IS the measured peak), emits the exit's despawn pair, the high-water, then evict + wholesale release + the reclaim event — the libc `ck_rt_run_actor`'s exact event order on BOTH exits (the LC10 propagation walk runs the teardown on the crash path). **ONE new special form** `Supervisor::raise_word(offset)` (`= intrinsic`, E0309-registered; `SupervisorForm::RaiseWord`) desugars to `Load(RaiseSlot, offset)` — compile-time-constant, word-aligned, in-`raise_cell`-layout offsets only, else an honest `SupervisorShape` error: offset 0 = the pending tag (crash-vs-normal), 40/48/56 = the raise site, so the freestanding `ActorCrashed` carries the REAL raise span. **Zero codegen change** (the raise-cell `Load` is LC10's; the value-position `match` shape made `exit_events`/`crash_events` return a dummy `Int`, the Arena.ck precedent). The actor path's cross-module direct callees now compose through FS6's `cross_module_callees` (spawn body / providers / `Supervisor::run` → `Meta::*` ride the same fixpoint). Actor ids stay the libc pair (root 0, child 1 — `ck_rt::single_actor_lifecycle`), inlined until multi-actor. Gates: **`freestanding_actor_events_run.rs`** (3 tests) — the 5-event clean stream host-decoded by the UNCHANGED reader and asserted **field by field** (`ActorSpawned{0,"",None}` → `ActorSpawned{1,"",Some(0)}` → `Despawned{Normal}` → `ArenaHighWater{bytes>0}` (measured 10 = the concat) → `ArenaReclaimed`), the **shape diff against libc `helloWorld`** (same event-type sequence — the plural-lowerings meta-stream diff made real), and the **crash twin** (`raise_crash --stdlib stdlib` → 6 events in the libc crash order incl. the real raise-site span, stderr + exit 101 kept, high water honestly 0); + 2 new `ck_lower` `raise_word` goldens (`lowering_supervisor.rs`, now 5). All prior gates green — the libc paths are byte-identical (`stdlib_old` ships no `Supervisor`/`Meta` emit fns to arm); observed freestanding sizes: `freestanding_actor` 10 240 B, `helloWorld --stdlib stdlib` 10 000 B (grew by the emit fns — still low KB). Residue, declared: `kind`/`error`/`hint` strings EMPTY (a String→region byte copy needs a loop the freestanding surface lacks — `Memory::load/store::<u8>` deliberately NOT added as a dead sliver), timestamps `0` (unstamped), per-emit fd unclosed (closed at MA1.0, 2026-07-03), the bare-`fn main` freestanding crash still stderr-only (no supervisor teardown on that path; FS-test/FS8's). |
| _(this slice)_ | **FS-test** — the test floor in CkLang; `ckc test` freestanding (canonical rows = repo-root `plan.md` §3 row 12 + §2 row 4 + `stdlib.md` §8 FS-test). **`Test.ck` + `Test.ckh` + `Assert.ck` promoted into the live `stdlib/`** (+ `Supervisor.ckh`, exposing `dispatch`/`adopt`/`evict` so `Test.ck` COMPOSES the FS7a protocol instead of duplicating it): `Test::run_one(actor_id, name, behavior)` = per-test supervised sequential run — two `os_acquire`d per-test regions (head = the `TestFailed` record under construction + header words at the region tail; entries = wire-encoded `FailedAssert` accumulation) armed into the new two-word **`ck_test_cell`** (`ck_lower::test_cell`, `floor_ir::TestSlot` — the `ck_arena_cell` twin, ONE mechanical codegen arm `testcell.rs`), `Meta::test_started` (REAL name), fresh `Arena::install` + `Supervisor::adopt`, `dispatch`, `evict` + wholesale release, verdict off the per-test failed flag (`TestPassed`, or the accumulated `TestFailed` shipped as head + entries — two ordered `O_APPEND` writes framing ONE wire record). `Assert::soft_check(passed: Int, text, hint, site×3)` = the **retargeted assert sink**: codegen's assert tier still evaluates predicates + materializes text/site, but when the driver arms `AssertOps::target` the observation call swaps `ck_rt_assert_check` → the emitted CkLang fn (the `Alloc`→`Arena::alloc` precedent; fns deliberately NOT named `check`/`equal` — module items win path narrowing over the ambient ops). `Meta.ck` grew `test_started`/`test_passed`/`assert_evaluated` + TWO string forms `str_len`/`append_str` (`= intrinsic`, pass-desugared via the new `ck_lower::TestFacts` (11th `lower_body_full` table) to the LC4 `StrPair` split / byte-copy loop — **the String→region copy the FS6/FS7b residue declared impossible now exists**; test records carry real names/predicates/hints). Six special forms E0309-registered (`Meta::append_str|str_len`, `Test::arm|head|entries|disarm`). **Mocks freestanding:** the codegen-tier mock allocations (region init / list buffers / `.append` copy-grow / residual `Alloc`) gained an `alloc_target` retarget → `Arena::alloc` over the cell, and `memcpy`/`memcmp` swap for CFG byte loops when armed (`leaf.rs::emit_byte_copy`/`emit_bytes_eq`) — libc emission bit-identical (`None`). Driver: `compile_tests_object` → `(bytes, LinkMode)`; new `compile/testfloor.rs` locates the wiring, lowers tests with the ARMED seam (`lower_all_tests` parameterized — the libc path passes the inert default, provably identical), hoists behaviors, synthesizes the `run_one`-per-test entry (summed flags = suite exit), emits via new `ck_codegen::emit_tests_object_freestanding` (non-PIC; shared regions/op-fns exactly as libc). Gates: **`freestanding_test_run.rs`** — `soft_asserts --stdlib stdlib` → **10 136 B** freestanding (empty NEEDED, `nm -u` empty, no `ck_rt`/`memcpy`/`memcmp`/libc), exit 1, stream EVENT-IDENTICAL to libc incl. the `TestFailed` failed list (normalized ONLY on site `FileId` — closure-composition artifact; ts 0); **greeter** → `greet_uses_the_name ... ok`, exit 0, **14 944 B**, the `Log` mock region + `List<LogLine>` append over `Arena.ck`. Observed freestanding: mock_state 10 544 B, mock_mutate 10 472 B, mock_two_tests 10 560 B (2 tests), greeter_two_tests 15 256 B — all passing. Every libc gate green unchanged. Residue, declared: the `TestFailed` entries region is a fixed 4096 B bound; a raise escaping a test propagates to the entry boundary (stderr + 101) — tests assert, never raise. |

**Ratified design decision:** the `intrinsic` body form (a fn body may be the
reserved word `intrinsic`, meaning "this fn's body is the floor"; the lowering
target lives in a closed compiler registry, never in source). Canonical:
`docs/impl/stdlib-floor-gaps.md` §3 (Closed).

---

## 6. Known gaps / debt (tracked, not blocking)

- **Freestanding stdout (FS2, 2026-07-01):** ✅ a freestanding `fn main` can now
  `Sys::write` a **static string literal** to stdout via a **compiler-emitted
  syscall** — no libc, no `ck_rt`. `fn main() -> Unit { Sys::write(1, "…") }`
  lowers the literal to a **rodata** `(ptr, len)` and emits `call ck_syscall(1
  /*write nr*/, fd, ptr, len)` to the hand-asm trampoline (`crt/ck_start.s`, the
  sole `syscall` instruction). The per-OS syscall table
  (`ck_codegen::resolution::syscall_spec`, `Sys::write → 1`) is the second
  leaf kind beside the `ck_rt` symbol map; `Sys::write` is registered in the
  `ck_resolve` intrinsics registry, and `Sys.ck`/`Sys.ckh` are promoted into the
  **live** `tests/corpus/stdlib`. Observed binary: `tests/corpus/freestanding_write`
  prints `ck writes\n`, exits 0, **9000 bytes**, empty NEEDED, `nm -u` empty, no
  libc/`ck_rt` symbols. Gate `ck_driver/tests/freestanding_write_run.rs`.
  *(Static-literal-only until FS5-Arena, 2026-07-02 — runtime `String`
  construction now works freestanding: see the FS5-Arena bullet below.)*
- **Freestanding `Log::info` via a real CkLang provider (FS3, 2026-07-01):** ✅
  `fn main() -> Unit effect Log { Log::info("Hello, world") }` now runs
  **freestanding** — no libc, no `ck_rt`. `Log::info` dispatches to its sole
  provider `StdoutLog::info`, whose body is now **real CkLang** (`Sys::write(1,
  msg)`, the raw message) instead of `= intrinsic`, bottoming out in one
  compiler-emitted `write`(1) syscall. **Thin fork held:** the syscall-leaf emit
  moved into the shared intrinsic-call site (`ck_codegen::call`), and the
  freestanding entry reuses `user_fn::emit_user_fns` + `emit_effect` — the only
  freestanding-specific code is the `ck_entry` wrapper + the `-nostdlib` link. The
  driver lowers each dispatched CkLang provider fn cross-module as a user fn
  (`compile/fn_main.rs`); the `LinkMode` predicate is now durable ("freestanding
  iff every reachable intrinsic leaf is a syscall leaf, none a `ck_rt` symbol").
  **Promoted `Log.ck`/`Log.ckh` + the rewritten `StdoutLog.ck` into the live
  `tests/corpus/stdlib`** (they also stay, `= intrinsic`, in `stdlib_old` for the
  libc apps during the two-link-mode transition). Observed binary:
  `tests/corpus/freestanding_log` prints `Hello, world`, exits 0, **9040 bytes**,
  empty NEEDED, `nm -u` empty, no libc/`ck_rt` symbols (symbols: `ck_entry`,
  `ck_syscall`, `ck_user_fn_2` = `StdoutLog::info`). Gate
  `ck_driver/tests/freestanding_log_run.rs`. The formatted `[INFO] ` level prefix
  (needs `String::concat`) rides the operators arc, not this cascade.
- **Freestanding Memory floor (FS4, 2026-07-01):** ✅ a freestanding `-> Int`
  `fn main` **mmaps a region, stores then loads a value through the machine-op
  leaves, munmaps, and the loaded value is the exit code** — no libc, no `ck_rt`.
  `Memory::os_acquire` → `mmap`(9), `os_release` → `munmap`(11) via the
  `ck_syscall` trampoline (custom marshalling: anon private rw for mmap); the
  machine-op leaves `handle_at`/`load`/`store`/`size_of` lower to single Cranelift
  ops (`iadd`/`load`/`store`/`iconst`) — a THIRD leaf kind in the shared
  `ck_codegen::call`. `load<T>`/`size_of<T>` read `T` from a driver-built
  **turbofish→width map** (`MemTypes`, keyed by callee span; `T` read off the CST
  via new `ck_types::read_call_turbofish_type`, threaded like `VariantTags`). The
  round-trip holds the region as an **S1 fn parameter** (`roundtrip(r: Region)` —
  no `let`/R2), so both `handle_at(r, 0)`s hit the same address. Needed
  **value-returning user fns** (`UserFn.ret`, `emit_user_call_value`, floor
  newtype handle → one pointer word in `abi_types`) and the `-> Int` freestanding
  entry (returns the body value). **Errno:** the raw mmap result is returned;
  `-errno` detection + the OOM `Panic::raise` upcall is a deferred **FS9** gap
  (needs R2 branching). `Memory.ck`/`.ckh` (with `os_release` added) is **in both
  `stdlib/` and `stdlib_old/`** (identical) — `Buffer`/`StringBuf`/`Arena` in
  `stdlib_old` still consume `Memory::*`, so it is a dual presence (like
  Log/StdoutLog), not the clean single-consumer move the plan assumed. Observed
  binary: `tests/corpus/freestanding_mem` → **exit 42** (== stored value), empty
  NEEDED, `nm -u` empty, no libc/`ck_rt` symbols, **5072 bytes**. Gate
  `ck_driver/tests/freestanding_mem_run.rs`.
- **Binary size:** ✅ **strip landed** + ✅ **freestanding `fn main` (FS1).** The
  libc `cc` link passes `-s` (`ck_driver/src/link.rs`), stripping the symbol
  table + DWARF at link time — the emitted `helloWorld` (actor/libc) binary
  dropped **6,709,448 B (6.4 MB) → 2,180,576 B (2.1 MB)**. **FS1** then made the
  **`fn main` vehicle freestanding** (`stdlib.md` §7/§8): an empty
  `fn main() -> Unit {}` now links `cc -nostdlib -static -no-pie <obj>
  ck_start.o` — **no libc, no Rust std, no `ck_rt`** — via a hand-asm crt
  (`crt/ck_start.s`: `_start` + `ck_syscall`, assembled by `ck_driver/build.rs`).
  The observed freestanding no-op binary is **4,848 bytes** (empty `NEEDED`, no
  undefined symbols, no `ck_rt`/libc symbols) — three orders of magnitude under
  the 2.1 MB libc floor. The `ckc run`/`ckc test` reporter now prints
  `binary size: <N> bytes` so the contrast is visible. Link mode is chosen
  per-entry (`compile::LinkMode`): the actor path, the test path, and any
  *effectful* `fn main` body still take the libc + `ck_rt` link (stdout is FS2,
  arena FS5) until FS8 flips the actor path. *Still-open debt:* the libc-linked
  paths' ~2.1 MB is static glibc + Rust std (a fixed floor baseline), retired as
  the FS-cascade ports the floor to CkLang. Smaller path, in
  descending expected savings: **musl-static** (drops static glibc, the largest
  remaining chunk — plausibly to a few hundred KB); **`panic=abort`** (removes
  unwind tables — DESIGN-TOUCHY: R5's `Panic::raise` is specced on the system
  unwinder, so this is a separate decision, not a free win); **`opt-level="z"` /
  LTO / codegen-units** (a Cargo-profile tradeoff, likely tens–low-hundreds of
  KB); then a freestanding no-std floor (F3 doc flags `scratch` follow-up). None
  of these are implemented; each is its own slice.
- **Run reporter (honest timing, 2026-07-01):** the meta-wire record gained an
  8-byte LE **emit timestamp** envelope (nanoseconds since epoch, stamped in
  `ck_rt::emit`; `wire::read_record` now yields a `wire::Record { timestamp_nanos,
  event }` — see `docs/impl/runtime/03-meta-wire.md`). `ckc run` now reports
  **`app execution:`** = the floor's *observed* span (first `ActorSpawned` → last
  `ActorDespawned`, `ck_driver::meta::observed_app_runtime`), sub-millisecond for
  `helloWorld`, separately from **`container round-trip:`** (the `docker exec`
  wall-clock). The old single "finished execution in …" line conflated the two,
  reporting the ~27 ms round-trip as the program's runtime. The run path now also
  clears `meta.stream` before each exec so the observed span covers only that run.
  For a **bare `fn main`** app (no actor ⇒ no meta events ⇒ no observed span;
  in-container sub-10ms timing is unavailable — busybox `date` is seconds-only),
  `ckc run` since 2026-07-05 prints a clearly-marked host-side **estimate** —
  `app execution (exec-timed): ~…` = round-trip minus a no-op `docker exec`
  baseline measured adjacent to the app exec (`container::exec_baseline`),
  clamped to `< 1ms (below exec-timing noise)` when the result is negative or
  sub-millisecond — while the unqualified `app execution:` line remains
  meta-derived only and the actor path never pays the baseline exec.
- **Run-path type-checking:** ✅ **unified (A1) + threaded into lowering (LC1,
  2026-07-02).** `ckc run` / `ckc test` run the full `ck_types` cascade
  project-global over the closure before lowering; the resolve-only fork is gone
  (§3). The A1 residual sliver is closed: the actor `spawn`-slot body is checked
  through the new `ck_types::check_slot_body` entry (and the same results are
  what its lowering consumes). Remaining untyped sliver: mock op / seed /
  state-initializer bodies (unchecked by A1 — `compile/mock.rs` documents it).
- **Provider-fn privacy:** `ck_resolve::link` promotes **all** of a provider
  module's fns to public (works because `StdoutLog` is op-only; narrow to
  op-fns-only before providers gain private helpers).
- **Config provider selection** (`Effect <- Provider`): ✅ **landed (E1).** The
  driver parses the active environment's `config.{env}.ck` (default env `dev`) and
  consults its `Effect <- Provider` bindings to break a **two-or-more-provider**
  tie; sole-impl still resolves without config. Diagnostics: `E0504` (2+ providers,
  tie unbroken by config) / `E0505` (config names a non-provider). *Residual:* env
  selection is hard-coded to `dev` (a `ckc run --env` flag / `CK_ENV` is the
  documented extension point, `docs/configuration.md`); provider-vs-contract
  signature-coherence checking is still deferred; `config.test.ck` is out of scope
  (tests route through the interface mock — the **mechanism landed in E2**; see
  the effect-mock debt line below).
- **Effect mocks (E2 + E3 + E4 + E5):** ✅ **complete through the greeter
  integration** — mechanism + state read + state mutation + seed execution +
  parameterised mock ops + record-element read-back; the greeter `test fn` passes
  end-to-end (Phase 2 DoD). A `test fn`'s effect-parameter ops resolve + dispatch to
  the effect's bundled `test { }` mock op fn (E2); that mock's `state { }` region is
  allocated, initialized, and **readable** (E3); a mock op / `seed fn` **mutates** a
  `List` field via `.append`/`.clear` (E4); a **parameterised** mock op threads the
  effect call's argument into its parameter and a `List<Record>` field's elements
  read back off the region list (E5) — proven by `mock_dispatch`, `mock_state`,
  `mock_mutate`, **and `greeter_test_run`** runtime gates. **`.append`/`.clear`
  growth strategy = copy-grow** (no capacity amortization; the arena is reclaimed
  wholesale, so the old buffer is not freed): the **growable interim**, the bounded
  `List<T,N>` static-N slot + bounds enforcement a separate shortcut-C slice
  (run-path type-check). Cross-file note: a mock's op body indexes the effect's own
  file source (per-fn `LoweredUserFn.src`), so a multi-file effect/test split is
  supported by construction. *Still open (follow-ups, not blockers):* **`seed fn`s
  that take parameters** (still rejected — no use case); a general **bound-variable**
  list `.append` (not mock-owned state) needs a binding (R2); **nested-record /
  payload-carrying-variant** record elements (the read layout handles only scalar
  record fields today).
- **Shared test-object emission — multiple tests share fn code + mock state
  (P2.6, fixed).** Every `test fn` in an app compiles into ONE object. Previously
  each test re-emitted its reachable user fns + its bundled mock op fns + its
  mock-state region, so two tests that shared a user fn (`greet`) or dispatched to
  the same mock op (`Log::info`) — the greeter shape — re-emitted the same
  `ck_user_fn_<id>` / `ck_mock_state_<id>` symbol and Cranelift rejected the object
  (`Duplicate definition of identifier: ck_user_fn_28`). Now shared code is emitted
  **once**: each effect's mock is lowered a single time (stable [`FnId`]s, one
  region + `ck_mock_state_<effect>` handle per effect), the deduped union of every
  reachable user + mock op fn is declared/defined once, and one merged dispatch
  covers all bodies. Only the per-test behavior fn and its projecting param locals
  stay per test. **Isolation** comes not from per-test symbols but from re-init +
  sequential execution: `main` calls `ck_rt_run_test` one test at a time (one
  thread, fresh arena per test via `install`/`reclaim`), and each test's behavior
  re-inits its regions from the `state { }` initializers at its own entry — so the
  shared handle always addresses the running test's fresh region (state is fresh
  per invocation, no bleed; arena still reclaimed wholesale, no-GC unchanged).
  Changes: driver `test_compile.rs` (lower mocks per-effect via `mock.rs`'s
  `lower_effect_mock_shared`, union + dedup user fns, one merged dispatch, per-effect
  region inputs, per-test `TestMock`s) + codegen `test_object.rs` (`SharedTestArtifacts`,
  `TestFn.mocks`, emit shared code once, regions once keyed by effect); no `ck_types`
  change, `ck_lower ↛ ck_resolve` intact. Gates: `tests/corpus/mock_two_tests`
  (self-contained `Bag` effect: two tests share `store` + `Bag::push` + the region,
  each stores a distinct value and asserts its own `xs[0]`) +
  `mock_two_tests_run.rs`; and `tests/corpus/greeter_two_tests` (the exact user
  scenario: the greeter with two `Log` tests both calling `greet` → `Log::info`,
  reading back distinct captured lines) + `greeter_two_tests_run.rs`; both in
  `corpus.rs::RUNTIME_TESTED`. A bled region would flip one `xs[0]` / `entries[0]`
  assert to `passed: false`.
- **`Log` has no newline**; multiple `Log` sinks (`StderrLog`/`FileLog`) and the
  real provider matrix are not built (stdlib ships only `StdoutLog`).
- **Work-dir GC:** `/tmp/ck-work/<name>/` is not auto-collected (`clean.sh`
  handles it; F3 flagged auto-GC as open).
- **Arena substrate (slice M-start):** ✅ **single-actor arena-reclaim
  observability landed** — a real per-actor bump arena (`ck_rt::arena`),
  wholesale reclaim on despawn, and the `ArenaHighWater` / `ArenaReclaimed` meta
  events (greeter's observed peak: 9 bytes). ✅ **compile-time arena-size
  CALCULATION landed (FS5.0, 2026-07-01)** — `ck_types::arena_size` statically
  computes a type's / actor's bounded footprint from the interner type tables
  (record = Σ fields, variant/`data` = max cases + tag, `List<T,N>` = handle +
  N×stride, scalars fixed, widths reconciled with
  `ck_codegen::record::value_width`), with function-frame sizing (Σ locals)
  and the state region; recursion-depth (default 1) and mailbox (default 0) are
  named factors FS5.1 fills. **Honesty rule enforced**: an unbounded type (bare
  `String`, `List<T>` sans `N`, `Unknown`/generic/opaque/named-payload-variant/
  recursive) is reported as an unbounded component, **never a fabricated number**.
  77 exhaustive unit tests. **Reconcile invariant** (not yet exercised
  end-to-end): calculated `bounded_bytes ≥` runtime `ArenaHighWater` for a
  *fully-bounded* actor — greeter/helloWorld use bare `String` (growable interim)
  so they report unbounded components and are **not clean validation targets
  until `String<N>` lands**. ✅ **per-actor arena ASSEMBLY landed (FS5.1,
  2026-07-01)** — the "arena = entire size of everything" wiring on top of
  FS5.0: **body-allocation analysis** `ck_lower::arena::frame_alloc_footprint`
  (a fn's frame footprint = Σ of its arena allocations — the codegen `Record` /
  `List` / `String`-concat sites; a literal / scalar `+` / projection / call is
  NOT an allocation), the pure **deepest-call-chain** `ck_types::deepest_chain`
  (max-path Σ of frame bytes, not sum-of-all; unbounded collected graph-wide;
  DAG-only, cycle→`Recursive`), **synthetic** mailbox + capture factors
  (`Mailbox::bytes` / `ck_types::capture_size` — no `send`/lambdas yet, labelled
  SYNTHETIC + documented not-wired), and the **per-actor driver query**
  `ck_driver::compile::actor_arena_size(app, stdlib) -> ArenaSize`
  (`assemble_arena(state, stack, mailbox)`; **FS5's `--mem` consumes this** —
  the flag itself is still FS5). **Caveats:** recursion_depth = 1 (recursion is
  FS5.2), mailbox = 0, captures synthetic. **LC1 (2026-07-02) closed the untyped
  caveat:** the run/mem paths lower with the **real** per-body `TypeckResults`
  (the spawn slot through `ck_types::check_slot_body`), so an allocation sizes
  from its real type — helloWorld sizes to **0 bounded bytes** (its string is a
  `.rodata` literal, not an allocation), greeter to **bounded 16 (the concat's
  `String` handle) + unbounded `StringContent`**. `UntypedAllocation` (a missing
  entry OR a recorded fail-soft `Unknown` — both honest) remains only for the
  mock-body sliver A1 does not check.
  ✅ **`--mem` print-flag landed (FS5-mem, 2026-07-02)** — `ckc run`/`ckc test`
  `--mem` now prints, to stderr via `ck_driver::progress::arena_report`, the
  entry actor's **calculated** per-actor arena (this `actor_arena_size` query,
  not re-implemented) beside the run's **measured** `ArenaHighWater`
  (`run::measured_high_water[_in]` off the meta stream — a pure read, no new
  event). Honest by construction: an unbounded calculated size prints AS
  unbounded (component path + reason), never a fabricated number, and the report
  is **print only — NOT gated on the `calculated ≥ measured` reconcile
  invariant** (a bare `String` still sizes unbounded until `String<N>` —
  `stdlib.md` §9.4/§9.5). Observed (post-LC1): helloWorld → `calculated 0 bytes
  bounded (fully bounded)` / `measured 0 bytes`; greeter → `calculated 16 bytes
  bounded [call_stack 16]` + `unbounded: stack.call.1 String (bare String
  content)` / `measured 9 bytes` — the typed run path's real `String` size, no
  `UntypedAllocation`. Gate `ck_driver/tests/mem_report_run.rs` (end-to-end
  `ckc run greeter --mem`) + 5 `progress` renderer unit tests. *Still open:*
  FS5.2 (`fn rec<N>` recursion-depth) — typed run-path sizing landed (LC1);
  `send`/`Mailbox<Msg,N>` + closures becoming real; the
  **two-actor / `send`** no-leak case + what crosses arena boundaries (R8 / M4).
  ✅ **FS5-Arena landed (2026-07-02) — the `Arena.ck` half, HALVED HONESTLY:**
  `Arena.ck` is real lowered CkLang in the live `stdlib/` (a bump allocator
  over `Memory::os_acquire` + two header words, ONE fixed 65536-byte region,
  OOM = a REAL LC10 `Panic::raise(OutOfMemory::Exhausted)` — R11's upcall shape
  for this path, gated by `arena_oom` → stderr report + exit 101). On the
  **freestanding `fn main` path** the pass retargets every arena allocation to
  `Call(Arena::alloc)` over the one-word `ck_arena_cell` (the single-actor
  interim cell; FS7a's supervisor owns a per-actor arena instead) and the
  entry wrapper installs via `Arena::install()` — so the freestanding path no
  longer touches `ck_rt_alloc` OR the host-alloc fallback, and **runtime
  `String` construction works freestanding for the first time**
  (`freestanding_concat` → `Hi, ck`, 9 584 B, no `ck_rt` symbols). The **libc
  paths (actor / `ckc test` on `stdlib_old` — the live-stdlib test path went
  freestanding at FS-test) deliberately keep `ck_rt_alloc`** — their
  `ArenaHighWater`/`ArenaReclaimed` measurements come from ck_rt's Rust arena;
  flipping early would falsify the meta stream — and that half (plus the
  libc-linked bare-`fn main` host-alloc fallback) retires wholesale at FS8.
- **DoD bookkeeping still open:** retire `tests/corpus/helloWorld/trap.md` (its
  retirement condition is now met) and replace its retention rationale with a
  formal runtime `#[test]` asserting the lifecycle + the `hello, world` line.
- **The `f*` scalar family in `Primitive` + `ck_types` type-IR decomposition
  (plan_values A1, 2026-07-08):** ✅ `ck_types::Primitive` now carries the full
  float family `F8`/`F16`/`F32`/`F64` (was `F64` only), symmetric with the
  integer widths — distinct types with **no width coercion** between them.
  **Landed by decomposing the `ck_types` type IR**: `lib.rs` is now a thin
  **orchestrator** (mod decls + `pub use` only, 113 lines); `Primitive` / `Ty` /
  `assignable` / the supporting enums each own a file, and `Primitive`'s behavior
  lives **on the type** (`name` / `scalar_width` / `from_name` / `is_float` /
  `accepts_int_literal`) — the scattered free functions are **deleted**, so
  adding a scalar width is a **one-file edit**. The ~400 assignability tests
  moved to `tests/assignable.rs`; the family proof is `tests/float_family.rs`.
  **Front-end only: no float lowers yet** — a float literal is still
  `Unsupported` and `ValueRepr` has no float kind (deferred to plan_values **A3**
  to avoid dead code; an `// A3:` note marks the `ValueRepr` site). No new leaf —
  **floor ISA still 23**; R3/R4 file/fn caps unchanged (**no cap raise**).

---

## 7. Pointers

- **Runtime/slice plan:** `docs/impl/runtime/README.md` (the R-cascade — the
  authority on what to build next).
- **Lowering pipeline:** `docs/impl/lowering/README.md` + `00-`/`01-` mechanics.
- **Effects & providers:** `docs/effects.md` (resolution algorithm),
  `docs/modules.md` (provider modules), `docs/impl/resolution/C2-provider-table.md`.
- **The floor:** `docs/impl/runtime/04-the-floor.md`, `03-meta-wire.md`,
  `02-container-orchestration.md`; floor library = `src/rust/crates/ck_rt`.
- **Codegen seam to extend for larger apps:** `src/rust/crates/ck_codegen/src/lib.rs`
  (`emit_effect`, `emit_value`, `emit_intrinsic_call`) +
  `src/rust/crates/ck_driver/src/compile.rs` (entry selection, maps).
- **Quality gates:** `src/rust/crates/ck_driver/tests/architecture/main.rs` (R1–R4).
</content>
