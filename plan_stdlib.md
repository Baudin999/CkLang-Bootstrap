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
3. **No compiler-side interim serving it** (#53 (1) CONFIRMED —
   semantics-clean is the bar; text-clean is a grep artifact): a module
   whose semantics the compiler still lowers through a condemned shape
   (`List.ck` via the alloc interim) stays until the placement family
   retires the interim. RIDER: an interim-blocked pin row NAMES its
   Rust-side interim as the justification (allow-list law), and the
   retiring slice ends with the promotion.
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
in the same slice that creates the promoted root. #53 (2) SANCTIONED, and
BINDING: the duplicate refusal, the shrink-only pin list, and the "no M1
row under src/cklang/stdlib" invariant are all ERROR-LEVEL and land IN P1
— never later. When the staging pin list reaches zero rows, the fallback
root and the two-root code are DELETED in the closing slice — a two-root
load that outlives its migration is a workaround wearing a mechanism's
name (#53's own sentence).

### 2.3 The snapshot, not the linker (the speedup)

**Ruled out**: linking a precompiled `stdlib.o` into test binaries. The
proofs are whole-program — the Σ-offset record law, per-unit trail
capacities, generic stamping over APP types (`List<Disc>`), coherence keyed
over app impls. A `stdlib.o` freezes answers the program has not asked yet;
that is separate compilation, and the language does not have it.

**Ruled in** (#53 (3) APPROVED TO PLAN): the stdlib's front half — load, parse,
resolve, check as its own project — is app-independent and already runs as a
distinct first step (`load_project_resumed`). Serialize THAT: a post-check
snapshot (CST/HIR + tables), keyed by a content hash of the promoted root,
loaded instead of re-deriving on every one of the hundreds of test
invocations. The honesty gate is absolute and mechanical:
`reproducible_emit` extended with a cached-vs-fresh case — **the same app
emitted through the snapshot and through the cold path must be
byte-identical**; a snapshot that changes any answer is a red gate, never a
fallback. Cache invalidation is by hash equality only — no timestamps, no
"probably fine". #53 riders: the byte-identity check is a STANDING gate
(reproducible_emit's extension stays, not a one-time check); the snapshot
is DERIVED STATE, never truth — regenerable at will, living as a build
artifact OUTSIDE both stdlib roots; P2 lands only after P1 (the hash keys
on the promoted root).

---

## 3. Staging

**P0 — the inventory (the one unfinished item).** Ratification is DONE (#53).
Remaining: the full first-wave list, produced by running the criterion over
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

## 5. The three laws — RULED (questions.md #53, 2026-08-15). NOTHING in
## this plan is open; the only unfinished item is P0's mechanical inventory.

1. **The promotion bar is SEMANTICS-clean.** A module promotes only when no
   condemned site serves it — in its own text OR inside the compiler on its
   behalf (`List.ck` stays until `list_lower`'s `ExprKind::Alloc` dies).
   A pin blocked by a Rust-side interim NAMES that interim as its written
   justification, and the slice that retires the interim ENDS with the
   promotion. Enforced error-level by the staging pin list (shrink-only)
   and the "no M1 row may point under `src/cklang/stdlib`" rule.
2. **Migration is two roots, and a duplicate is an ERROR.** Promoted root
   first, staging fallback; one module in both roots refuses to load. The
   duplicate refusal, the shrink-only pin list, and the no-M1-row rule all
   land error-level IN P1 itself — never later. The whole mechanism is
   scaffolding: the last promotion's closing slice deletes the fallback
   root, the two-root loader, and the pin list in one motion.
3. **The speedup is the PROVABLE LIBRARY ARTIFACT; a linked `stdlib.o`
   is refused forever, and so is JIT.** (#54 ruled, owner 2026-08-15:
   the C#-assembly SHAPE, never its runtime — "CkLang is deterministic ON
   PURPOSE, THE COMPILER IS EVERYTHING.") The artifact is checked HIR plus
   its proven facts (types, effect rows, bounds, size attributes, generic
   templates), hash-identified, includable at any time — an input to
   COMPILATION, never to execution: all codegen happens whole-program at
   the consuming compilation; no runtime loading, no reflection, no
   runtime codegen of any kind. P2's snapshot is v0 of this format:
   post-check front half, keyed by content hash alone (no timestamps),
   stored OUTSIDE both roots as regenerable derived state, gated STANDING
   and error-level — cached-vs-fresh must emit byte-identical binaries;
   divergence is a red gate, never a fallback. P2 lands strictly after
   P1.
