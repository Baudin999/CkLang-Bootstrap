# Decisions — corpus diagnostics: one role-aware, ratcheting surface (2026-06-01)

**Purpose.** Authoritative design for how the **corpus** (`tests/corpus/`) is
checked against the **unfinished bootstrap compiler**. It replaces a haphazard
pair of overlapping, disagreeing test surfaces with one coherent model. Sibling
in spirit to [`tests/corpus/README.md`](tests/corpus/README.md), which describes
*what the corpus is*; this doc owns *how its diagnostics are declared and
gated*. Where something is **LOCKED**, make the code and `tests/corpus/README.md`
match it. Where it is **OPEN**, do not invent an answer.

The thesis in one line:

> A corpus app is the **full intended language**; the compiler that reads it is
> **unfinished**. The gap between the two is **declared, per app, next to the
> app** — never hidden in a harness — and **reconciled both ways** so the gap
> can only shrink, never silently drift.

---

## 1. Why this doc exists — the problem today

The corpus is real programs written in future CkLang ([corpus
README](tests/corpus/README.md) · "real and meaningful"). Run through today's
front-end they emit diagnostics — a *different set per app*. We need to (a) see
those diagnostics, and (b) pin them so that when the compiler grows and a
diagnostic disappears, a gate goes red and forces the expectation to be updated
(the ratchet — warnings-are-errors, errors-at-the-core).

What we have instead is **two surfaces that disagree**:

| | parser smoke (`ck_parser/tests/corpus.rs`) | `trap.md` reconcile (`ck_driver/tests/corpus.rs`) |
|---|---|---|
| pipeline depth | **parse only** | parse **+** resolve (full single-file front-end) |
| files covered | **every `.ck`**, including `config.*.ck` | **`Main.ck` only** |
| on a diagnostic | **prints, never fails** (informational) | **asserts** (ratchet) |
| sees, on `helloWorld` | `E0009` on `config.dev.ck` | `E0301` on `Main.ck` |

Three concrete defects fall out of this:

1. **They contradict.** The smoke calls `helloWorld/Main.ck` "OK" (it parses)
   while the reconcile traps `E0301` on it (it does not *resolve*). Both are
   right about their own phase, but a reader cannot get one true picture.
2. **Config noise.** The smoke feeds `config.dev.ck` — the config DSL, *not a
   module* — to the *module* parser, which demands a `mod` header and emits
   `E0009`. That diagnostic is an artifact of running the wrong parser over the
   file, not a statement about the program. It fires for every `config.*.ck`.
3. **Partial, silent coverage.** The reconcile only loads `Main.ck`. Multi-file
   apps (`route`, `todo`) and config/env files are simply outside the ratchet,
   with nothing recording that they are uncovered.

---

## 2. The unified model (LOCKED)

One harness. One source of truth per app. The following are settled because
they fall straight out of existing principles:

1. **One core, two modes.** A single corpus-diagnostics harness owns one
   file-classification pass and one diagnostic-collection pass. It exposes:
   - **gate mode** — reconcile actual diagnostics against the declared
     `trap.md`, *assert* clean. Runs under plain `cargo test`. This is the
     ratchet.
   - **inspect mode** — *print* per-file diagnostics for a human. Runs under
     `scripts/test.sh --corpus[:NAME[:FILE]]`. Informational.
   Because both modes read the same classified files and run the same pipeline,
   **they cannot disagree** — the failure of the two-surface design.

2. **Role-aware: never parse a non-module as a module.** Every file in an app
   is classified by role (§3) and only ever handed to the parser for *its* role.
   This deletes the `E0009`-on-config noise at the root rather than tolerating
   it.

3. **Full pipeline, all phases.** The harness runs the deepest front-end that
   exists today and collects diagnostics from *every phase it reaches* (parse,
   then resolve, later types/lowering). A `trap.md` therefore naturally holds a
   mix of `E00xx` (parse), `E03xx` (resolve), … codes. The phase is implied by
   the code; it is not recorded separately.

4. **Declared next to the app, reconciled both ways.** Each app's expected
   diagnostics live in its own `trap.md` (§4). Reconciliation is
   strict-exhaustive via `ck_cktest::reconcile_diagnostic_traps` — the *same
   engine* `.cktest` `# trap` blocks use: a declared
   trap that no longer fires is `unfired` (the compiler grew → ratchet down); a
   diagnostic with no declared trap is `untrapped` (regression, or new surface to
   declare). `trap.md` is a **ratchet, not a waiver** — every line is a declared,
   justified known-gap, and the file is the machine-readable record of exactly
   how far the compiler is from the intended language.

5. **No silent caps.** Anything the harness does *not* cover — a parked
   multi-file app, an unparsed config file — is named explicitly, in the
   coverage manifest (§6) and in `inspect` output. "Uncovered" is never the same
   as "clean."

---

## 3. File roles (LOCKED)

