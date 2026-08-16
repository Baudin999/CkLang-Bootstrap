# plan_stdlib — the stdlib earns its home

> STATUS: RATIFIED (#53, watcher under standing delegation, 2026-08-15) and
> AMENDED by owner ruling 2026-08-16: **the roots are PER-COMPILER.** The
> promotion bar (§2.1) and the snapshot design (§2.3) stand unchanged; the
> two-root load with duplicate refusal is deleted from the design — it
> served a migration this ruling ended.

---

## 0. The one-paragraph answer

Two compilers, two roots, no other pairing. The bootstrap (`ckc`, Rust) and
everything it answers to — `tests/corpus/`, `tests/capability/`, the matrix
— compile against `tests/corpus/stdlib`. The standalone compiler
(`src/cklang/compiler`, whose test suite is `tests/corpus_pure/`) compiles
against its own `src/cklang/stdlib`: `src/cklang/` contains everything
CkLang needs. A module ENTERS `src/cklang/stdlib` only clean (§2.1) — entry
is earned, never inherited — and entry is by COPY: the copy in
`tests/corpus/stdlib` keeps serving the bootstrap until Law 5 kills the
bootstrap, its corpus, and its root as one thing. Separately, the test
pipeline gains an honest speedup (§2.3): not a linked `stdlib.o`, but a
serialized post-check snapshot of a root's app-independent front half,
gated by byte-identity of the emitted binaries.

---

## 1. IST — what exists today

- **Two roots, wired (2026-08-16):** the selfhost entry points —
  `corpus_pure.rs`, `scripts/corpus-selfhost.sh`, `scripts/time-compile.sh`
  — take `--stdlib src/cklang/stdlib`; every bootstrap entry point takes
  `--stdlib tests/corpus/stdlib`. The driver loads a stdlib root as its own
  project first and RESUMES the app into it (`ck_load::load_project_resumed`);
  a root that does not itself compile refuses every entry with the
  `STDLIB FAULT` banner (`ck_driver/tests/stdlib_faults.rs`).
- **`src/cklang/stdlib` holds:** Actor · Assert · AssertActor · Bounds ·
  Bytes · Floor · Meta · Operators · Panic · Prelude · Program · Slots ·
  Supervisor · Test · TestBootstrap · Tick · Time · Types · Verdict (`.ckh`
  siblings ride with their modules) — zero condemned sites, scanned
  2026-08-16 under M1's own matching rule (`.ckh` excluded, doc blocks and
  `//` comments stripped).
  - **Verbatim copies of the bootstrap's file** (byte-identical, `cmp`-proved
    at entry): Actor · Program · Slots · TestBootstrap · Tick — each already
    carried no M1 row.
  - **Divergent-clean rewrites** (§2.2): AssertActor · Meta · Supervisor ·
    Test · Time · Verdict · Assert. Test (4 sites), Meta (16) and Time (4)
    entered by rewriting the acquisition away, never by copy; Verdict and
    Assert diverge in signature/surface only; Supervisor diverges in one
    line.
  - Its gates: it checks clean as its own root
    (`stdlib_composes_silence.rs`), and a condemned site copied into it fails
    M1 INDIRECTLY — a new site breaks `alloc.rs`'s both-sides count (380,
    shrink-only), which this slice leaves exactly where it found it. The
    DIRECTIONAL rule §2.1(1)/§5.1 names — "no M1 row may point under
    `src/cklang/stdlib`" — is **not written**: no file under `architecture/`
    mentions `src/cklang` (probed 2026-08-16). Unpaid bill, §3.
- **The one sanctioned verification** of the standalone compiler is
  `scripts/selfhost-verify.sh` (2026-08-16): V1 `check`, V2 `test`, both
  against `src/cklang/stdlib`, and it refuses a `--stdlib` argument — the
  flag not existing is the guard. **Both legs are green (2026-08-16):** V1
  clean, V2 `258 passed; 0 failed`.
