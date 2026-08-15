# Testing

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — the gates that exist today, named. This is the one subject where the
IST section is a directory listing rather than a cell index, because the gates
*are* the artefact.

---

## SOLL

### Two frameworks, one shared idea

- **`test fn` / the effect `test {}` block** — user-program testing. Every
  `effect` declaration carries a mandatory mock; the compiler refuses an effect
  without one. See [effects.md](effects.md).
- **Compiler-level testing** — `.cktest` fixtures over the compiler itself.

Both share auto-DI and "the mock is the contract."

### A `test fn` asserts through the Assert actor

> **Owner ruling, 2026-08-13.** A `test fn` carries **`effect Assert`** in its
> row. `Assert::check(cond, msg)` is the effect operation and it **sends** to
> the Assert actor; results aggregate in that actor's state across the run and
> are reported at the end.

Asserting is therefore an ordinary effect in an ordinary row — visible in the
signature, resolved to a provider like any other. The ambient,
signature-invisible model is overturned; see [meta-stream.md](meta-stream.md).

**IST — bootstrap staging, not law.** The ruling above is the law; the table
below is how the bootstrap *reached* it and is retired the moment the last row
lands (3d is landed). Nothing in it is a design statement:

| slice | what it lands |
|---|---|
| **3a** | `effect Assert` declared in the stdlib, not the compiler; effect rows NAME-RESOLVE (E0506) |
| **3b** | a declared row threads a provider **instance** — today's DI binds `OpId → FnId`, so no provider value crosses a call |
| **3c** | actors on the `ckc test` path — the test entry starts none and drives no recurrence, and `Actor::start` / `.send` are actor-body rewrites |
| **3d** | the Assert actor; verdicts aggregate in its state; the four `Test` cell forms retire — **LANDED** (2026-08-14) |

The channel is the thing being built, and it turned out not to be a handle at
all. Owner ruling #43 re-cut it: a declared instance's location is a
**compile-time fact**, so an `Assert::check` ten frames deep reaches the
aggregator by a constant the compiler computed — never a cell, and never a
receiver threaded down the frames. What 3b landed is the roster-position id
that constant is keyed by.

### The commitments

> **Every language feature ships with the test fixture that exercises it.**
> **Every diagnostic the compiler can emit is reachable from a fixture.**

### The four validators

All four are required; they co-evolve with the compiler.

| validator | what it proves |
|---|---|
| assertion | the declared outcome matches the actual one |
| mutation | perturb the DI'd AST; at least one trap must break per mutant |
| fuzz | grammar-driven input yields a diagnostic and zero panics |
| static metric | LCOM, dependency direction, cyclomatic ceilings, forbidden imports |

### Trap rules (locked)

Order-any · multiplicity exactly-once-per-declaration · match depth is
structured fields · exhaustiveness strict.

`Testing::trap<T>(match, [message])` is the surface.

### Three layers, always

Every quality gate is an **error**, in three layers: unit test, pre-commit, CI.
Warnings are a migration state, never a steady state. Ratchets ratchet: a
threshold moves in the same commit as the fix. Every allow-list entry carries a
written justification. — `CLAUDE.md` §3

**IST — which layers this repo actually has.** `CLAUDE.md` §7 governs: this
repository runs **no CI and no git hooks**. The layers that exist today are the
unit tests (`cargo test --workspace`) and `./scripts/test.sh`, run **manually**.
Every gate is therefore written as a `#[test]` so that a single command is a
complete gate run; a gate that lives only in a script would have no layer at
all here.

### The capability matrix is the lookup

One `.cktest` per `(law, position)` cell, declaring what the compiler does with
it **today**. It is a lookup, not a belief. Reconciliation is strict in both
directions, so a cell that starts *working* fails as loudly as one that breaks.

- **Variants, never prose.** A failure names the error variant, so rewording a
  diagnostic cannot move a cell.
- **Five outcome forms**, one per line: `typecheck:` codes · `lower:` /
  `codegen:` variants · `runs:` an exit code · `tests:` a `ckc test` tally
  (`2 passed, 1 failed`). The declared form picks which command is asked, never
  what the answer is — a `tests:` cell that fails to compile still reports its
  real compile stage.
- **Authored, never blessed.** `CK_BLESS=1` round-trips a `# capability` block
  verbatim; bless can never silently re-declare what a cell does.
- **BROKEN is authored, never computed** — it is not derivable from the declared
  outcome. A rejection can be `WORKS` when refusing *is* the law.
- **Make cells discriminate.** Return a value only the correct behaviour
  produces; compiling clean proves little.
- Never copy a capability fact into prose. A prose copy is a second store that
  goes stale the moment a slice lands.

