# Runtime implementation

> **⚠ SUPERSEDED IN PART (post-FS8).** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The **Supervisor is the root actor** (not a `run` protocol/mechanism), the **Mailbox is the floor ring**, and the boot entry belongs in `Bootstrap.ck` **source** (a driver-hand-synthesized Floor-IR entry is drift). Read any "the floor library is `ck_rt`", "links against `ck_rt`", or `ck_rt_*`-as-live-floor below as the CkLang floor over raw syscalls (host-side wire decoding now lives in `ck_wire`). Current model: [runtime.md](../../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../../bootstrap.md).

The `docs/impl/runtime/*` docs describe the **running** half of the CkLang implementation — the container that hosts compiled binaries, the CkLang floor lowered into each freestanding binary, and the actor semantics the floor realizes. The complementary half — what *produces* the binary — lives in [`../lowering/`](../lowering/README.md). The split mirrors the user's 2026-05-28 directive: *lowering belongs to lowering, running belongs to running*.

CkLang has no tree-walker. The compiled binary is the only engine; the HIR's semantics are the formal reference; the lowering ([../lowering/](../lowering/README.md)) realizes them; this directory describes what holds those binaries up at run time.

## What lives here

1. **The `ck` container scaffold** ([F3](F3-container-scaffold.md)) — long-lived Alpine container named `ckc`, bind-mount carries the binary in and the meta stream out.
2. **The meta-stream wire format and the floor's `emit_meta_event` primitive** ([F4](F4-meta-stream-wire.md)) — per-type generated serialization, length-prefixed records to a file in the bind-mount, host streams it.
3. **The floor** — CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered HIR→Floor IR→Cranelift into the one freestanding Alpine ELF: the Supervisor is the root actor, the Scheduler is an actor + cycle, the Mailbox is the floor ring (a Region), per-actor arenas, the `emit_meta_event` primitive. Only raw syscalls are native — there is no Rust in the binary.
4. **Actor semantics** — `spawn` / `send` / `receive`, lifetime kinds (`Ephemeral` / `Singleton` / `Bound`), supervision and restart, `defer` and `Panic::raise`, mocked vs. real effect providers, the as-if optimizer.

Anything that produces an object file, transforms an IR, or makes a codegen decision lives in [../lowering/](../lowering/README.md), not here. Anything that spawns a process, registers an actor, allocates an arena, or emits a `MetaEvent` lives here.

## Why this shape (2026-05-28 reframe)

The earlier plan had R1 land a tree-walker (`ck_eval`) as the bootstrap engine. After the conversation logged in [[project_cranelift_container_runtime]], that was retired:

- **The hard things compilation usually defers don't exist in CkLang.** No GC, no general subtyping, no HM, no dynamic dispatch, no dynamic memory layout, no reflection. Direct lowering is *simpler* than interpretation for this language.
- **The HIR's semantics are the reference** — not a tree-walker that walks them. R11's [as-if optimizer](R10-as-if-optimizer.md) is checked against "the simplest lowering's meta stream," not against a separate interpreter. There is one engine.
- **Container isolation falls out cheaply** when the engine is a real binary. A long-lived Alpine container, a bind-mount, `docker exec` — that's the whole orchestration story. No JIT, no embedded VM, no script runtime in the path.

