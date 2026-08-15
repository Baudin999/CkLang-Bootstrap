# plan_stdlib — the stdlib earns its home

> STATUS: RATIFIED — questions.md #53 (watcher, standing delegation,
> 2026-08-15; owner may veto). The promotion law is the owner's (verbal,
> 2026-08-15); clause 3 confirmed (semantics-clean is the bar), the two-root
> migration sanctioned (duplicate = ERROR; mechanism dies whole), the
> snapshot approved to plan into P2 (byte-identity is the standing gate).

---

## 0. The one-paragraph answer

The stdlib lives in `tests/corpus/stdlib`, which misstates what it is — the
real library every program compiles against, fault-gated and pinned. It moves
to `src/cklang/stdlib`, **one module at a time, and a module NEVER moves with
its debt** (owner, 2026-08-15): promotion is EARNED by being clean, and
whatever still lives in the staging directory IS the task list — machine
visible, shrink-only, gated. When staging empties, the fallback root is
deleted and v0.1 is a fact, not a label. Separately, the test pipeline gains
an honest speedup: not a linked `stdlib.o` (separate compilation contradicts
the whole-program proofs), but a serialized post-check SNAPSHOT of the
stdlib's app-independent front half, gated by byte-identity of the emitted
binaries.

---

## 1. IST — what exists today

- **One root**: every entry point takes `--stdlib tests/corpus/stdlib`; the
  driver loads the stdlib as its own project first and RESUMES the app into
  it (`ck_load::load_project_resumed`) — the two-step load the snapshot (§2.3)
  will exploit. A stdlib that does not itself compile refuses every entry
  with the `STDLIB FAULT` banner (`ck_driver/tests/stdlib_faults.rs`).
- **The debt is measured, per file**: the condemned-allocation register
  (`architecture/alloc.rs`, M1, frozen shrink-only per #49) rows for the
  stdlib today: Meta 16 · Prelude 13 · Clock 7 · Bytes 4 · Test 4 · Time 4 ·
  Types 3 · RouteParser 2 · Arena 1 · Mailbox 1 · Ring 1 — **11 modules,
  56 sites**. Everything else is condemned-clean in its text.
- **Two traps the count alone misses**:
  - `Alloc.ck` / `Arena.ck` are nearly count-clean because they are the
    condemned surface's own HOME (definitions don't count as call sites).
    They are named for whole-file retirement (`plan_determinism.md`:
    "`Arena::alloc` has no caller and `Arena.ck` deletes whole").
  - `List.ck` is text-clean while its SEMANTICS ride the compiler-side
    interim (`ck_lower/src/lower/list_lower.rs`: the element buffer is one
    `ExprKind::Alloc` — the bootstrap's growable arena-backed List). The
    debt is Rust-side, invisible to a `.ck` grep.

---

## 2. SOLL — the design

### 2.1 The promotion law (owner, 2026-08-15 — binding)

**A module NEVER moves with its debt.** `src/cklang/stdlib` admits a module
only when ALL of:

1. **Zero condemned sites** in its text (no M1 row may ever point into
   `src/cklang/stdlib` — that invariant is the new arch rule, error-level).
2. **Not named for retirement** — a module whose existence is the debt
   (`Alloc.ck`, `Arena.ck`) never promotes; it dies in staging.
3. **No compiler-side interim serving it** [#53 asks whether this clause is
   the owner's intent]: a module whose semantics the compiler still lowers
   through a condemned shape (`List.ck` via the alloc interim) stays until
   the placement family retires the interim.
4. **No open owner question against it**, and it compiles clean as part of a
   staging-free closure of its own dependency cone.

What remains in staging is therefore EXACTLY the task list, and every
retirement slice ends with a move. The staging module list is pinned
shrink-only (an arch test in the same family as M1); the promotion commit
deletes the staging file and the pin row in one motion.

### 2.2 The two-root load (the migration mechanism)

During migration the loader takes both roots — promoted first, staging as
fallback. **A module may exist in exactly one root**; a duplicate is a load
ERROR, not a shadowing rule, so the two-stdlib limbo cannot exist silently.
Scripts, the probe recipe, and `stdlib_faults.rs` flip to the two-root form
in the same slice that creates the promoted root. When the staging pin list
reaches zero rows, the fallback root and the two-root code are DELETED in
the closing slice — the mechanism is scaffolding and dies as one thing.

### 2.3 The snapshot, not the linker (the speedup)

**Ruled out**: linking a precompiled `stdlib.o` into test binaries. The
proofs are whole-program — the Σ-offset record law, per-unit trail
capacities, generic stamping over APP types (`List<Disc>`), coherence keyed
over app impls. A `stdlib.o` freezes answers the program has not asked yet;
that is separate compilation, and the language does not have it.

**Ruled in** (design to ratify, #53): the stdlib's front half — load, parse,
resolve, check as its own project — is app-independent and already runs as a
distinct first step (`load_project_resumed`). Serialize THAT: a post-check
snapshot (CST/HIR + tables), keyed by a content hash of the promoted root,
loaded instead of re-deriving on every one of the hundreds of test
invocations. The honesty gate is absolute and mechanical:
`reproducible_emit` extended with a cached-vs-fresh case — **the same app
emitted through the snapshot and through the cold path must be
byte-identical**; a snapshot that changes any answer is a red gate, never a
fallback. Cache invalidation is by hash equality only — no timestamps, no
"probably fine".

---

## 3. Staging

**P0 — ratify and inventory.** #53 ruled; the promotion criterion's clause 3
settled; the full first-wave list produced by running the criterion over
every module (the 11-row register + the retirement-named + the
interim-served), recorded HERE as the initial staging pin list.

**P1 — the root and the first wave.** `src/cklang/stdlib` created; the
criterion-passing modules MOVED (git mv, history preserved); the two-root
load + duplicate-refusal landed; the staging pin list landed shrink-only;
the M1 "no row under src/cklang/stdlib" invariant landed; scripts + probe
recipe + `stdlib_faults.rs` flipped. One slice, one cutover, no dual limbo.

**P2 — the snapshot.** The serialized front half + hash keying + the
cached-vs-fresh byte-identity gate. Lands only after P1 (the cache keys on
the promoted root).

**P∞ — the ratchet runs.** Every debt-retirement slice (the placement family
first — #49/#51 made it the global front of queue) ends by promoting the
modules it cleaned. Staging empties; the closing slice deletes the fallback
root, the two-root loader, and this plan's scaffolding sections.

---

## 4. Risks

- **The first wave may be small.** Prelude (13 sites) and Meta (16) are in
  every closure; until they promote, EVERY program still needs staging, so
  the two-root load is load-bearing from day one — which is why duplicate
  refusal must be an error, not a warning.
- **Snapshot staleness is the classic cache lie.** Hash-keyed only, and the
  byte-identity gate is the slice's landing gate, not an optional check.
- **`.ckh` siblings and `Grammar.ckx`/`LiteralDSL.ck`** ride with their
  modules; the criterion applies to the pair as one unit.

---

## 5. Open decisions (owner) — asked as questions.md #53

1. Clause 3 of the promotion law: does a compiler-side interim serving a
   module block its promotion (List.ck stays), or is text-clean the bar?
2. The two-root load with duplicate-as-error — sanctioned as the migration
   mechanism (it is scaffolding and dies with the last promotion)?
3. The snapshot design (§2.3) — approved to plan into P2 slices, with
   cached-vs-fresh byte-identity as the landing gate?
