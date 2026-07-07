# plan.md — remove `ck_rt`: CkLang runs itself, Rust only compiles

**Status:** ordering authority, owner-dictated 2026-07-02. This file fixes the
*order* of the remaining work across `docs/lowering.md` (the LC cascade — how
constructs lower) and `docs/stdlib.md` (the FS cascade — the CkLang lego blocks),
re-prioritized runtime-first. Those two docs keep their scopes ([`docs/lowering.md`
§"Scope divider"]: lowering/Floor-IR/codegen live there, the lego blocks live in
`docs/stdlib.md`); **this file owns only the sequence and the goal statement.**
`plan_snake.md` remains the corpus ladder on top.

> **LIVE POSITION (2026-07-05).** Rows 1–14b ✅. Row **14c (MA3)** is at
> checkpoint **MA3c-2b** — the scheduler kernel runs (`Scheduler::cycle`, floor
> ISA **23**); MA3c-0/1/2a/2b landed, **MA3c-3 (`send` lowering) is the one
> remaining checkpoint** before row 14c closes, then row **14d (MA4 → `counter`)**.
> Floor ISA leaf count is **23** (`floor_isa.rs`). All 14c work is on branch
> **`wip`**; **`master` is frozen at root `5a2806c`** (owner-requested, 2026-07-05).

> **ACTIVE WORK ORDER (2026-07-06).** The remaining work is split into per-subject
> plan files at the repo root, attacked in this order — everything except the
> raw-syscall seam is CkLang, Rust is only the compiler:
> 1. [plan_lowering_supervisor.md](plan_lowering_supervisor.md) — Supervisor as an
>    **actor** + `Bootstrap.ck` **source** (retire the hand-synthesized entry).
> 2. [plan_counter.md](plan_counter.md) — actor-to-actor `send` (MA3c-3 → MA4);
>    gate = `tests/corpus/counter` runs.
> 3. [plan_primes.md](plan_primes.md) — the sieve ~20× faster.
> 4. [plan_snake.md](plan_snake.md) — the North Star (the MMO snake server).

---

## 1. The goal (read this twice)

**Rust is involved in exactly one thing: compilation.** Everything that *runs*
is CkLang. There is no Rust runtime, no libc, no `ck_rt` — not for `ckc run`,
**and not for `ckc test`** (a test binary is not a special binary; a divergent
test link path is a divergent path we refuse to carry).

```
what runs                        what compiles
─────────────────────────       ─────────────────────────────
CkLang program                   Rust: ckc (lex → parse → resolve →
CkLang stdlib                          typecheck → HIR → Floor-core →
CkLang runtime floor:                  Cranelift → static ELF)
  Memory, Arena, String/Buffer,
  Meta (events), Supervisor,     Cranelift: MECHANICAL emission only —
  Test floor, Mailbox,             ~1:1 Floor-core primitive → machine op,
  Scheduler, Wire, …               easy to replace, non-intrusive
        │
        ▼
ONE seam: the syscall mapping    crt/ck_start.s: `_start` + `ck_syscall`
  CkLang fn → syscall number       (~9 instructions, the only asm)
        │
        ▼
the kernel
```

- **The only seam is a small mapping list, `CkLang function → sys function`.**
  It already exists and stays this shape: `docs/stdlib.md` §3's per-OS table
  `intrinsic name → SyscallSpec` (Linux x86-64: `Sys::write → 1`,
  `Sys::read → 0`, `Memory::os_acquire → mmap 9`, `os_release → munmap 11`,
  `Time::now → clock_gettime 228`, `Sys::exit → exit_group 231`; FS6 adds
  `openat 257`; MA1.0 adds `close 3`; the multi-actor scheduler adds
  `futex`/`epoll_*`; snake Rung 3 adds the socket five). The `syscall` instruction itself lives in exactly one
  reviewed hand-asm function (`ck_syscall`, decided `docs/stdlib.md` §6.1) because
  Cranelift cannot emit it. Nothing else is native.
- **Machine-op leaves are not a runtime.** `Memory::{load,store,handle_at,
  size_of}` and integer ops are single Cranelift instructions (`docs/stdlib.md` §2)
  — compiler output, not a linked dependency.
- **Cranelift must stay boring.** After the LC cascade, `ck_codegen` reads only
  Floor-core primitives (`docs/lowering.md` §2: "mechanical emit ONLY"); the ISA
  flags are set so Cranelift never sneaks in its own libcalls (`docs/stdlib.md`
  §4.6), and the FS link gate (`nm -u` empty) makes any leak a loud build
  failure. A backend this thin is *replaceable* — which is the point.
- **The endgame is self-hosting.** When every primitive below exists and
  something the size of snake runs on them, the compiler itself becomes just
  another CkLang program (files via `openat`/`read`, strings, collections,
  arenas — the same primitives). Nothing on this list is snake-specific by
  accident: it is the runtime a compiler needs too.

**Definition of done for this plan:** the `ck_rt` crate is **deleted** (with
`libck_rt.a` and `stdlib_old/`), every entry path (`fn main`, actor, `ckc
test`) links `-nostdlib -static` against `ck_start.o` only, and
`tests/corpus/counter` — a real multi-actor message-passing app — runs
freestanding with its full meta stream. One link mode. No escape hatch.

---

## 2. What `ck_rt` still does today (the deletion checklist)

Each row must be rewritten in CkLang over the seam before the crate can die.
(Sources: `docs/current-state.md` §2/§3; `docs/stdlib.md` §8/§9.6.)

| `ck_rt` responsibility (Rust today) | CkLang replacement | Blocking lowering slices |
|---|---|---|
| `ck_rt_alloc` — arena bump + wholesale reclaim | `Arena.ck` over `Memory` (FS5-Arena) — **RETIRED 2026-07-02 (FS8): every path allocates through the lowered CkLang `Arena.ck` (`Alloc` → `Call(Arena::alloc)`); the libc half died with the crate — an unarmed allocation is now an honest codegen error, and the arena meta events measure the CkLang arena everywhere** | LC3 (`with`) ✅, LC10 (OOM → `raise`) ✅ — LC6 not needed: the bootstrap `Arena.ck` is generic-free (fixed region, byte-count alloc) |
| `emit_meta_event` + wire framing + `/work/meta.stream` file | `Meta.ck` (FS6 + FS7b; `MetaEvent` is a payload variant) — **RETIRED FOR THE FREESTANDING PATH 2026-07-02 (FS7b): the lowered CkLang `Meta.ck` now frames the FULL single-actor event set** (`ActorSpawned` root/child, `ActorDespawned`, `ArenaHighWater`, `ArenaReclaimed`, `ActorCrashed` — with a real raise-site span via `crashed_at`), host-readable via the UNCHANGED reader and shape-identical to the libc stream (gated). Residue: `kind`/`error`/`hint` strings ship empty (the VALUES are missing — see §4), timestamp `0` (unstamped, no `clock_gettime`), per-event fns NOT the `MetaEvent` union (LC5 ABI residue), per-emit fd unclosed (no `close` leaf; closed at MA1.0, 2026-07-03); **`ck_rt`'s Rust `emit_meta_event` RETIRED 2026-07-02 (FS8) — deleted with the crate; `Meta.ck` is the sole emitter, the host reader relocated to the tiny `ck_wire` crate (read side + the executable wire spec its round-trip tests pin), and the last libc streams live on as checked-in goldens (`ck_driver/tests/goldens/*.meta`)** | LC4 (buffers/bytes), LC5 (payload variants) |
| supervisor: spawn → run behavior → despawn, arena install/reclaim | `Supervisor.ck` (FS7a) + lifecycle events (FS7b) — **FULLY CkLang FOR FREESTANDING 2026-07-02 (FS7a + FS7b): an actor app resolving against the live stdlib runs its whole lifecycle through the lowered `Supervisor.ck` FREESTANDING** (spawn = `Arena::install` + adopt the cell, run = LC7 `CallIndirect` on the hoisted spawn body, despawn = `defer`-driven evict + wholesale `munmap` — teardown runs on the crash path too, per LC10) **and emits the full 5-event lifecycle + arena stream (+ the crash pair) through `Meta.ck`, shape-identical to the libc actor's** (gated by the meta-stream diff, `freestanding_actor_events_run.rs` — since FS8 against the checked-in libc GOLDEN); **`ck_rt_run_actor` RETIRED 2026-07-02 (FS8) — deleted with the crate; `Supervisor.ck` is the ONE actor path (an actor with no `spawn` slot runs an empty behavior — the trivial lifecycle is supervisor-owned too)** | LC7 (call the compiled behavior indirectly) ✅, LC10 (teardown) ✅ |
| `ck_rt_run_test` + `ck_rt_assert_check` — test lifecycle, soft assert | `Test.ck` + `Assert.ck` (FS-test) — **RETIRED FOR THE FREESTANDING PATH 2026-07-02: `ckc test` against the live stdlib compiles a FREESTANDING test binary.** `Test::run_one` is the per-test supervised run (fresh `Arena::install` + adopt, `TestStarted` with the REAL name, `Supervisor::dispatch`, verdict off the per-test failed flag, evict + wholesale release); `Assert::soft_check` the retargeted observation sink (emits `AssertEvaluated` with real predicate/hint text, accumulates the wire-encoded `FailedAssert` entries for `TestFailed`, RETURNS — soft semantics preserved); both ride `Meta.ck`, which grew `append_str`/`str_len` — the String→region byte copy now EXISTS. Mocks work freestanding too (mock allocations retarget to `Arena::alloc` at the codegen tier; `memcpy`/`memcmp` swapped for CFG loops). **`ck_rt_run_test` + `ck_rt_assert_check` RETIRED 2026-07-02 (FS8) — deleted with the crate; the CkLang test floor is the ONE test path, its stream golden-diffed against the recorded libc run** | FS6 (assert/test events are meta events) ✅, FS7a (a test is a supervised run) ✅ |
| `ck_rt_write_stdout` | already CkLang (`StdoutLog.ck` → `Sys::write`, FS3 ✅) | — |
| host `std::alloc` fallback for bare `fn main` | **RETIRED 2026-07-02 (FS8)** — died with the crate (dead on freestanding since FS5-Arena; the libc-linked `fn main` that could still reach it no longer exists) | — |