See [../lowering/README.md](../lowering/README.md#why-no-tree-walker-2026-05-28-design-correction) for the full lowering-side argument.

## The slice cascade

The cascade is split between this directory (running) and [../lowering/](../lowering/README.md) (compile pipeline). The **Order** column is the landing sequence — across both directories. The **Spec** column points at the per-slice file. Stable file identifiers (`F1`–`F4`, `R1`–`R12`) are *not* global slice numbers; global numbers attach at landing per [../slices.md](../slices.md).

### Foundation — pipeline scaffolding (orders 1–4)

| Order | Slice | Spec | Layer | What it lands | Gating fixture | Status |
|---|---|---|---|---|---|---|
| **1** | Floor IR scaffold | [../lowering/F1](../lowering/F1-floor-ir-scaffold.md) | Lowering | `floor_ir` types; `HIR → Floor IR` pass for literal-returning fn bodies; side-tables for span + type; near-identity transformation at F1 | a literal-returning `fn` lowers to a Floor IR `Body` with the literal preserved | ✅ |
| **2** | Cranelift backend | [../lowering/F2](../lowering/F2-cranelift-backend.md) | Lowering | Cranelift dependency (0.132.x, pinned to Rust 1.93); `Floor IR → Cranelift IR` for literals + arithmetic; object emit; `ck_rt` `lib`+`staticlib` with a `ck_rt_exit_code` entry; `cc` linker invocation in `ck_driver` | `fn main() -> Int { 42 }` produces a binary; host runs it; exit code 42 | ✅ |
| **3** | Container scaffold | [F3](F3-container-scaffold.md) | Execution | `ck` starts a long-lived Alpine container named `ckc` (`alpine:3.21`); bind-mounts `/work`; `ckc run main.ck` compiles via F1+F2, **static-links** the binary, drops it in the mount and `docker exec`s it | a hello binary runs in the container; host sees the zero exit code; second `ckc run` reuses the container | ✅ |
| **4** | Meta-stream wire format | [F4](F4-meta-stream-wire.md) | Execution + Floor | `MetaEvent` per-type serialization (static schema, length-prefixed); floor's `emit_meta_event` writes to `/work/meta.stream`; host streams the file | a binary emits `TestStarted`; host reads it through the bind-mount while the binary runs | ✅ |

After foundation: the pipeline exists end-to-end. `ckc run main.ck` compiles a `.ck` file to a binary, ships it into the container, runs it, and observes its meta stream. Nothing meaningful happens yet — that's the semantic slices' job.

### Phase A — the smallest semantic vertical (orders 5–6)

| Order | Slice | Spec | Layer | What it lands | Gating fixture | Status |
|---|---|---|---|---|---|---|
| **5** | Substrate | [substrate-and-supervisor.md](substrate-and-supervisor.md) | Floor | supervisor + per-actor arena + carrier in the floor library; `spawn` is a floor-library call; `ActorSpawned` / `ActorDespawned` events emit | spawn a do-nothing actor in compiled form; container exits; host sees the lifecycle pair | ⏳ 5a |
| **6** | Test fn execution | [R1-executor-core.md](R1-executor-core.md) | All three | `test fn` bodies lower to Cranelift; `Assert::check` lowers to a floor-library call; `AssertEvaluated` emits; harness reconciles `Trap` against the meta stream | a failing `Assert::guard` fires `trap<AssertViolation>`; a passing one yields a clean stream | ⬜ |

After Phase A: the harness is alive. Tests run as compiled binaries; assert observation works; the meta stream carries lifecycle + assert events. The fixtures and harness contract that the *old* R1 (tree-walker) established stay — only the engine changes.

### Phase B — pure behavior (orders 7–10)

Bindings, calls, recursion bounds, errors, raise. The Floor IR pass grows (`defer` desugaring lands in this phase) and the Cranelift backend grows (decision-tree match, call frames, unwind tables).

| Order | Slice | Spec | What it lands | Gating fixture | Status |
|---|---|---|---|---|---|
| **7** | Bindings & control flow | [R2-bindings-control-flow.md](R2-bindings-control-flow.md) | `let`, blocks, `if`/`else`, `for` (the one loop primitive per [syntax.md](../../syntax.md#loops)), `match` (decision tree in Floor IR), ranges as values | a `match`/`for` test computes the expected value | 🟡 (**R2a: `let` bindings + local slots + int arithmetic** landed — a run-path body binds `let x = <expr>;` into a mutable local-slot map (scalar `Int` + two-word `String`; dependent lets read earlier locals; integer arithmetic is locals-aware); compound patterns stay `Unsupported`. Gates `tests/corpus/let_int` (exit 42) + `tests/corpus/let_log` (bound `String` printed). **R2b: the branch primitive** landed — CkLang has no `if`, so branching is value-position `match` only; a `match` over a scalar (`Bool`/`Int`) scrutinee with Literal/Wildcard/Binder arms lowers to a real `ExprKind::Match` Floor IR node → Cranelift blocks + `brif` + a merge-block param (`ck_codegen::match_expr`), plus the comparison operators `<`/`>`/`<=`/`>=`/`!=`; a no-catch-all exhaustive match traps its impossible fallthrough. Gates `tests/corpus/match_bool` (Bool `a > b` → `true`/`false`, exit 42) + `tests/corpus/match_int` (int-literal arms + `_`, exit 42). **R2c split into R2c-fe + R2c-cg.** Destructuring is a **language primitive** — the same `Pattern` binds in `let`, `match` arms, and params. **R2c-fe (front-end, 2026-07-02) landed**: the HIR `StmtKind::Let` now carries the full `Pattern` (not a single extracted `LocalId`), and a destructuring `let` (`let Point { x, y } = p`, `let [a, b] = xs`, `let [a, ..rest] = xs`) type-checks — binder types flow from the value's type, and a **refutable** `let` is the new hard error **E0731** (a `let` pattern must be irrefutable: `[pattern]` alone must be exhaustive over the value's type). **R2c-cg (codegen, 2026-07-02) landed**: an irrefutable destructuring `let` now RUNS. A **record destructure** `let Point { x, y } = Point { x: 20, y: 22 };` materializes the inline-record RHS's frame once and projects each field into its pun binder at the P2.2 offset — the reusable `record::project_field` primitive (which **R2d reuses** for a matched variant's payload); offsets are correct past a wide `String` field. The pure **`[..rest]`** `let [..rest] = xs;` aliases the whole list value's word. The Floor IR `StmtKind::Let` carries a `LetBinding` (`Simple`/`Record(Vec<FieldBind>)`/`RestList`); the field-name→local reduction reads a driver-threaded per-`LocalId` binder-name slice (the resolver's `LocalData.name`). Gates `tests/corpus/let_destructure` + `let_destructure_wide` (freestanding `-> Int` main, exit 42) + `ck_lower` lowering unit tests. **R2d (bare-variant match arms + `when` guards, 2026-07-02) landed — the R2 layer is complete for the executor's control flow (`let`, branch, destructure, variant arms + guards).** A value-position `match` now dispatches **bare-variant head arms** (`Color::Red -> …`, by P2.3 tag — the same `icmp eq` shape a literal arm uses; the head `TypeId` is read off the CST and `ck_lower ↛ ck_resolve`, so the driver resolves each arm head to its tag via `ck_types::read_variant_pattern_head` → `VariantTags` and threads a span→tag `MatchArmTags` map in, the `MemTypes` precedent) and **`when` guards** (a `false` guard falls through to the next arm, so a guarded catch-all does not end the chain; TY7 guarantees a following unguarded cover). A bare-variant `data` parameter passes as one `i64` tag word. Gates `tests/corpus/match_variant` (exit 42) + `match_guard` (exit 43 = guard-TRUE `1` + guard-FALSE fall-through `42`). **Variant-payload destructure remains a value-types follow-on** — no payload-variant layout exists yet (P2.3 is a lone tag), so a variant arm *with* subpatterns is a real `Unsupported` at lowering (`record::project_field` destructures it once that layout lands). Also still ⬜: `for`/ranges, and (for `[..rest]`) reading `rest[i]` back / a freestanding list-alloc.) |
| **8** | Calls, recursion bounds | [R3-calls-recursion.md](R3-calls-recursion.md) | function application, call frames, lambdas (explicit captures in Floor IR), **recursion-depth bounds enforced** per [[project_recursion_bounds]] (compile-time call-graph check, contributes to actor arena sizing) | a recursive helper with declared depth runs; an undeclared-bound recursion is a compile error | 🟡 (S1: **non-recursive user-fn application with parameters** landed — a `spawn` / `fn main` body calls a user `fn` that takes + uses params, n≥0 uniform. S2: **`String` `+` concatenation** landed — `"a" + name` lowers to the interim host allocator `ck_rt_alloc` + `memcpy` (design-sanctioned per [M1](../memory-model/M1-arena-substrate.md); M1/R8 supersedes it with arenas), `ckc run tests/corpus/greeter` prints `Hi, world`. Lambdas, recursion + recursion-depth bounds/E0901 still ⬜) |
| **9** | Unhappy path | [R4-unhappy-path.md](R4-unhappy-path.md) | typed error values, `return`, `catch`, **`defer` desugared in Floor IR**, error propagation | `trap<UserError>` fires; `defer` runs on the error path | ⬜ |
| **10** | Raise path | [R5-raise-path.md](R5-raise-path.md) | `Panic::raise`, raised payloads, stack unwinding via system unwinder + Floor-IR-emitted unwind tables (OOM and StackOverflow as catastrophic-condition errors; OOM upcall itself in order 17) | `trap<_>` fires for a deliberate `Panic::raise` | ⬜ |

### Phase C — effects (orders 11–12)

| Order | Slice | Spec | What it lands | Gating fixture | Status |
|---|---|---|---|---|---|
| **11** | Mocked effects | [R6-mocked-effects.md](R6-mocked-effects.md) | effect dispatch via compile-time DI (per [[project_provider_binding_config]]); `test { }` mock blocks lowered as synchronous-local providers (`state` / `fn` / `seed fn`) | a test with a mocked effect asserts on the mock; effect-call meta events emit | ⬜ |
| **12** | Native leaf | [R7-native-leaf.md](R7-native-leaf.md) | the crossing intrinsic exposed by the floor library; first real provider `Time::now → clock_gettime` | a test against the real `Time` provider; meta event shape-identical to its mock | ⬜ |

### Phase D — concurrency & supervision (orders 13–15)

| Order | Slice | Spec | What it lands | Gating fixture | Status |
|---|---|---|---|---|---|
| **13** | Lifetimes & supervision | [R9-lifetimes-supervision.md](R9-lifetimes-supervision.md) | `Ephemeral` / `Singleton` / `Bound`, supervisor restart, `despawn` — thickens the order-5 substrate | a supervised child dies and restarts; the meta stream shows the restart | 🚫 |
| **14** | Multi-actor messaging | [R8-the-floor.md](R8-the-floor.md) | `send` / `receive` between user actors; ownership-on-`send` transport (serialize per [[project_send_is_serialize]]); user-facing `spawn` return shape | `MessageSent` / `MessageReceived` between two user actors | 🚫 |
| **15** | As-if optimizer | [R10-as-if-optimizer.md](R10-as-if-optimizer.md) | per-actor tier selection in the lowering (direct-call / one-foreign-call / full-floor per [[project_plural_lowerings]]); multi-carrier / work-stealing in the floor | whole prior corpus re-runs under optimization with **meta-stream diff of zero** against naive lowering | 🚫 |

### Phase E — upcalls (orders 16–17)

| Order | Slice | Spec | What it lands | Gating fixture | Status |
|---|---|---|---|---|---|
| **16** | OOM upcall | [R11-oom-panic-upcall.md](R11-oom-panic-upcall.md) | allocator upcalls a first-class `Panic::raise(OutOfMemory)` on bound exceed; integrates with the bounded-everything family ([[project_bounded_collections]], [[project_recursion_bounds]]) | `trap<OutOfMemory>` fires under a constrained arena | ⬜ |
| **17** | Deterministic replay | [R12-deterministic-replay.md](R12-deterministic-replay.md) | scheduler records its ordering decisions via an upcall; replay seed; divergence reports | a recorded concurrent test replays to an identical meta stream | 🚫 |

## Phase narrative

### Foundation (orders 1–4): the pipeline

Get the engine alive end-to-end. After F1+F2 a literal-returning function compiles to a real binary. After F3 that binary runs in a container the host orchestrates. After F4 the binary can emit `MetaEvent`s the host streams in real time. Nothing the language can express yet beyond a literal value, but every artifact downstream slices will produce now has a path from source to observable behavior.

### Phase A (orders 5–6): the harness is alive

Order 5 stands up the floor library's substrate (supervisor + arena + carrier). Order 6 makes `Assert::check` work — compiled this time, not interpreted. The harness's `Trap` reconciliation against the meta stream is wired. From order 6 onward, the corpus accumulates real fixtures.

### Phase B (orders 7–10): pure behavior

Widening the lowering and the floor library to cover any *pure* CkLang program. Order 7 lands bindings + control flow. Order 8 lands function application — and locks in the recursion-bound discipline so the actor arena pass works end-to-end. Order 9 lands the unhappy-path machinery, with `defer` desugaring living in the Floor IR pass (the user's 2026-05-28 decision). Order 10 lands `Panic::raise`, using the system unwinder + unwind tables Cranelift emits.

**Pipeline unification — type-checking in the run/test path (A1): ✅ done.** `ckc run` / `ckc test` were resolve-only — they lowered straight to codegen without the `ck_types` cascade, so a type/effect error surfaced as a codegen "Unsupported" panic rather than a diagnostic. As of A1 both paths run the *same* cascade the single-file path runs (signature lift + coherence / trait-method / field-type / field-rule / payload tables + `check_fn_body`), **project-global over the whole closure** (app + injected stdlib) and **before** lowering; the resolve-only fork is deleted. An app-owned type/effect error is now a rendered `FrontEnd` diagnostic that blocks the run. The driver *calls* `ck_types`' public API (integration only, `ck_driver/src/compile/typecheck.rs`); it does not modify the type checker. Residual: an actor `spawn`-slot body itself is a non-`fn` slot `ck_types` has no public check entry for yet (a later TY2-actor-extension slice) — its `fn` callees **are** checked.

### Phase C (orders 11–12): effects

Order 11 lands compile-time DI for effect dispatch — `test { }` mock blocks become synchronous-local providers, linked in directly at compile time. Order 12 introduces the crossing intrinsic and the first real provider; the gate is that the real `Time::now` meta event has the same shape as the mocked one.

### Phase D (orders 13–15): concurrency

Order 13 thickens the supervisor with restart + lifetime kinds. Order 14 lands `send`/`receive` between user actors. Order 15 lands the as-if optimizer — the corpus from every prior phase re-runs under it with a zero meta-stream diff.

### Phase E (orders 16–17): upcalls

Order 16 makes OOM a first-class panic via the allocator upcall, completing the bounded-everything family. Order 17 lands deterministic replay: the scheduler records its ordering, the harness replays.

## How this integrates with `slices.md`

When a runtime or lowering slice lands: assign it a global number in [../slices.md](../slices.md), move its row to **Done** there, point at the spec file in this directory or in [../lowering/](../lowering/README.md). The `F*` / `R*` labels are stable per-directory identifiers; never global slice numbers. The **Order** column above is this doc's landing sequence across both directories.

## Status legend

Same as [../slices.md](../slices.md): ✅ landed · ⏳ in progress · ⬜ not started, design locked · 🚫 blocked on an open design item.