— [`tests/capability/README.md`](../tests/capability/README.md),
`CLAUDE.md` §3

### The corpus rule is the opposite one

`tests/corpus/` is **positive examples only** — each app is a permanent
contract that must always load and run cleanly. The capability matrix is where
recording *wrong* behaviour belongs.

### Differential displacement

The reusable protocol for moving a decision out of Rust: pick a pure,
declarative Rust decision; write it as CkLang; run both over the corpus
asserting exact equality; delete the Rust when green.
— `handoff_lowering.md:104-119`

### v0 is Rust; the harness ports at self-hosting

The `.cktest` fixtures are shared and implementation-neutral: the future
self-hosted compiler loads the same files and must produce byte-identical
output.

---

## IST

### The fixture trees

| tree | what it holds | harness |
|---|---|---|
| `tests/lex/` | token kinds, spans, error recovery | `ck_driver/tests/conformance.rs` |
| `tests/parser/` | CST/AST shape | `conformance.rs` |
| `tests/resolve/` | name resolution, effect uniqueness | `conformance.rs` |
| `tests/types/` | type-checking behaviour | `conformance.rs` |
| `tests/capability/` | the capability matrix — the back half | `ck_driver/tests/capability.rs` |
| `tests/sizes_pin/` | `ckc sizes` / `--mem` / exit code, byte-frozen | `ck_driver/tests/sizes_pin.rs` |
| `tests/corpus/` | real apps, permanent contracts | `ck_driver/tests/corpus.rs`, `corpus_run.rs` |
| `tests/corpus_test_run/` | apps exercised through `ckc test` | `runtime_registry/` |
| `tests/corpus_parked/` | apps parked out of the gate | — |

### The ratchets

| ratchet | where |
|---|---|
| `CELL_COUNT` — exact cell count, asserted from both sides | `capability.rs` |
| `BROKEN_CELL_COUNT` — the fix queue, only ratchets down | `capability.rs` |
| `UNMARKED_CELL_COUNT` — cells without a STATUS line, target 0 | `capability.rs` |
| `MAX_UNTRAPPED_DIAGNOSTICS` — suite-wide, target 0 | `conformance.rs` |

The fix queue is a `grep`, not a list:

```sh
grep -l '^// STATUS: BROKEN' tests/capability/*.cktest
```

### The architecture rules

`src/rust/crates/ck_driver/tests/architecture/` — the machine-readable
architecture, to be treated like an ADR when changed.

| file | rules |
|---|---|
| `main.rs` | R1 manifest graph · R2 acyclicity · R3 file LoC cap · R4 function LoC cap · R5 ABI selects on shape · R6 the union arena-copy path stays dead |
| `floor.rs` | F1 `intrinsic.*` confined to `Floor.ck` · F2 the registry is closed and 1:1 |
| `primitives.rs` | P1 the leaf set is closed and Floor-confined · P2 no by-name scalar branch · P3 `Ty::Primitive` stays dead |
| `operators.rs` | O1 no hard-coded precedence table · O2 the Pratt engine names no glyph · O3 no `BinOp`/`UnOp` enum |
| `traits.rs` | R7 the primitive-trait table stays dead · R8 floor `where` rows are covered · R8 the `Show` roster is complete |
| `values.rs` | V1 no `bit` domain gate · V2 no pin channel · V3 by id not by name · V4 the two turbofish surfaces stay distinct · V5 no scalar-kind width bucket · V6 no stdlib name probe · R8 the const-eval engine matches no name |
| `literals.rs` | no name-keyed literal-type branch in the front end |
| `actors.rs` | R9 the killed supervisor topology stays dead · R10 no page-local scan for spawn targets |
| `caps.rs`, `scan.rs` | shared helpers |

### The test chain runs, and the bodies decide the verdicts

`ckc test <dir>` discovers every top-level `test fn` by declaration kind, lowers
each body, emits ONE freestanding object whose `ck_entry` calls
`TestBootstrap::begin()`, then the CkLang `Test::run_one` per test, then returns
`TestBootstrap::finish()` — runs it in the container, and reconciles the meta
stream into a report. The exit code is the tally the aggregator holds, not a sum
the entry computes. Everything in that entry except the `FuncAddr` nodes is a
call into CkLang: the one thing the driver still constructs is the one thing no
CkLang surface can spell.