Within `tests/corpus/<app>/`, every file has exactly one role, decided by name
(mirrors [corpus README](tests/corpus/README.md) · "Module files are PascalCase
… `config.*.ck` and `.env.*` are not modules"):

| Role | Match | Parser | In the ratchet? |
|---|---|---|---|
| **Module** | `PascalCase.ck`, `PascalCase.ckh` | module front-end | **yes** — full pipeline, diagnostics reconciled |
| **Config** | `config.*.ck` | config DSL (when it exists) | **deferred** (§6) — never the module parser |
| **Env** | `.env.*` | none (flat `KEY=VALUE`) | **no** — not CkLang |
| **Manifest** | `project.ck` | manifest reader | covered by loader tests, not here |

The classifier is the single gate that prevents a non-module from ever reaching
the module parser. `config.*.ck` is *recognised and skipped by the module
surface*, not *fed to it and forgiven*.

---

## 4. `trap.md` format (LOCKED)

One `trap.md` per app, at the app root. It is human-readable prose with one
machine-read fenced block **per module file**, each under a `###` heading naming
that file:

```markdown
### Main.ck

​```trap
E0301: 37, 5
​```

### Parser.ck

​```trap
E0701: 12, 3
E0702: 19, 8
​```
```

- Each block uses the **exact `.cktest` `# trap` line grammar** —
  `E####: line, col`, 1-based, column counted in Unicode scalars — parsed by the
  shared `ck_cktest::parse_trap_lines` (which reuses `parse_trap_line`). Corpus
  traps and fixture traps read identically; the line format has one owner.
- A heading whose file has **no** module diagnostics carries an **empty** block
  (documents "checked, currently clean"); a file with diagnostics and **no**
  heading is `untrapped` and fails — declaration is mandatory, not optional.
- Single-module apps (`helloWorld`, `greeter`) have exactly one `### Main.ck`
  block. The single-block shorthand the first cut of `helloWorld/trap.md` used is
  superseded by the per-file heading form so multi-file apps need no new format.
- An app with **zero** module diagnostics across **all** files ships **no**
  `trap.md`; the harness then asserts it compiles clean.

Reconciliation is per file: for each module file the harness lowers its actual
diagnostics to `TrapLine`s and reconciles them against that file's block. Codes
remain greppable (`grep E0301 tests/corpus/*/trap.md`) — verbosity for
grep-friendliness is the intent.

---

## 5. The harness (LOCKED placement, mechanism)

- **Lives in `ck_driver`** (`crates/ck_driver/tests/corpus.rs` + a small support
  module), because the full front-end (`load::front_end`,
  `app::load_diagnostics`) lives there. The parser-only smoke in
  `ck_parser/tests/corpus.rs` is **retired** — its parse-only, all-files,
  never-fail behaviour is exactly the haphazard surface this design removes; its
  human-visibility value is preserved by *inspect mode*, which is role-aware and
  phase-complete.
- **Onboarding an app is data, not code.** A single data-driven test sweeps the
  coverage manifest (§6); adding an app is one manifest entry plus its `trap.md`,
  **never a new `#[test]`**. (This corrects the first cut, which grew one test
  per app.)
- **Both modes share the core**: classify files (§3) → run the pipeline → lower
  to `TrapLine`s. Gate mode reconciles + asserts and reports *every* failing app
  at once (accumulate, don't panic on the first). Inspect mode prints.

---

## 6. Coverage staging (LOCKED shape, dated state)

The bootstrap loader is **single-file today** (`load_program` loads one `.ck`;
nested-path / stdlib-unit / multi-file closure resolution is the pending slice).
The harness is honest about this through an
explicit **coverage manifest**: each app is tagged with its coverage state, and
nothing is silently dropped.

| App | State (2026-06-01) | Reason |
|---|---|---|
| `helloWorld` | **reconciled** | single module (`Main.ck`); loads today |
| `greeter` | **reconciled** | single module; its `test fn` body is `;`-terminated per `docs/syntax.md` (the former OPEN-1 was a stale doc question, §7), so the only gaps left are two stdlib-unresolved `E0301`s (`Log`, `LogLevel`), declared in `greeter/trap.md` |
| `noop` | **reconciled** (clean) | single module, no diagnostics |
| `counter` | **parked: triage** | single-file, but its actor-messaging surface (`send`/`receive`/`data` variants) isn't fully parsed yet; its diagnostics need the gap-vs-defect call (§7) before trapping. Best next onboard |
| `route`, `todo`, `calc` | **parked: multi-file** | need closure resolution; loading a module file alone would manufacture cross-module-unresolved noise, not real gaps |
| `assertions`, `invalid-actor-body` | **parked: runtime-gated** | covered by dedicated runtime/negative `#[test]`s in the harness, not by `trap.md` |
| `stdlib` | **reconciled** | not a runnable app, but in the corpus to answer *does it compile* — reconciled at full front-end depth (not merely parsed); mostly self-contained, the few gaps (`intrinsic` bodies, the `Memory` closure ref, the builtin-`Assert` duplication) declared in `stdlib/trap.md`. The old parser-only gate (`ck_parser/tests/corpus_stdlib.rs`) is retired — subsumed |
| `types` | **parked: not an app** | type-system corpus, not a runnable app; no trap gate yet |
| every `config.*.ck` | **parked: no config parser** | a config-DSL parser does not exist yet; until it does, config files are classified and skipped, not module-parsed |
| every `.env.*` | **out of scope** | not CkLang |

When closure resolution lands, parked multi-file apps move to **reconciled** and
gain per-file `trap.md` blocks. When a config-DSL parser lands, `config.*.ck`
gets its own role-appropriate diagnostic surface, reconciled the same way. Each
transition is a manifest edit, visible in review.

---

## 7. The discipline the harness forces: gap vs. defect

Every diagnostic a corpus app emits is one of two things, and the harness forces
the call before a `trap.md` line is written:

- **Compiler gap** — the language construct is real and intended, the compiler
  just doesn't implement it yet → **trap it** (it will ratchet away).
- **Source/doc defect** — the corpus wrote something the language does *not*
  sanction → **fix the source**, never trap it. A trap must never launder a real
  mistake into "expected."

This is not bookkeeping; it catches genuine defects. **Onboarding `greeter`
surfaced one — a source/doc defect that masqueraded as an open question
(formerly "OPEN-1"):**

```
test fn greet_uses_the_name(l: Log) {
  greet("Vincent")                                  // statement 1, no `;`
  Assert::equal(l.entries[0].message, "Hi, Vincent", …)   // E0036 here
  …
}
```

The parser emitted **`E0036` "expected `}` to close block"** at the *second*
statement. The single-expression bodies elsewhere (`Log::info(…)`) parse fine;
only this multi-statement body tripped it. The triage question was: is
newline separation of statements **intended** (→ parser gap, trap `E0036`) or
must statements be **`;`-terminated** (→ `greeter`'s body, *and the example in
`docs/effects.md` it was copied from*, are defects to fix)?

`docs/syntax.md` already answers it, unambiguously: "**`;` terminates every
statement**" and "**newlines are not statement terminators** — whitespace,
including newlines, is trivia." The grammar was never unsettled; the
`docs/open-questions.md` "`;`-terminating the line" phrase is a *settled*
trailing-expression rule, not an open separation question. So this is a
**defect**: `greeter`'s body and the `docs/effects.md` `say_hello` test it was
copied from were both missing their `;`. Both were fixed (the matching one-line
`say_hello_*` tests in the same doc were already correctly `;`-terminated), the
`E0036` is gone, and `greeter` onboarded reconciled — never a trap to paper
over. The corpus harness did its job: it forced a real defect out of hiding.

---

## 8. Open questions

- **OPEN-1 — statement separation.** *Resolved 2026-06-02 — not actually open.*
  `docs/syntax.md` was already definitive: `;` terminates every statement and
  newlines are trivia. `greeter`'s body and the `docs/effects.md` `say_hello`
  test were missing-`;` defects, now fixed; `greeter` is onboarded reconciled
  (§7). Kept here as a resolved entry so the history is legible.
- **OPEN-2 — config diagnostics in the ratchet.** Once a config-DSL parser
  exists, do `config.*.ck` files get their own `trap.md` blocks (so a typo'd
  `Log <- Nonexistent` is gated), or are config errors gated elsewhere? Leaning
  toward "same mechanism, config role," but deferred until the parser exists.
- **OPEN-3 — multi-file trap location for `.ckh`/`.ck` pairs.** A paired module
  (`Route.ckh` + `Route.ck`) is one module across two files. Confirm whether its
  block heading keys on the module name or carries one heading per file. Decide
  when closure resolution lands and the first paired app onboards.

---

## 9. Migration plan (from today's state)

All six steps **landed 2026-06-02** in `ck_driver/tests/corpus.rs`.

1. ✅ **File-role classifier** in the corpus harness; `config.*.ck` / `.env.*` /
   `project.ck` are classified and skipped by the module surface (kills
   `E0009`-on-config). — *implements §3*
2. ✅ **`trap.md` generalised to per-file `### <File>` blocks**;
   `helloWorld/trap.md` rewritten into the heading form (and trimmed from prose
   to a trap file). — *implements §4*
3. ✅ **`COVERAGE` manifest replaces the per-app sweep list** (§6); the
   data-driven gate reads it, and `coverage_manifest_names_every_corpus_folder`
   fails if any folder is unlisted (or any entry stale). — *implements §5, §6*
4. ✅ **Inspect mode** (`corpus_inspect`, role-aware + full-pipeline) added and
   the parser-only smoke `ck_parser/tests/corpus.rs` **retired**;
   `scripts/test.sh --corpus` repointed at the new harness. — *implements §5*
5. ✅ **OPEN-1 retired as a defect, not resolved as a question** (`docs/syntax.md`
   was already definitive): `greeter`'s body and the `docs/effects.md` example
   were missing-`;` defects, now fixed; `greeter` is onboarded reconciled with a
   `trap.md` for its two stdlib-unresolved `E0301`s. The same `;`-rule clears the
   `E0036` half of `counter`'s triage (it stays parked for its other unparsed
   actor-messaging surface). — *implements §6*
6. ✅ **[`tests/corpus/README.md`](tests/corpus/README.md)** updated to describe
   the one unified surface. — *keeps the canonical corpus doc honest*

Nothing here weakened a gate — it made one honest gate out of two
half-gates.
