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
- **`src/cklang/stdlib` holds:** Assert · Bounds · Bytes · Floor ·
  Operators · Panic · Prelude · Types (`.ckh` siblings ride with their
  modules) — zero condemned sites, scanned 2026-08-16. Its gates: it checks
  clean as its own root (`stdlib_composes_silence.rs`), and a condemned site
  copied into it fails M1 INDIRECTLY — a new site breaks `alloc.rs`'s
  both-sides count (380, shrink-only). The DIRECTIONAL rule §2.1(1)/§5.1
  names — "no M1 row may point under `src/cklang/stdlib`" — is **not
  written**: no file under `architecture/` mentions `src/cklang` (probed
  2026-08-16). Unpaid bill, §3.
- **The one sanctioned verification** of the standalone compiler is
  `scripts/selfhost-verify.sh` (2026-08-16): V1 `check`, V2 `test`, both
  against `src/cklang/stdlib`, and it refuses a `--stdlib` argument — the
  flag not existing is the guard. V1 is green; V2 is red on the blocked
  entry below.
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
  `while<N>` lowering demanded them.)
- **BLOCKED — the test floor stays out (2026-08-16).** `ckc test
  src/cklang/compiler --stdlib src/cklang/stdlib` refuses: the driver
  requires `Test::run_one` as a CkLang body alongside `TestBootstrap::{begin,
  finish}` and `Assert::soft_check` (`ck_driver/src/compile/testfloor.rs`,
  `test_wiring`), and only `Assert.ck` is in the root. `Test.ck` FAILS
  §2.1(1): M1 row `("tests/corpus/stdlib/Test.ck", 4)` — the two per-test
  4096-byte regions `run_one` acquires and releases (Test.ck:48/49/59/60).
  Copying it verbatim would add four condemned sites to a shrink-only,
  allow-list-closed inventory; there is no lawful copy. `TestBootstrap.ck`
  alone buys nothing (the wiring needs all four fns) and speculative entry is
  forbidden by the bullet above. **The entry is the TAIL of the placement
  family's retirement slice** — when `run_one`'s regions become a declared
  instance at a compiler-computed location, the cleaned `Test.ck` enters and
  V2 goes green. Until then `scripts/selfhost-verify.sh`'s V2 leg is red and
  names this bill.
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