- **The debt is measured per file** in the condemned-allocation register
  (`architecture/alloc.rs`, M1, frozen shrink-only per #49) — the register
  is the authoritative count, never a copy in prose.
- **Two traps the count alone misses:**
  - `Alloc.ck` / `Arena.ck` are nearly count-clean because they are the
    condemned surface's own HOME (definitions don't count as call sites).
    They are named for whole-file retirement (`plan_determinism.md`:
    "`Arena::alloc` has no caller and `Arena.ck` deletes whole").
  - `List.ck` is text-clean while its SEMANTICS ride the compiler-side
    interim (`ck_lower/src/lower/list_lower.rs`: the element buffer is one
    `ExprKind::Alloc`). The debt is Rust-side, invisible to a `.ck` grep.

---

## 2. SOLL — the design

### 2.1 The promotion law (owner, 2026-08-15 — binding)

**A module NEVER enters with its debt.** `src/cklang/stdlib` admits a
module only when ALL of:

1. **Zero condemned sites** in its text (no M1 row may ever point into
   `src/cklang/stdlib` — enforced error-level in `architecture/alloc.rs`).
2. **Not named for retirement** — a module whose existence is the debt
   (`Alloc.ck`, `Arena.ck`) never enters; it dies with the bootstrap's
   root.
3. **No compiler-side interim serving it** (#53 (1) CONFIRMED —
   semantics-clean is the bar; text-clean is a grep artifact): a module
   whose semantics the compiler still lowers through a condemned shape
   (`List.ck` via the alloc interim) stays out until the placement family
   retires the interim, and the retiring slice ends with the entry.
4. **No open owner question against it**, and it compiles clean as part of
   `src/cklang/stdlib`'s own closure.

### 2.2 Per-compiler roots (owner ruling, 2026-08-16)

Each entry point takes exactly ONE root, chosen by which compiler is being
built or tested — never by fallback, shadowing, or search order. The roots
are independent: a module present in both is two modules, each copy
answering its own compiler's gates, and the copies may diverge. There is no
cross-root rule of any kind; each root's own gates (§1) are the whole law.

### 2.3 The snapshot, not the linker (the speedup)

**Ruled out**: linking a precompiled `stdlib.o` into test binaries. The
proofs are whole-program — the Σ-offset record law, per-unit trail
capacities, generic stamping over APP types (`List<Disc>`), coherence keyed
over app impls. A `stdlib.o` freezes answers the program has not asked yet;
that is separate compilation, and the language does not have it.