---

## 3. The order (each row = one slice, one commit, 4 gates green)

Landed before this plan: LC0 ✅ (crate split — Cranelift already caged in
`ck_codegen`), LC1 ✅ (typed Floor IR), data-constructor typing ✅.

| # | Slice | What it unlocks (why this position) |
|---|---|---|
| 1 | **LC2** ✅ *(2026-07-02)* — Floor-core scalar spine (primitives + CFG; `match` → decision tree in the pass) | the primitive tier everything below desugars into |
| 2 | **LC3** ✅ *(2026-07-02)* — `Load`/`Store`/`Offset`/`FrameAlloc`; records + destructure + **`with`** through primitives (`record.rs` deleted; layout law → `ck_lower::layout`; gate: `corpus/with_update` → 42 freestanding) | `Arena.ck` / `Supervisor.ck` are written in `with`-updated records |
| 3 | **LC4** ✅ *(2026-07-02)* — lists + index + String `+` through primitives (`Alloc`/`Offset`/`Load`/`Store` + CFG byte-copy loops; **`concat.rs` died**, `list.rs` shrank to the mock residue; String `==` stays codegen's assert tier deliberately) | contiguous bytes: `Buffer`/`StringBuf`, wire framing |
| 4 | **LC5** ✅ *(2026-07-02)* — payload variants = tagged records (per-UNION repr: word 0 tag + max-of-cases payload frame; all-bare unions keep the P2.3 lone tag word); construction + payload `match` desugar in the pass as LC3-primitive compositions, **zero codegen change**; `MatchArmTags` retired into `ck_lower::VariantFacts` (gate: `corpus/match_payload` → **42 freestanding**, 4 912 B, `nm -u` empty). Honest scope-outs (spanned `LowerError`s): mixed-union values across call boundaries / in record fields / list elements / `==`; generic (LC6) + named-payload layouts | `MetaEvent`, mailbox messages, typed errors are all payload variants — the arg/return ABI they also need is the named residue |
| 5 | **LC6** ✅ *(2026-07-02)* — monomorphization: deterministic template stamping per §5 (driver enumerates `(fn × type-args)` off the typecheck's turbofish-pinned `generic_insts`, mints stamped `FnId`s, pass retargets callees via span-keyed `GenericStamps`; `ck_codegen` untouched). §5 enacted in the front-end too: **arguments never pin** — TY3's argument source removed, unpinned generic call = hard E0706, E0707 retired (gate: `corpus/generic_id` → **42 freestanding**, one template stamped at Int + a bare-variant union). Honest scope-outs: entry-body generics stamp on the `fn main` path only (actor/test/mock entry bodies error honestly); cross-instantiation self-recursion out | `Arena.ck`, `Buffer<T>`, `List<T,N>`, `Mailbox<Msg,N>` are generic |
| 6 | **LC7** ✅ *(2026-07-02)* — `FuncAddr` + `CallIndirect` primitives under an `IndirectSig`-declared signature + the two-word closure value repr (`ValueRepr::Closure` = `(fn_ptr, env_ptr)`); mechanical Cranelift `func_addr`/`call_indirect` emit (`ck_codegen/src/indirect.rs`); no user feature — synthetic driver-level gate (`call_indirect_run.rs`: hoisted behavior called through a pointer with an env frame → **42 freestanding in the container**) | the supervisor/scheduler call compiled behaviors through a pointer — the FS7a "call-compiled-behavior mechanism" (the gate's shape IS that call, minus the CkLang surface) |
| 7 | **LC10** ✅ *(2026-07-02)* — `raise` + `defer` + `trap` (semantics OWNER-LOCKED, decisions §0: the handler keyword is **`trap`** — `catch` never shipped; no trap → the actor CRASHES, a VALID outcome with the supervisor observing and the meta stream recording why — new `ActorCrashed` event, despawn `Crashed`, exit 101; `defer` runs on both exits). Mechanism (the pass's private choice): the **error-return transform over the raise cell** (`ck_lower::raise_cell` + `RaiseSlot`), not a teardown convention — no unwind tables freestanding. Gates: `defer_runs`/`raise_trap` → 42 freestanding, `raise_crash` → observed crash | `Arena.ck` OOM→`raise`, supervisor teardown, mmap `-errno` (FS9's mechanism) |
| 8 | **FS5-Arena** ✅ *(2026-07-02 — HALVED HONESTLY: freestanding flipped, libc scheduled)* — `Arena.ck` is real lowered CkLang in the live stdlib (bump over `Memory::os_acquire`+header words, fixed 65536-byte region, OOM = a REAL LC10 `Panic::raise(OutOfMemory::Exhausted)`); the pass retargets `Alloc` → `Call(Arena::alloc)` over the one-word `ck_arena_cell` (+ post-call raise check), the freestanding entry installs via `Arena::install()`. `ck_rt_alloc` is OFF the freestanding path (gate: `nm` shows no `ck_rt` symbol in an allocating binary) but NOT deleted — the libc paths keep it (their arena meta events measure ck_rt's arena) until FS8 | runtime `String` construction freestanding for the first time (`freestanding_concat` prints a runtime-built String, 9 584 B; `arena_oom` crashes exit 101 with the OOM report on stderr) |
| 9 | **FS6** ✅ *(2026-07-02)* — `Meta.ck`: `Sys::openat`(257) + `Sys::write_bytes`(1), length-prefixed `MetaEvent` framing in CkLang (`Memory::store` word writes, host-readable `ActorCrashed` record, bit-compatible with the unchanged reader). Residue: empty `error`/`hint` strings, timestamp `0`, per-event fn (not the union), crash-sink wiring deferred | the observability substrate; assert/test/lifecycle events ride it |
| 10 | **FS7a** ✅ *(2026-07-02)* — `Supervisor.ck`: single-actor spawn → behavior → despawn + arena install/reclaim, real lowered CkLang in the live `stdlib/`. The behavior rides an opaque `Int` handle (fn-typed values are LC8's): the compiler passes the hoisted spawn body's `FuncAddr`, and three `= intrinsic` special forms desugar in the pass (`SupervisorFacts`, the `Alloc`→`Call(Arena::alloc)` precedent) — `dispatch` → LC7 `CallIndirect` + the post-call raise check, `adopt`/`evict` → `ck_arena_cell` stores; teardown (evict + wholesale `munmap`, capacity read from the region header) rides `defer`, so a crashing behavior still reclaims before the boundary reports (exit 101). An actor app + the live stdlib links `Freestanding` (gate: `corpus/freestanding_actor` → prints via a runtime concat, exit 0, 9 592 B, `nm -u` empty, no `ck_rt`, mmap+munmap in the disassembly); the default `stdlib_old` actor path (libc + full event stream) is bit-identical. NO meta events on the freestanding path yet — FS7b's half | the program-substrate half of the floor |
| 11 | **FS7b** ✅ *(2026-07-02)* — the 5-event lifecycle + arena events emitted via `Meta.ck`: `Meta.ck` grew per-event emit fns (spawned_root/spawned/despawned/arena_high_water/arena_reclaimed/crashed_at — FS6's word-store framing, per-emit `openat`+`O_APPEND`, scratch region released), `Supervisor.ck`'s `run`/`defer teardown` emits them in the libc floor's exact order on BOTH exits (high water = the region header's cursor − 16, measured; crash-vs-normal + the REAL raise-site span read via the ONE new special form `raise_word(const offset)` → `Load(RaiseSlot, offset)`, zero codegen change), and the actor path composes cross-module callees through FS6's `cross_module_callees`. Gate: `freestanding_actor_events_run.rs` — the 5-event stream field-by-field, **shape-diffed equal to libc `helloWorld`'s** (the plural-lowerings meta-stream diff made real), + the 6-event crash twin (real site span, stderr + 101 kept). Residue: `kind`/`error`/`hint` empty, timestamps 0, per-emit fd unclosed (closed at MA1.0, 2026-07-03) — declared, never faked | meta-substrate half; the meta-stream diff gate for FS8 |
| 12 | **FS-test** ✅ *(2026-07-02)* — `Test.ck`/`Assert.ck` in the live stdlib: the emitted entry calls `Test::run_one(actor_id, name, FuncAddr(test body))` per `test fn` (sequential ids from 1 — the libc recorder's — and the REAL name as a folded `Str` const), summing failure flags as the suite exit; `Assert::soft_check` is the codegen assert tier's retargeted sink (the tier still evaluates predicates + materializes text/site; only the observation call swaps off `ck_rt_assert_check`); the per-test state rides the two-word `ck_test_cell` + two `os_acquire`d regions (head record + wire-encoded failed entries — `Test.ck`'s documented region law); `Meta.ck` grew `test_started`/`test_passed`/`assert_evaluated` + the `append_str`/`str_len` special forms (the LC4 byte-copy loop reused, closing the "no String→region copy in surface CkLang" residue mechanically). Mocks freestanding: codegen-tier `Arena::alloc` retarget + CFG byte copy/compare loops replace `ck_rt_alloc`/`memcpy`/`memcmp` when armed. Gates (`freestanding_test_run.rs`): `soft_asserts` freestanding — 10 136 B, `nm -u` empty, no `ck_rt`/libc symbols, suite exit 1, stream EVENT-IDENTICAL to the libc run incl. the failed-entry list (normalized only on the site `FileId`, a closure-composition artifact; timestamps 0 per the FS6 law); **the greeter** — `greet_uses_the_name ... ok`, exit 0, 14 944 B freestanding, the `Log` mock's region + `List<LogLine>` append over `Arena.ck`, stream event-identical | kills the last divergent link path; mocks/regions compile in-binary over the CkLang arena |
| 13 | **FS8** ✅ *(2026-07-02)* — flipped **all** entry paths to `-nostdlib + ck_start.o` (ONE link mode: `LinkMode`/`find_floor_lib`/the `cc -static + libck_rt.a` link fn deleted; single-file `fn main` and the `-> Int` literal entry emit freestanding too; a single-file `actor` is an honest "run the project directory" error); **deleted the `ck_rt` crate** (workspace member + 6 source files, ~2 300 LoC), `libck_rt.a` from the build/deploy, and `tests/corpus/stdlib_old/` (23 files) wholesale. Host-side wire decoding relocated to the tiny **`ck_wire`** crate (event model + codec; the write half stays as the executable wire spec). The libc-vs-freestanding diff gates converted to **checked-in goldens** (`ck_driver/tests/goldens/*.meta` — raw wire bytes of the last real libc runs, captured in the same working tree that deleted them): the meta-stream contract stays a real assertion, never a tautology | **THE GOAL — MET:** `ckc run tests/corpus/helloWorld` on the DEFAULT stdlib → 10 000-byte freestanding ELF, `hello, world`, the full 5-event stream golden-shape-diffed; greeter `run` (`Hi, world`, 10 312 B) *and* `test` (`greet_uses_the_name ok`, 14 944 B) on the DEFAULT path (gates: `fs8_default_run.rs`, `freestanding_test_run.rs`); no libc/std/`ck_rt` symbols anywhere (`cargo tree` ck_rt-free, `nm -u` empty); `noop`/`assertions` upgraded from the in-memory model to REAL container runs |
| 14a | **MA1 · the missing primitives — loops + byte width** *(design fully closed: `docs/decisions/decisions-scheduler-model.md` — cooperative FIFO, per-state writer, run-to-completion CONFIRMED, mailbox-full = RAISE, loops/tick/park decided)*: (1) **`for` + `while<N>` loops** (LC9's loop half pulled forward; owner 2026-07-02: recursion-only is not enough): `for` over a bounded range/collection, `while<N>` with a declared bound — the iterative twin of `rec<N>`; NO unbounded loop exists (indefinite execution = a scheduled actor, never a spin); front-end + CFG back-edge lowering (LC2 blocks) — **front-end LANDED at MA1.1 (2026-07-03; + MA1.1b: `while` re-homed as a block-bodied STATEMENT beside `for` — closing `}` terminates, no `;`, the slice-22 expression production retired)**: `while<N>` bound = mandatory grammar (`WhileBound` node, bare `while` = hard E0123, E0124/E0125 malformed-bound), HIR `While`/`For`/`Range` nodes (bound CARRIED for MA1.2), `for` binder rides the `let` Pattern rules (E0731), typecheck synthesis-only (E0732 condition-not-Bool, E0733 not-iterable, E0734 endpoint-not-Int, E0735 range-outside-for; iterable scope = `List<T,N>` or manifest-Int range, deliberately no Range type), a loop reaching the pass = spanned `LowerError::LoopUnsupported` — the LOWERING is MA1.2, and **`while<N>` LANDED at MA1.2a (2026-07-03)**: LC2 back-edged CFG + the ENFORCED runtime bound (guard counter vs N; exceeded → the live stdlib's `Bounds::exceeded`, a REAL `Panic::raise(IterationBound::Exceeded, …)` — the bounded-everything family beside OOM/StackOverflow) + the §4 sizing multiplier (alloc-factor side-table, condition ×(N+1), nested multiply); gates `while_bound` (exit 42 freestanding) + `while_bound_exceeded` (observed 101 crash); **`for` LANDED at MA1.2b (2026-07-03)**: literal-endpoint ranges (static trip count = the sizing factor; exclusive/inclusive) + LIST LITERALS (static count, strided element loads into the binder) — both statically bounded, no runtime guard; dynamic-length list iteration = the honest `LowerError::ForIterable` (see the §4 residue bullet); gate `for_loop` (range 10 + list 32 → exit 42 freestanding). **Item (1) of this row is COMPLETE**; (2) **recursion EXECUTION** gated — **✅ LANDED at MA1.3 (2026-07-03)**: `fib_runs` (pulled from Rung 1) EXECUTES — `rec<10> fib`'s double self-call exits 55 freestanding (5 000 B); it WAS a gate, not a feature (user-fn discovery already cycle-safe on self-calls, the compiled self-call an ordinary local `call`; FS5.2 built parse/check/size); runtime depth overflow stays FS9's deferred StackOverflow raise — the declared `while<N>`-enforces-vs-`rec<N>` asymmetry; (3) **`Memory::load/store::<u8>`** — the third machine-op width (FS4 pattern) — **✅ LANDED at MA1.4 (2026-07-03), spelled `U8`** (the `U16` precedent — `Primitive::U8` joins the provisional fixed-width set; NO new inference, plan §5 held): `load::<U8>` = `uload8` zero-extended into the word, `store::<U8>` = `istore8` (one byte, neighbors untouched), `size_of::<U8>` = 1; value literals pin (`42::<U8>`; the pass's literal reader learned to stop at a pin); gate `u8_roundtrip` — BOTH widths proven by full-width `==` (exit codes truncate to 8 bits, so arithmetic alone cannot see a word-smear) → exit 42 freestanding; (4) **`Bytes.ck` in PURE CkLang** — **✅ LANDED at MA1.5 (2026-07-03; a+b)**: `Bytes::copy` = a `while<65536>` (enforced ceiling = one region's capacity — a longer copy RAISES) of `::<U8>` loads/stores over a memory-held cursor, promoted into the live stdlib with the TWO String ABI-word selection leaves `of_str`/`str_len` (the `size_of` tier — pure word selection, declared in the pinned floor ISA, never hidden); **`Meta.ck`'s `append_str`/`str_len` REWRITTEN as real CkLang over `Bytes.ck`** and the pass special forms REMOVED from the registry + `TestFacts`; every meta-stream golden BYTE-IDENTICAL after the rewrite (the gates prove it — no re-bless); gate `bytes_roundtrip` (exit 42 freestanding, stop-at-len + String-sourced runtime-length copy). **THE ROW'S CLOSING SENTENCE IS THE STATE**: the only pass special forms left are the irreducible floor ISA — cells (`Test::arm/head/entries/disarm`, `Supervisor::adopt/evict`), `dispatch`, `raise_word`, the `Memory::load` machine-op tier, the syscall leaves, and the `Bytes` ABI-word pair — 20 leaves, PINNED as an error-level gate (`ck_driver/tests/floor_isa.rs`) + the docs/stdlib.md §2 floor-ISA table. **ROW 14a FULLY COMPLETE (items 1–4 ✅, 2026-07-03).** | `for`/`while<N>` corpus stones (exit-code loops); `fib_runs` executes; `Bytes::copy` round-trips; Meta.ck streams byte-identical after the rewrite (goldens prove it) |
| 14b | **MA2 · messages can exist — union-ABI copy + `send`/`receive` front-end** (one agent, two checkpoint commits — the LC6/LC7 pattern): first the **union-ABI sliver** — **✅ LANDED at MA2a (2026-07-03)**: a payload-union value crosses a USER-FN call boundary **by copy** both ways — the arg copies into a fresh caller-side frame (the callee owns its copy, never an alias), the return copies into the ARENA (the caller-outliving space String results ride; the callee frame dies at return) — one-word pointer ABI unchanged, zero codegen; the discovery return gate admits unions; REMAINING LC5 scope-outs (still real spanned `PayloadValue` errors, each gated): effect-OP args (`Assert::equal` word-compare), record fields / list elements (alias), `==` (`equals_struct`), nested payloads; gate `union_copy` (construct → pass → match+reconstruct → return → match → exit 42 freestanding) + 3 pass goldens (copy shape, arena return, op-arg still rejected); then the **front-end** — receive slots parse fully — **✅ the parse half LANDED at MA2b (2026-07-03)**: `ReceiveSlot ::= receive GenericArgs ( Pattern ) ReturnType? EffectClause? Block` (the fn-shaped-slot tail, slice-7 helpers reused, no new codes); snake `World.ck`'s trap block ratcheted **38 → 5 lines** (the E0110 + 34-line E0105 cascade unfired; 2 new honest E0036 on the body's bare-assignment statements) via the reconciler, never hand-shrunk. **Send/receive TYPING — ✅ LANDED at MA2c (2026-07-03), row 14b COMPLETE**: the manifest actor-reference value type `Ty::Actor` (an annotation naming a declared actor — `w: World`, the mock-as-parameter surface — lifts to `Actor<World>`; renders per docs/actors.md; identity-only, no inference, plan §5 held), the driver-built **receive-set table** (`build_receive_sets`: actor → lifted `receive<T>` message `Ty`s, the `PayloadTypeTable` builder shape), the **`.send` arm** ahead of TY5's trait tables (`target.send(msg)` types `Unit` iff `typeof(msg)` is assignable to some receive-set entry; miss = new **E0736**, per-error doc + fixture golden; opaque-`sender` sends unchecked by design — fire-and-forget replies), and the **seeded-binder receive-body checker** (`check_receive_body`: the message binder seeded from the declared `receive<T>`, the ambient `sender` bound by the resolver + seeded `Actor<_>` — counter/todo `sender` E0301s RATCHETED out via the reconciler). Sends still do NOT lower — the honest spanned `LowerError::SendUnsupported` ("MA3's slice"), proven live by `ckc run tests/corpus/send_pending` + its gate (`send_pending_run.rs`); actor-reference CREATION is the declared gap (`Type::spawn()` does not even parse — `spawn` is a keyword the parser rejects after `::`; MA4's slice) | union-copy corpus stone round-trips; type goldens (well-typed send / E0736 / receive-binder / sender-reply); `snake/trap.md` shrinks; an honest "send does not lower yet" error fires live |
| 14c | **MA3 · `Mailbox.ck` + `Scheduler.ck` + `Clock.ck` — 100% CkLang** (one agent, checkpoint commits): the bounded FIFO ring in pure CkLang over `Memory`/`Arena`/`Bytes` (full → `Panic::raise`, the locked decision; generic-free bootstrap like `Arena.ck` if LC6's cross-module-template scope-out bites — report) — **✅ the ring LANDED at MA3a (2026-07-03)**: `Mailbox.ck` + `Mailbox.ckh` in the live stdlib, 100% CkLang over the EXISTING floor ISA (no new `= intrinsic` leaf — `floor_isa.rs` stays pinned at 20, untouched): `install(capacity, slot_width)` pre-allocates ONE region (five header words — capacity/slot-width/head/tail/count — then the slots at byte 40+; the §4 mailbox-memory shape made real: slots RECYCLED by head/tail advance with wraparound, the ring NEVER bump-allocates per message), `enqueue`/`dequeue`/`len` are straight-line slot arithmetic (no loop in the unit); full = a REAL `Panic::raise(MailboxFull::NoFreeSlot, …)` at the send site (the locked no-backpressure decision), dequeue-on-empty = `Panic::raise(MailboxEmpty::NothingQueued, …)` (misuse by design — MA3b's drain probes `len` first; parking an empty actor is the scheduler's job, never the ring's). Generic-free bootstrap CONFIRMED (the `Arena.ck` shape): capacity/slot width are install-time header words, payloads single `Int` words until MA4's codec — the type-level `Mailbox<Msg, N>` surface is a later slice. **Landed with it: the LC10 cross-module may-raise closure** — the crash twin exposed that a raise inside ANOTHER module's fn set the cell but did not break the caller's stack (may-raise facts were per-module, so the caller's call site got no post-call check); the driver now computes the closure-global may-raise set once (`ClosureAnalysis::may_raise` via `raise::closure_may_raise`, the resolution-edge fixpoint over every closure module) and unions it into every per-module `RaiseFacts` — a cross-module call to a raising fn gets the SAME post-call cell check a same-module one does (zero codegen change; every prior gate/golden green — no existing body called a raising fn cross-module by name). Gates: `corpus/mailbox_ring` (FIFO + double wraparound + live count, an exact-value proof chain LIFO/corruption cannot satisfy → exit 42 freestanding, 9 904 B) + the crash twin `corpus/mailbox_full` (capacity+1 → the raise, stderr `MailboxFull::NoFreeSlot: <hint>`, exit 101, EMPTY stdout — the raise breaks the stack across the module boundary) via `mailbox_run.rs`, both `RUNTIME_TESTED`. **✅ Clock/Time LANDED at MA3b (2026-07-03)**: the floor ISA grew **20 → 22 DELIBERATELY** — the checkpoint's ONE sanctioned addition, the time pair `Sys::clock_gettime`(228) + `Sys::nanosleep`(35), both pass-through marshalling (the kernel `timespec` in/out structs are built and read back in PURE CkLang `Memory` word ops over a scratch region — no new marshal shape, no pass special form; `floor_isa.rs` re-pinned at 22, docs/stdlib.md §2/§3 rowed). `Time.ck`/`Time.ckh` live: `now()` = one `clock_gettime`(CLOCK_REALTIME) into a CkLang-built `timespec` (tv_sec at 0, tv_nsec at 8), composed sec×1e9+nsec — **THE UNIT IS NANOSECONDS everywhere** (the wire envelope is LOCKED ns-since-epoch and stamping is the unit's primary consumer; integer `/` does not lower yet, so a second unit could not even convert; i64 ns holds to 2262); `sleep(ns)` = the park (`nanosleep` on a CkLang-built `timespec`; sub-second bootstrap domain — the sec/nsec split needs `/` — a bigger `ns` RAISES `SleepBound::SubSecondOnly`, designed-in, never a silent EINVAL; an early `-EINTR` ignored per the FS2 result-discard precedent, deadline loops re-check). `Clock.ck`/`Clock.ckh` live: **the timer queue as pure CkLang data** over `Memory`+`Time`+`Mailbox` — a fixed 8-entry table (capacity/count header, 5-word entries interval/next_due/mailbox/msg/active; the `while<8>` walks carry the matching bound), `install` / `register(clock, interval, mailbox, msg)` (first due = now+interval; returns the entry INDEX — the deregister handle) / `deregister` / `next_due` (min active wait, floored at 0 — the park's argument) / `check_due(clock, now)` (fires each due entry **AT MOST ONCE, in REGISTRATION order — the deterministic tie-break** — advancing next_due by ONE interval: a stalled caller ticks late, never bursts; multi-period catch-up is MA3c's); a DUE tick enqueues an **ORDINARY message** via `Mailbox::enqueue` (FIFO, determinism + meta untouched); full table / unknown handle / sub-1ns interval all RAISE. **The tick lifecycle recorded** (owner — docs/decisions/decisions-scheduler-model.md §"The tick lifecycle"): a registration is stopped in a **`defer`** (`defer Clock::deregister(clock, t)` — the Supervisor.ck teardown precedent, BOTH exits, no orphaned tick outlives its actor); tick→defer = the canonical long-running-process init pattern; the recurring tick makes the scheduler self-draining — each wake a bounded drain, indefiniteness ONLY in the park. **Real meta timestamps**: every `Meta.ck` emit + `Test.ck`'s verdict stamp `Time::now()` at wire offset 4 (the strictly-increasing word-store law kept; the `TestFailed` verdict-time length-store spill over bytes 4..8 is re-stamped after) — the §4 timestamp-0 residue CLOSED; gates moved HONESTLY: the event-level golden diffs drop the envelope by construction (the normalization of a now-live field), new raw-wire asserts pin **nonzero + non-decreasing** stamps, and `ckc run` now reports the real `app execution` span off the stream. **Compiler half (Rust only compiles):** the `::<Region>` turbofish lifted `Unknown` outside `Memory`'s own module (bare cross-module type names have no type-position resolution yet — a module-system slice), so `Clock.ck` could not store the per-entry mailbox handle; fixed as a driver width-map **by-name floor-type fallback** (`Region` → one pointer word; `ck_types::read_call_turbofish_head` + the `Error`-existential by-name precedent, retired when qualified type paths land) — no ISA growth, no semantics invented. Gate: `corpus/clock_tick` — the tick stone (plan_snake.md Rung 2's shape, `fn main`-driven; the scheduler is DELIBERATELY after this): 30 ms tick × 4 → **exit 4**, the `defer` deregister demonstrated, freestanding 16 448 B, **wall-clock ≥ 4×30 ms measured around the container exec** (the parked-not-spun proxy; the timed run re-execs the linked binary so compile time never pollutes the bound) via `clock_tick_run.rs`, `RUNTIME_TESTED`. **✅ MA3c-0 (2026-07-05): multi-period catch-up DECIDED + LANDED — coalesce + re-anchor** (owner, LOCKED — docs/decisions/decisions-scheduler-model.md §"Multi-period catch-up"): a caller stalled past more than one interval gets **ONE** fire and `check_due` **RE-ANCHORS** the entry — `next_due = now + interval`, using check_due's `now` PARAMETER, never a fresh clock read (determinism within the pass) — superseding MA3b's bootstrap `next_due += interval` (which drained missed periods one-per-pass as late back-to-back ticks); missed periods are SKIPPED, never a burst (the owner's documented tradeoff: a post-stall burst is exactly the load shape that fills a mailbox at the worst moment — full = raise; a consumer needing elapsed time reads `Time::now()`, never counts ticks; one late fire, then the cadence is clean). At-most-once-per-pass + REGISTRATION-order tie-breaks UNCHANGED; 100% CkLang — one store operand in `Clock.ck::fire_entry`, no new leaf (`floor_isa.rs` stays pinned at 22). Gate: `corpus/clock_coalesce` — register a 20 ms tick, STALL 70 ms (`Time::sleep`, three intervals missed), then the exact-value proof chain (the mailbox_ring shape): ONE `check_due` pass → exactly ONE enqueue + the payload dequeued (`fired == 1`, `len == 1`, `m == 7` — a burst enqueues 3), a SECOND immediate pass → NOTHING (`fired == 0`, `len == 0` — the discriminator the superseded semantics fails: its entry, walked to +40 ms with now ≈ +70 ms, would still be due), and `next_due` STRICTLY positive (re-anchored into the future, not stepped into the past where the wait floors to 0) → **exit 42 freestanding** (16 368 B, `nm -u` empty, no dynamic section), wall-clock ≥ the 70 ms stall around the timed container re-exec, via `clock_coalesce_run.rs`, `RUNTIME_TESTED`. **✅ MA3c-1 (2026-07-05): receive-slot LOWERING** (the first slice of the scheduler-is-an-actor re-slicing — owner 2026-07-05, docs/decisions/decisions-scheduler-model.md §"The scheduler is an actor": the scheduler is an ORDINARY CkLang actor whose recurrence is `Clock::tick` sending into its own mailbox; no `while<N>` anywhere near its lifetime): a declared `receive<T>` slot COMPILES — the body hoists into a **handler fn** (the FS7a spawn-body hoisting precedent, an ordinary emitted user fn joining the run path's user-fn set: same-module callee discovery, effect dispatch, mem types, emission — no parallel channel) under the forward-looking **two-word ABI `(state_region, msg_word)`** (word 0 = the actor's state region, IN the signature but unread until MA3c-2's state bootstrap; word 1 = the message word, bound to the declared binder via the E5 `param_base` convention — the resolver binds `[actor items…, sender, binder]`, so `param_base` = the sender local puts the region word on `sender`'s never-read slot and the word EXACTLY on the binder; the handler returns `Unit`, or one `Int` word when the slot declares `-> Int` — the gate's observation channel, discarded by the kernel dispatch), and the entry actor gets the **per-actor tag → handler dispatch table** (`ck_driver::compile::receive::ReceiveDispatch`, the SupervisorFacts/VariantFacts driver-settled-fact-table precedent — the MA3c-2 kernel's input; tag = the slot's 0-based declaration index, dense + deterministic — sends are compile-time typed against the target's receive set, so MA3c-3 stamps the target's tag statically; opaque-`sender` envelopes are MA4-codec territory). The ONE-slot-per-message-type law is now machine-checked: a duplicate `receive<T>` for one lifted type = new **E0737** (per-error doc + `tests/types/receive_slot_duplicate.cktest` golden; same lift as the E0736 send check, so the two can never disagree; Unknown entries skipped, the fail-soft no-cascade discipline). Message repr stated honestly (the MA3a single-word slot bootstrap): a message is ONE word — an `Int` value or a bare-variant tag of an ALL-bare union — and everything else (payload unions, records, `String`s, unliftable cross-module paths) = real spanned `LowerError::ReceiveMessage` naming MA4's codec; destructuring binders = `ReceivePattern` (MA4); `sender` in a lowered body = `ReceiveSender` (MA3c-3's send slice; `stop()`/`self` never reach lowering — honest front-end E0301s until their slices); actor-item reads (state/const/helper) = `ReceiveState` (MA3c-2's bootstrap); a declared return outside `Unit`/`Int` = `ReceiveReturn`. Floor ISA UNTOUCHED (pinned 22): the dispatch rides LC7's `FuncAddr`+`CallIndirect` under an `IndirectSig` + fact tables. Gates: `corpus/receive_dispatch` (the stone: two slots, two message types) driven by `receive_dispatch_run.rs` — the **LC7 synthetic-driver-gate precedent through the REAL path** (`compile_receive_probe`: real front end + hoisting, synthetic entry calls each table row's handler with a distinct word): `receive<Int>` gets 19 → 21, `receive<Cmd>` gets tag word 1 → the `Snd` arm's 21 (swapped handlers give 1 → 3 / 19 → no arm — exact-value discrimination; both answers word-dependent, so garbage cannot pass) → **exit 42 freestanding in the container** (5 032 B, empty NEEDED, `nm -u` empty, no libc/`ck_rt` symbols), the table's shape asserted (dense tags 0/1, declared types, DISTINCT handlers), the stone ALSO compiling through the ordinary `ckc run` path (handlers emitted beside the empty spawn behavior), and the three honest scope-outs pinned LIVE on `compile_project_object` (fixtures `ck_driver/tests/fixtures/receive/{sender_pending,wide_message,state_read}` — each error text names its closing slice), `RUNTIME_TESTED`. `send_pending` + its gate untouched (send still does NOT lower); `floor_isa.rs` untouched at 22; meta goldens untouched (nothing dispatches at runtime yet). **✅ MA3c-2a (2026-07-05): the actor-STATE bootstrap** (the first half of MA3c-2 — the Scheduler's `spawn` must store a tick handle into state and its `receive<Tick>` must read it before the kernel can compose): an actor's `state { field: T = default, … }` block is REAL persistent storage — **one word per field at the BASE of the actor's arena bump space** (bytes 16, 24, …, declaration order, right after `Arena.ck`'s two header words), reserved by the spawn-side init writing the cursor to `16 + 8·n` (a direct header write over the landed Arena.ck law — install just set the cursor to 16, so the state block is the first carve by construction and the reservation cannot fail; the cursor after init IS the **post-state watermark** MA3c-2b's per-dispatch reset rewinds to: state below, transients above). An actor WITH state dispatches a driver-synthesized **wrapper behavior** (reserve → store each field's `Int`-literal default in declaration order → call the user `spawn` body, itself hoisted as an ordinary emitted user fn `ck_spawn_body`, the receive-handler precedent; the wrapper's tail call needs no post-call raise check — no defers, no further work, the pending cell propagates to `dispatch`'s existing check); an actor WITHOUT state keeps the exact pre-slice shape (helloWorld/greeter bit-paths untouched, meta goldens untouched). **Reads/writes lower as `Memory`-tier word ops over the region the ABI already carries** (floor ISA UNTOUCHED at 22): a bare state-field read inside `spawn` (via `Load(ArenaSlot)` — the same current-arena-cell read the alloc retarget does; `Supervisor::run` adopted the region first) or inside a hoisted `receive` handler (via the MA3c-1 ABI's first word — `LowerError::ReceiveState` RETIRED for state fields, kept for actor `const`s/helper `fn`s with re-scoped text) is a `Load(region + offset)` typed at the field's DECLARED type (plan §5 manifest source — the new `ck_types::actor_state_seeds` seeds slot/receive body checks, retiring the fail-soft `Unknown` for the internal-read case only; external reads off an actor reference stay the MA2c gap); **`field with mut value` is the write** — `with mut` landed as parse (`mut` now a hard keyword — route/trap.md's `let mut` lines re-cascaded via the reconciler; the lexer holds no text, the receive/despawn precedent) + HIR (`WithMut`) + typing (target's declared type checks the value, E0702 reused, result `Unit`) + lowering (the matching `Store`; a non-state target = honest `LowerError::WithMutTarget` — `let mut`/Buffer are the M4-ownership/buffer slices); **bare `=` stays exactly today's E0036-family parse error**, pinned by fixture. Honest bootstrap frame (spanned `LowerError`s): field types = `Int`/`i64`/by-name `Region` (`StateWidth` names MA4's codec otherwise), defaults = `Int` literals (`StateDefault` names MA4; a missing default is already the parser's E0100/E0048 — state fields carry mandatory initializers). Gates (`actor_state_run.rs` + `tests/corpus/actor_state`, `RUNTIME_TESTED`): the stone through the ORDINARY run path — spawn reads `seen`'s nonzero default, `with mut`-stores, re-reads BOTH fields into a `verify` that RAISES unless the sum is exact (crash-or-clean: exit 0 observed, 10 232 B, `nm -u` empty; the broken twin exits 101) — and the **state probe** (`compile_state_probe`, the MA3c-1 probe grown a REAL region: `Arena::install` → adopt → wrapper → the handler dispatched TWICE with the SAME region word): d1 (m=4) reads 3+7+4=14 then `acc with mut acc + m`; d2 (m=14) reads 7+7+14=28 — **the write PERSISTED across dispatches**, exit 42 exact-value (stale-read/lost-write/offset-swap/skipped-default each shift the sum), 9 512 B freestanding, watermark 32 asserted; the width/default/target scope-outs + bare-`=` pinned live on `compile_project_object`. **✅ MA3c-2b (2026-07-05): the KERNEL CYCLE + the Scheduler actor — the model runs end to end.** The floor ISA grew **22 → 23 DELIBERATELY** — the slice's ONE sanctioned form, the kernel cycle: `Scheduler::cycle(ctx) = intrinsic`, pass-lowered at its call site (`ck_lower::lower::scheduler_lower` over the new driver-armed `SchedulerFacts` — the `Supervisor::dispatch` special-form precedent) to a Floor-IR **loop head with NO bound guard** whose body is ONE direct `Call(Scheduler::step, [ctx])` plus the LC10 post-call raise check (a handler crash breaks OUT of the cycle: defers run, the pending cell rides to the caller), branching back to the head while `step` returns 1 and out on 0 — the drain-exit word; ZERO new codegen (Call/Branch/the cell check are existing primitives — the leaf is the missing EDGE, not a node; a call surviving to codegen errors honestly), `floor_isa.rs` re-pinned at 23, docs/stdlib.md §2 rowed, ck_lower unit goldens (`lowering_scheduler.rs`: armed = Call(step) + a back-edge Branch, inert = ordinary Call, malformed = `SchedulerShape`). **`Scheduler.ck`/`.ckh` in the live stdlib — the kernel POLICY 100% CkLang** (single-actor bootstrap; the multi-actor writer queue is MA4's): `run` packs a 6-word ctx (region/mailbox/clock/router/watermark/peak), applies the **spawn-end reset** (spawn is the ZEROTH dispatch — its transients reclaim before the first park, its cursor seeds the peak fold), `defer finish(…)` (BOTH exits), and enters the cycle; `step` = drain (`while<8>` — the bound IS the mailbox capacity, the most one drain can find) → `Clock::check_due(clock, Time::now())` → probe `Mailbox::len` + the new pure-CkLang `Clock::active` → park or drain-exit; `dispatch_one` peeks the (tag, payload) envelope BY VALUE, consumes the slot, stages both words AT the watermark (per-dispatch scratch by construction — consumed before the handler runs, legitimately overwritten by its first carve), `Supervisor::dispatch`es the router, folds the cursor peak into ctx[40], then **the LOCKED per-dispatch reset — cursor ← the post-state watermark** (the §4/decisions law LANDED; on a handler crash the dispatch's own pending check breaks out BEFORE the fold+rewind — the reset never masks the cell — and the defer'd `finish` still folds the peak); `finish` writes max(peak, cursor) back into the cursor so `Supervisor.ck`'s teardown keeps reading a MEASURED high water = state + max single-dispatch transients, never the lifetime sum; the park is `Time::sleep(chunk(Clock::next_due(clock, Time::now())))` behind a `while<1>` gate (a may-raise call cannot sit in a match arm — the fire_entry precedent), `chunk` clamping to sleep's sub-second domain — a longer wait sleeps ONE clamped chunk and the CYCLE re-checks the deadline (never a widened sleep, never a spin); drain-exit = nothing queued AND nothing registered. **The envelope (tagged, bootstrap-honest):** the scheduler mailbox rides TWO-WORD slots — `Mailbox.ck` grew `enqueue2` (one envelope = ONE slot = one count unit = one full/raise decision, never a half-pair; a narrow ring RAISES `MailboxMisuse::SlotTooNarrow`) + `peek(mb, word)`/`consume` (by-value multi-word dequeue, no out-params; empty = the dequeue raise, an out-of-slot word RAISES `SlotOverrun`); `Clock.ck` entries widened to 6 words (stride 48) with a **kind** word (0 deregistered · 1 single · 2 pair) — `register` UNCHANGED for its callers (kind 1; clock_tick/clock_coalesce call sites untouched), new `register2(clock, interval, mailbox, tag, msg)` fires `Mailbox::enqueue2` per due tick (the tag hand-stamped at the call site until MA3c-3 stamps it statically), `fire_entry` gates is_due×kind through two `while<1>` passes sharing the extracted `re_anchor` (coalesce semantics byte-for-byte), plus the pure-CkLang `active(clock)` drain-exit probe. **The handler-address wiring — NO second leaf:** the compiler materializes `ck_receive_router`, a driver-BUILT no-arg Floor body (the SupervisorFacts/FuncAddr driver-settled-data precedent) whose `FuncAddr` rides into `Scheduler::run` as an opaque Int: region ← the current-arena cell, (tag, payload) ← the watermark words (compile-time offsets), then a tag-chain of `CallIndirect`s into the landed `ReceiveDispatch` table's handlers under the MA3c-1 two-word ABI (a declared `-> Int` word binds and is DISCARDED — the kernel runs handlers for effect); an unknown tag calls `Scheduler::bad_tag` — a REAL raise (`SchedulerMisuse::UnknownTag`) riding the dispatch's post-call check out. **Wired into the actor entry by a manifest bootstrap convention:** an actor declaring BOTH `mailbox: Region` + `clock: Region` state fields gets the kernel — the behavior wrapper installs `Mailbox::install(8, 16)` + `Clock::install()` and stores the handles into those fields BEFORE `ck_spawn_body` (so `spawn` registers ticks against ordinary state reads), gates the kernel tail on a clean raise cell (a spawn crash never enters the cycle), and tail-calls `Scheduler::run` INSIDE the one `Supervisor::run` lifecycle — `defer teardown` still fires after drain-exit, a handler crash still yields the full crash pair; declaring only ONE field is an honest error; an actor WITHOUT the fields keeps the EXACT pre-slice shape (actor_state/receive_dispatch/freestanding_actor bit-paths untouched, every meta golden green UNCHANGED, no re-bless — the implicit per-actor mailbox is a later sugar slice). Honest deviations, named: the kernel enters at the END of the dispatched behavior rather than after `dispatch(behavior)` returns inside `Supervisor.ck` (`run(behavior: Int)`'s signature stays untouched — the kernel args are driver-settled per-app data, exactly the wrapper's job; the lifecycle guarantees are identical); the stone deregisters at K=4 in the handler, NOT via the sketch's spawn-frame `defer` — today's `defer` is function-scoped, so a spawn `defer` would stop the tick before the first park; the actor-frame defer is the sugar slice that lands the sketch's spelling (recorded in docs/decisions/decisions-scheduler-model.md). Gate: `corpus/scheduler_tick` via `scheduler_tick_run.rs` — NO `fn main`, the recurrence IS messages arriving: spawn `register2`s a 25 ms tick (tag 1 = the `receive<Msg>` slot; the tag-0 `receive<Int>` slot is POISON — any mis-routed envelope raises; a wrong payload word raises in `must_tick`), each dispatch builds a 3-word list transient and counts in state (`with mut`), the 4th deregisters + `verify(seen)` raises unless the count is EXACTLY 4 → **exit 0 crash-or-clean**; **wall-clock ≥ 4×25 ms around the timed container re-exec** (measured ~100.4 ms app execution — parked, never a burst); **`ArenaHighWater` EXACTLY 64** = state (40) + ONE dispatch's transient (24) — a reset-less kernel reports 136 (40 + 4×24), the reset's discriminating observable; the full 5-event lifecycle stream (spawned pair → despawned Normal → high water → reclaimed) with live non-decreasing timestamps; freestanding 28 304 B, empty NEEDED, `nm -u` empty; every container run under a HARD DEADLINE (the cycle is genuinely unbounded — a lost drain-exit fails loudly, never hangs the suite); `RUNTIME_TESTED`. NEXT (MA3c, remaining): **MA3c-3 `send` lowering** to `Mailbox::enqueue2` under the envelope (the compile-time-typed tag stamped statically off the target's receive set) + a self-send driver (`send_pending` graduates). NOTHING SPINS. `epoll` stays Rung 3's. | driver-level enqueue/dequeue gate (FIFO + bound + full-raise asserted); the `tick` stone (plan_snake.md Rung 2): a `Clock::tick`-driven actor accumulates N ticks → exit = count, CPU parked between ticks (no busy loop — assert wall-clock ≥ N×interval); meta events carry real timestamps |
| 14d | **MA4 · multi-actor + send-is-serialize → `counter`**: `Supervisor.ck` spawns a child (id allocation, child arena — the ids stop being constants), cross-actor send through the serialize→transmit→deserialize codec in CkLang over `Bytes.ck` (only `imm` + tags/ActorIds cross) | **gate: `tests/corpus/counter` runs** — joined state serialized through ONE mailbox, deterministic count, 2-actor lifecycle on the meta stream |

> **Slice sizing (owner, 2026-07-02):** rows are sized for ONE agent holding
> warm context across adjacent checkpoint commits (the LC6→LC7 / FS-test
> precedent) — small enough that each checkpoint is verifiable and lands
> green, big enough that the cascade doesn't pay a full context reload per
> commit. **The 100%-CkLang bar for Mailbox/Scheduler/Supervisor:** every
> line of their logic is CkLang source in the live stdlib; the only
> compiler-desugared names they may touch are the registered `= intrinsic`
> floor ISA (machine-op widths, syscalls, cell access, `dispatch`,
> `raise_word`) — the same tier `Memory::load` lives in, enumerable by
> `grep intrinsic` over the stdlib.
| 15 | LC8 (closures) + LC9 (`for`, `List::map/filter/len` as CkLang stdlib) | deferred behind the runtime on purpose; `Rules.ck` needs them, the floor does not |
| 16 | snake Rung-1 stones (`equals_struct`, `fib_runs`, `show`) → `Rules.ck` runs pure | `plan_snake.md` Rung 1 |
| 17 | **snake-against-mocks** (`ckc test tests/corpus/snake`) — session stop line | `plan_snake.md`'s one-shot boundary; Rung 3 (sockets/live) is the follow-on run |

Discipline per slice is unchanged (`docs/lowering.md` header): one IR form / one
lowering / one gating fixture, `fmt` + `clippy -D warnings` + `cargo test
--workspace` + the e2e corpus all zero, ELF re-inspected (`nm -u` empty on
freestanding gates), docs + this plan's checkboxes updated in the same commit.

## 4. Honesty ledger (so nothing hides)

- **#8's second half CLOSED at FS8 (2026-07-02):** `Alloc` lowers to
  `Call(Arena::alloc)` on every path; the libc `ck_rt_alloc` half and the
  two-link-mode are deleted, not deferred. An UNARMED allocation (a closure
  without the live `Arena.ck`) is an honest codegen error — the
  `ExprKind::Alloc` node survives only as pre-armed unit-test vocabulary and
  the error's carrier. The `--mem` sizing query now lowers ARMED (mirroring
  the real path) and `ck_lower::arena::frame_alloc_footprint_with` counts
  `Call(Arena::alloc)` sites by their stamped type exactly as it counted
  `Alloc` — observed on greeter: `calculated 16 bytes bounded + unbounded
  (bare String content)` vs `measured 9 bytes` (MORE honest than the pre-FS8
  `0 bytes + UntypedAllocation`: the handle is now typed and counted).
- `docs/stdlib.md` §8 is reconciled: the FS8 row is ✅ SESSION STOP (2026-07-02).
  The two docs cannot disagree about the goal — which is now the state.
- **Declared residue carried PAST FS8 (2026-07-02), each with its named
  future slice — none may close silently:**
  - **empty lifecycle values** (`kind`/`error`/`hint` ship `""`): the byte
    copy EXISTS (`Meta::append_str`); what is missing is the VALUES — the
    actor kind is not threaded into `Supervisor::run`, and the crash
    error/hint live as raw `(ptr, len)` raise-cell words with no surface
    String constructor. Closes with the **supervisor-kind threading + String
    constructor slice** (post-MA1 surface work). The gates assert the empty
    strings explicitly, never papered over.
  - **timestamps 0 — CLOSED 2026-07-03 (MA3b, the Time.ck slice):**
    `Sys::clock_gettime`(228) landed as a syscall leaf and `Time::now()`
    (pure CkLang over it — ns since the epoch, the wire envelope's locked
    unit) is stamped at wire offset 4 by every `Meta.ck` emit fn and by
    `Test.ck`'s verdict (whose length-store spill over the stamp field is
    re-stamped, keeping the strictly-increasing store law). Gates moved
    honestly: the golden diffs compare decoded events (the envelope is
    dropped by construction — the normalization of the now-live field),
    and new raw-wire assertions pin every stamp nonzero + non-decreasing
    (`assert_live_timestamps` in `freestanding_actor_events_run.rs` /
    `freestanding_test_run.rs`). No zero was ever re-blessed.
  - **per-emit fd unclosed — CLOSED 2026-07-03 (MA1.0, the Sys.ck
    widening):** `Sys::close` (Linux x86-64 `close`(3)) landed as a syscall
    leaf (declared in `Sys.ckh`/`Sys.ck`, registered in the intrinsic
    registry + per-OS table, pass-through marshalling), and every per-emit
    `openat` site in the live stdlib (`Meta.ck`'s eight emit fns +
    `Test.ck::emit_failed`) closes its fd after its writes. Stream bytes
    unchanged — the checked-in goldens pass as-is (`close` writes nothing,
    `O_APPEND` ordering unaffected).
  - **per-event fns, not the `MetaEvent` union** (LC5 ABI residue): closes
    when **mixed-union values cross call boundaries** (the LC5 scope-out).
  - **bare `fn main` crash is stderr-only** (no supervisor teardown on that
    path — a `fn main` program has no actor to observe): unchanged at FS8 by
    design; gains events if/when `fn main` is re-homed onto the supervisor
    (a design question for MA1, not a gap in the actor path).
  - **bare `fn main` execution span — SUPERSEDED by
    [docs/bootstrap.md](docs/bootstrap.md):** a bare `fn main` still gets a
    compiler-injected `clock_gettime` → `t0`/`t1` execution-span bracket (all
    existing leaves — NO new ISA; **Meta.ck stays the SOLE emitter of actor
    lifecycle events**; this is compiler OUTPUT (Floor IR → Cranelift), never a
    resurrected Rust runtime emitter — the FS8 `emit_meta_event` deletion
    stands). But the earlier "owner-DECIDED 2026-07-05" shape is **retired** on
    two points: (1) the timing scratch must be **arena-backed**, not a static
    `Linkage::Local`/BSS blob outside the arena budget (bounded-everything
    admits no unaccounted bytes); (2) the entry is **`Bootstrap.ck` source**,
    not the driver-hand-synthesized `emit_freestanding_entry` wrapper. The exact
    `ProgramExecuted { start, end }` record shape / wire framing is re-opened
    there. See docs/bootstrap.md §§4–5, §8.
  - the freestanding `TestFailed` entries region stays a fixed 4096-byte
    bound (overflow drops entries, count kept consistent — unreachable for
    the corpus, bounded-everything's honest bootstrap shape).
  - **loop arena sizing counts ×N (multiplier LANDED at MA1.2a, 2026-07-03)
    — per-iteration slot reuse still deferred (owner, 2026-07-03):** the memory MODEL (`arenas.md`: "bump allocation
    is the degenerate case, not the model") gives an iteration-local value a
    static frame slot reused every pass; proving a value iteration-local
    needs **escape analysis**, which the owner scheduled **after MA4**
    (`counter` runs). Until then the honest bootstrap rule is: the
    arena-sizing analysis multiplies a loop body's arena-allocation sites by
    the declared bound (`while<N>` → N, `for` → the collection/range bound)
    and never assumes reuse; frame slots (`FrameAlloc`) already reuse ×1 by
    construction. The landed `Arena.ck` cursor-over-fixed-region stays the
    declared interim mechanism (deterministic, but not yet the static-layout
    endgame). Closes with the **escape-analysis slot-reuse slice
    (post-MA4)**.
  - **dynamic-length list iteration does not lower (MA1.2b, 2026-07-03):** a
    list VALUE is one buffer-pointer word with NO runtime length (LC4's
    repr), so `for x in xs` over a list-typed local/param cannot lower
    without guessing a length — a real spanned `LowerError::ForIterable`,
    never a guess. Lowered today: literal-endpoint ranges + LIST-LITERAL
    iterables of one-word scalar elements (static counts). Same bullet
    covers runtime-endpoint ranges (no static trip count to price) and wide
    (String/record) elements. Closes with the **list-length materialization
    slice** (the length word the LC5 scope-outs and `List::len` also need)
    and the **wide-element slice**.
- **Testing phase scheduled AFTER `counter` (owner, 2026-07-03)** — not on
  the MA ladder, lands as its own phase once row 14d is met. Seed backlog
  from real user-experiment failures (2026-07-03, `match_int` variants):
  (1) **run-path assert sink** — `Assert::check` in a `fn main`/`spawn` body
  under `ckc run` has no provider (E0503); the locked assert model's prod
  provider (meta-stream observer over `Meta.ck`) is designed, unbuilt;
  (2) **`Assert::guard`** (fatal path) runs nowhere yet — declared scope-out,
  now implementable over LC10 `raise`;
  (3) **error quality:** E0503's "add a `mod … provides Assert`" guidance is
  wrong for the ambient effect (the stdlib deliberately declares no such
  fns); a `test fn` calling **the entry `fn main` specifically** died with a
  raw `codegen failed: unsupported Floor IR form at Span { … }` — a
  debug-dump span pointing into a stdlib FileId, no rendered source, no
  explanation (narrowed 2026-07-03: an ordinary value-returning user fn
  called from a test WORKS — `notMain()` + `Assert::check` passes end to
  end; only the entry fn trips it); and E0301 "cannot find `main` in this
  scope" on an unqualified cross-module name should say the name exists in
  module `Main`, unexported, and suggest `Main::main()` + the `.ckh` export
  (E0302 already guides well once qualified). Multi-file projects verified
  NOT broken (6 shapes, both compilers, 2026-07-03).
- **long-lived-actor arena growth + mailbox memory (owner-flagged
  2026-07-03, feeds MA3's design):** (a) the mailbox itself never bumps —
  `Mailbox<Msg, N>` is a pre-allocated ring of N slots at the union's
  max-of-cases width, slots recycled by head/tail advance (arenas.md's
  sanctioned capacity-reserved-slot case); per-TYPE slot pools are a
  watch-item for unions with wildly differing case sizes, NOT MA3 scope;
  (b) handler transients: **the MA3-scope half CLOSED at MA3c-2b
  (2026-07-05)** — the kernel's `dispatch_one` resets the arena cursor to
  the post-state watermark at the END of each dispatch (LOCKED law, owner
  2026-07-03; sound via no-state-across-suspension, capabilities.md), the
  lifetime peak folded into the kernel ctx and written back at exit so the
  teardown's `ArenaHighWater` stays a MEASURED per-conversation peak
  (`corpus/scheduler_tick` pins it exact: state + ONE dispatch's transient,
  64 B, where a reset-less kernel reports ×4 = 136 B); a long-lived actor's
  footprint is now state + max single-dispatch transients, not the lifetime
  sum. EXCEPTION unchanged and still open: an awaited conversation
  (dispatch genuinely awaiting another actor's value; no surface construct
  yet) defers the reset until the continuation completes — its conversation
  frame pins the watermark when the await construct lands. Canonical =
  `docs/decisions/decisions-scheduler-model.md` §"Per-dispatch arena reset". The deferred
  escape-analysis slice (post-MA4, never forget) covers only WITHIN-message
  reuse.
- **module-local `trait Error` copies** (orchestrator-recorded 2026-07-03):
  `Arena.ck` (FS5-Arena precedent), `Bounds.ck` (MA1.2), and `Mailbox.ck`
  (MA3a) each declare their own `trait Error { hint: String }` +
  `data … composes Error` — the bootstrap shape while cross-module trait
  references don't lower. Closes when a shared stdlib `Error` trait module
  lands (the design's one-`Error` rule); until then each new raising stdlib
  unit adds a copy — counted here so it can't hide.
- Anything a slice cannot lower/port yet stays a **real compile error** or a
  declared `trap.md` line — never a stub, never a harness that hides it.
- **The greeter live-stdlib row CLOSED at FS8 (2026-07-02):** `ckc run
  tests/corpus/greeter` on the DEFAULT path is formally gated
  (`fs8_default_run.rs::greeter_runs_freestanding_on_the_default_stdlib_path`
  — `Hi, world`, exit 0, freestanding ELF inspected), beside the helloWorld
  SESSION-STOP gate and the DEFAULT-path `ckc test` greeter gate
  (`freestanding_test_run.rs`). helloWorld's and greeter's `trap.md`s are
  RETIRED (their own declared retirement condition — the run path routes
  through the closure and effect execution landed — is met), and both joined
  `RUNTIME_TESTED`.

## 5. Type-system guardrails — this is NOT Hindley-Milner (owner, 2026-07-02)

Binding for every slice above, LC6 especially:

- **No unification, no metavariables, no generalization, no let-polymorphism,
  no constraint solving.** Type checking is synthesis-only
  ([[project_synthesis_only_inference]]): types flow bottom-up from manifest
  sources; nothing is ever "solved for".
- **No open generics.** A generic declaration is a **closed template**. LC6
  monomorphization is deterministic template stamping: one specialized copy per
  concrete instantiation reachable from the entry — never a polymorphic runtime
  representation, never dictionary/vtable passing, never a generic left open at
  codegen.
- **Instantiation sources are manifest only**: the turbofish (`::<T>`, THE
  universal pin) or a declared type already in the syntax. **Arguments never
  pin** — the landed precedent is E0706 (unpinned generic construction is a
  hard error, fail-soft to `Unknown`, no argument-backwards inference).
- **Invariant generics, no subtyping, closed existentials** (the TY-cascade
  locks) — unchanged and load-bearing here.
- **Everything deterministic**: same source → same types → same
  monomorphizations → same binary. There is no inference state whose iteration
  order can matter.

A slice that seems to need any of the above forbidden machinery is
mis-designed: stop, re-read the locks, surface it to the owner.

## 6. Load-bearing horizon goals (owner, 2026-07-02 — STATED, not scheduled)

Not on the roadmap above; recorded so no slice forecloses them
([[feedback_aspirational_goals]]: surface tension, never soften):

- **Multi-core parallelism = more schedulers, not new memory rules.** The
  cooperative model is an event loop (many actors, one core); scaling out is
  one scheduler per core over share-nothing actors
  (`docs/decisions/decisions-scheduler-model.md`). Load-bearing; later.
- **Servers under 64 KB — run directly in L1.** The freestanding actor is
  already 9 592 B with supervisor/arena/meta compiled in; post-FS8 the
  per-app `binary size:` line becomes a trackable ceiling. Threats: stdlib
  growth, monomorphization bloat — treeshake discipline is
  the counter. Stated target: a SERVER (snake-class) under 65 536 bytes.
- **CUDA lowering.** Floor-core is the backend-agnostic tier — a PTX/GPU
  emitter is another thin consumer of the same primitives (this is WHY
  "Cranelift stays boring/replaceable" is §1 policy). The language is
  GPU-shaped by its locks: bounded-everything = statically-known memory
  (kernel-launch friendly), no GC / no shared mutable state = no sync
  machinery, deterministic scheduling = reproducible on SIMT, actors without
  joined state = data-parallel by construction. Load-bearing; later.

*(References: `docs/stdlib.md` §2 layered model, §3 per-OS table, §6.1 trampoline
decision, §8 FS cascade, §9.6 session-2 close-out; `docs/lowering.md` §2 target
architecture + primitive set, §3 closure conversion, §4 LC cascade, §5
cross-cascade relationships; `plan_snake.md` rungs + dependency spine;
`docs/current-state.md` for what runs today; `docs/decisions/decisions-scheduler-model.md` for
the execution/parallelism model.)*