**The bodies execute.** `Test.ck`'s `run_one` calls each compiled body through
`Floor::call_indirect(behavior)` — the floor's control machine-op, one Cranelift
`call_indirect` under that leaf's own declared `() -> ()` signature — between
`TestStarted` and the failed-flag read. `behavior` is the body's address, taken
by the emitted entry with `FuncAddr`; the compiler is its only producer (no
CkLang surface spells a function value until LC8 closure conversion). So a
reported `ok` means the body ran and no soft assert failed, and one failing test
fails the suite with a non-zero exit. Slice 1's vacuity guard — the
`BODIES_ARE_DISPATCHED` constant, its banner, and the `VACUOUS` summary word —
is deleted rather than flipped: a guard that can only answer "trustworthy"
guards nothing.

Effect mocks are not wired: `test { }` bundling died with the Rust actor/test
back-end, so a `test fn` naming an effect parameter dispatches to a production
provider like any other body.

`effect Assert` in a row DENOTES (slice 3a): `Assert` is an ordinary source
effect in the stdlib's `Assert.ck`, and a row entry naming no declared effect is
E0506. Its operations — `check` / `is_true` / `equal`, with `guard` declared and
pending — are compiler-lowered by codegen's assert tier, because the tier
materializes the predicate's own SOURCE TEXT and no CkLang surface can spell
that.

### The test binary boots, and the verdicts live in an actor

A test binary is a program (owner ruling #41), so it boots like one.
`TestBootstrap.ck` is `Bootstrap.ck` written for the other entry shape: it
starts the root Supervisor, executes the declared semantics of `Program.ck`, and
after the last test reads the run's tally and KILLS what it started (owner
ruling #39 — explicit-kill-by-the-run-owner). The roster it boots is the
stdlib's own `Program.ck`, read only when a test binary is built, and it
declares one instance: `AssertActor`.

`AssertActor.ck` is an ordinary actor — `actor AssertActor provides Verdict`,
five `let mut` state fields, handlers that mutate them. **The name is
`AssertActor`, never `Assert`**: one name, one meaning, and the effect owns
`Assert`. The run's verdicts aggregate in its state, and the assert sink
(`Assert::soft_check`) reaches it by ordinary provider dispatch — the placed
root Supervisor's cell, this instance's placed field in the program plex, and
its roster position, all three settled by the compiler (owner rulings
#37(b)/#43/#47).

That is what retired the four `= intrinsic` test-cell forms
(`Test::arm`/`head`/`entries`/`disarm`) and the ambient two-`Region`
`ck_test_cell` they addressed — which were the ENTIRE condemned-compound
allow-list. `CONDEMNED_COMPOUNDS` is now empty, and
`architecture/floor.rs`'s `f2_no_condemned_compound_survives` is what keeps it
empty. They were not re-homed between crates; they were deleted and
re-expressed as CkLang.

Read the cells, not this paragraph, for the outcomes:
`a_false_test_predicate_fails_the_suite` ·
`a_true_test_predicate_passes_the_suite` ·
`a_failed_soft_assert_does_not_stop_the_body` ·
`verdicts_aggregate_in_the_assert_actor` ·
`a_test_run_boots_and_kills_its_aggregator` ·
`assert_is_true_is_observed` ·
`a_provider_operation_in_a_test_fn_dispatches` ·
`call_indirect_refuses_a_bare_integer` ·
`test_fn_body_is_inert_on_the_run_path` ·
`test_fn_row_names_an_undeclared_effect` ·
`test_fn_row_names_the_assert_effect`. The `ckc test` path itself is gated by
`ck_driver/tests/test_cmd_run.rs`.

### The entry point

`./scripts/test.sh` is the gate run, invoked **by hand** — there is no git hook
and no CI to mirror (`CLAUDE.md` §7). Default mode runs `cargo fmt --check`, then
`cargo clippy --workspace --all-targets -- -D warnings`, then builds `ckc`
once, then `cargo test --workspace`.

Two filter modes for iterating:

```sh
./scripts/test.sh --corpus[:NAME[:FILE]]   # role-aware corpus inspect
./scripts/test.sh --NAME[:FILE]            # .cktest fixtures matching NAME
```

`ckc check <path> --traps` emits `trap.md` blocks instead of prose diagnostics.

### Probing

The recipe is `CLAUDE.md` §3. Copy the prebuilt binary before probing — the
shared target directory may be relinked by a concurrent gate run — and probe the
copy with `--stdlib tests/corpus/stdlib`.

---

## Open (owner)

- The structured failure report's schema is not locked.
- The full DI-injectable type set is gated on open design decisions (linear
  types, async, actor kinds, standard effect contracts).
- The mutation-class catalogue is a starting set; the fuzzer's grammar-extraction
  shape is deferred; concrete LCOM bounds and complexity ceilings are written as
  the compiler source matures.
- `tests/README.md` still describes `tests/parser/` and `tests/resolve/` as
  empty, and omits `tests/types/` entirely. The table above is the accurate one.