**Ruled in** (#53 (3) APPROVED TO PLAN): a root's front half — load, parse,
resolve, check as its own project — is app-independent and already runs as
a distinct first step (`load_project_resumed`). Serialize THAT: a
post-check snapshot (CST/HIR + tables), keyed by a content hash of the root
it serializes, loaded instead of re-deriving on every one of the hundreds
of test invocations. The honesty gate is absolute and mechanical:
`reproducible_emit` extended with a cached-vs-fresh case — **the same app
emitted through the snapshot and through the cold path must be
byte-identical**; a snapshot that changes any answer is a red gate, never a
fallback. Cache invalidation is by hash equality only — no timestamps, no
"probably fine". #53 riders: the byte-identity check is a STANDING gate;
the snapshot is DERIVED STATE, never truth — regenerable at will, living as
a build artifact OUTSIDE both roots.

---

## 3. The queue

- **`src/cklang/stdlib` grows exactly as the standalone compiler's closure
  needs it**, each module admitted under §2.1 — never speculatively.
  (Bounds and Panic entered this way, 2026-08-16, when `ckc.ck`'s
  `while<N>` lowering demanded them; the eleven test-floor modules the same
  day, when `selfhost-verify.sh`'s V2 leg demanded them — see the entry
  below.)
- **PAID — the test floor entered its own root clean (2026-08-16).** This
  entry was BLOCKED: `ckc test src/cklang/compiler --stdlib
  src/cklang/stdlib` refused, because the driver requires `Test::run_one` as
  a CkLang body alongside `TestBootstrap::{begin, finish}` and
  `Assert::soft_check` (`ck_driver/src/compile/testfloor.rs`, `test_wiring`)
  and only `Assert.ck` was in the root — while `Test.ck` FAILED §2.1(1) with
  M1 row `("tests/corpus/stdlib/Test.ck", 4)`, the two per-test 4096-byte
  regions `run_one` acquired and released. The block named its own price:
  "when `run_one`'s regions become a declared instance at a compiler-computed
  location, the cleaned `Test.ck` enters and V2 goes green." That is what
  happened, and the bill is discharged rather than deferred.
  - **The demand.** `scripts/selfhost-verify.sh`'s V2 leg is the entry point;
    the transitive closure it demanded is eleven modules — Actor · AssertActor
    · Meta · Program · Slots · Supervisor · Test · TestBootstrap · Tick · Time
    · Verdict — probed by growing a scratch root until `ckc check` fell
    silent. `Slots` is demanded by the aggregator's `receive` slot (without it
    the instance is TRANSIENT: E0505, probed); `Tick` by the `ck_disarm` the
    desugar generates for EVERY actor. `Alloc.ck` is **not** demanded by any
    generated code — only by the three pages rewritten below.
  - **The design that retired the interim.** The verdict state was already a
    declared instance's (owner ruling #43); its MEMORY is now the same
    instance's declared fields. `AssertActor` declares `wire` and `entries` as
    two 4096-byte record-typed state fields (plus a 16-byte `clock`): the size
    is the record fold the compiler computes (docs/sizes.md · "The
    composition", `actor_size = header + sizeof(state)`) and the location is
    the placed field's, addressed by its record-layout offset over the
    instance's own registry base — the Supervisor.ck word-level idiom. The
    buffers are OVER-WRITTEN across the strictly sequential tests, never
    freed. Nothing acquires: `Test::run_one` is three calls and a flag, and
    `Meta`'s emits and `Time::now` take the placed region as a parameter.
  - **Entry ledger.** Verbatim (`cmp`-proved) — Actor, Program, Slots,
    TestBootstrap, Tick. §2.2 divergent rewrites — Test (4 sites → 0), Meta
    (16 → 0), Time (4 → 0), AssertActor (buffers as state), Verdict
    (region-free op signatures), Assert (gains the `soft_check` body),
    Supervisor (one line: the root's `spawn` emitted nothing — the residue this
    entry named, paid by the entry below, which also moved `TestBootstrap` off
    the verbatim list). **Contributed condemned sites: zero**, so M1's
    both-sides count (380) is unmoved.
  - **Proved, not asserted.** `selfhost-verify.sh`: V1 clean, V2 `258 passed;
    0 failed`. `corpus-selfhost.sh`: `ALL GREEN (64 rows, one ckc.ck
    compile)`. And the floor is not vacuous — a deliberately false predicate
    on this root reports `FAILED` with its real predicate text and hint, and
    the tests after it still pass, which is what proves the reused buffer is
    reset per test.
- **PAID — the root got its placed buffer, and `ActorSpawned` returned to the
  stream (2026-08-16).** The one residue the entry above left: this root's
  Supervisor emitted no `ActorSpawned`, because the root starts before any
  instance is rostered and the slice would not acquire a region to frame it in.
  Paid the named way, with no new mechanism.
  - **The design.** The root's record ends with two more declared fields —
    `clock: W2` (the kernel `timespec`) and `wire: W3` (the 22-byte record at
    word grain) — sized by the record fold the compiler computes (docs/sizes.md
    · "The composition": `actor_size = header + sizeof(state)`) and located by
    their record-layout offsets (560 / 576) over the root's own base, which for
    the root IS its id (the degenerate mint). The `AssertActor` idiom exactly,
    owner ruling #43; over-written, never freed. `Meta::spawned_root(wire, at)`
    joins the roster as the fifth emit, region-and-stamp as parameters like the
    other four, and it WRITES the two zero words at 12 and 14 that the
    bootstrap's fresh mapping used to hand it for free.
  - **Why the emit is not in the root's `spawn`.** Machine-checked, not
    reasoned: a diagnostic raised inside a receive-less actor's `spawn` prints
    the generated lifecycle — `let c = Main { id: 0::usize, … };
    ActorSpawn::spawn(c); ck_settle(sup, region)` — so the root's own address
    does not exist yet inside its `spawn`; `ck_settle` yields it only after.
    `TestBootstrap::begin` is the first site that holds it (`sup.id`), and the
    root's event is emitted there, before the roster's starts. That is the
    division `Bootstrap.ck` already makes for a child's lifecycle events.
  - **Proved on the stream, not in prose.** A one-test probe app run through
    `ckc test --stdlib src/cklang/stdlib`, its `meta.stream` decoded: BEFORE —
    `tag=5 TestStarted · tag=4 AssertEvaluated · tag=6 TestPassed`, no
    lifecycle record. AFTER — `@0 len=10 tag=0 ActorSpawned actor=0 kind_len=0
    parent_present=0` ahead of the same three, its 22 bytes `0a 00 00 00` +
    timestamp + ten zeroes, byte-for-byte the shape `ck_rt::wire` decodes.
  - **Contributed condemned sites: zero** (word-boundary scan of the five
    condemned forms plus `Floor::mmap`/`munmap` over all five touched files,
    comments and doc blocks excluded). Gates: V1 clean, V2 `258 passed; 0
    failed` (unmoved), `corpus-selfhost.sh` `ALL GREEN (64 rows)`.
- **The unwritten directional rule (§1):** "no M1 row may point under
  `src/cklang/stdlib`" is asserted by §2.1(1) and §5.1 but exists nowhere in
  `architecture/`. A Rust change, so it answers to the cargo gate — until it
  is written, §2.1(1) is enforced only by M1's indirect both-sides count.
- **Every debt-retirement slice ends by making the cleaned module
  admissible** — the placement family first (#49/#51 made it the global
  front of queue).
- **The endgame is Law 5's, not this plan's:** the day `ckc.ck` compiles
  itself against the full oracle, the Rust bootstrap, `tests/corpus/`, and
  `tests/corpus/stdlib` die whole. There is no per-module deletion endgame
  and no root-emptying ceremony.
- **The snapshot (§2.3)** lands as its own slice, keyed on content hash,
  gated standing.

---

## 4. Risks

- **Snapshot staleness is the classic cache lie.** Hash-keyed only, and the
  byte-identity gate is the slice's landing gate, not an optional check.
- **`.ckh` siblings and `Grammar.ckx`/`LiteralDSL.ck`** ride with their
  modules; the §2.1 criterion applies to the pair as one unit.
- **Divergence between the two copies of a module is invisible by design**
  (per-compiler roots, §2.2). That is accepted: each copy answers its own
  compiler's gates, and the bootstrap's copy has a death date (Law 5).

---

## 5. The three laws

1. **The entry bar is SEMANTICS-clean** (owner, 2026-08-15). A module
   enters `src/cklang/stdlib` only when no condemned site serves it — in
   its own text OR inside the compiler on its behalf (`List.ck` stays out
   until `list_lower`'s `ExprKind::Alloc` dies). Enforced error-level by
   the "no M1 row may point under `src/cklang/stdlib`" rule.
2. **The roots are per-compiler** (owner, 2026-08-16). Bootstrap →
   `tests/corpus/stdlib`; standalone compiler → `src/cklang/stdlib`. One
   root per entry point, no fallback, no cross-root rule.
3. **The speedup is the PROVABLE LIBRARY ARTIFACT; a linked `stdlib.o` is
   refused forever, and so is JIT** (#54, owner 2026-08-15: the C#-assembly
   SHAPE, never its runtime). The artifact is checked HIR plus its proven
   facts, hash-identified, an input to COMPILATION, never to execution: all
   codegen happens whole-program at the consuming compilation. §2.3's
   snapshot is v0 of this format.
