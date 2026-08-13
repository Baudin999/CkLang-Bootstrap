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

The ruling lands in four slices, because the pieces it needs do not exist in one
place (the boundary was probed, not assumed — 2026-08-13):

| slice | what it lands |
|---|---|
| **3a** | `effect Assert` declared in the stdlib, not the compiler; effect rows NAME-RESOLVE (E0506) |
| **3b** | a declared row threads a provider **instance** — today's DI binds `OpId → FnId`, so no provider value crosses a call |
| **3c** | actors on the `ckc test` path — the test entry starts none and drives no recurrence, and `Actor::start` / `.send` are actor-body rewrites |
| **3d** | the Assert actor; verdicts aggregate in its state; the four `Test` cell forms retire |

The channel is the thing being built, and it is 3b's row-borne handle: that is
what lets an `Assert::check` ten frames deep reach the aggregator without an
ambient cell. Until it exists the four condemned `Test` forms stay
load-bearing — see the IST section below.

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
written justification. — `CLAUDE.md` §3, `docs/impl/runtime-testing/validators.md:45-53`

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
each body, emits ONE freestanding object whose `ck_entry` calls the CkLang
`Test::run_one` per test, runs it in the container, and reconciles the meta
stream into a report.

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

`effect Assert` in a row now DENOTES (slice 3a): `Assert` is an ordinary source
effect in the stdlib's `Assert.ck`, and a row entry naming no declared effect is
E0506. It still carries nothing — `Assert::soft_check` remains the ambient,
superseded shape, because naming an effect and being handed its provider are
different jobs and only the first is built. Read the cells for the outcomes.

The four `= intrinsic` test-cell forms (`Test::arm`/`head`/`entries`/`disarm`)
did NOT retire with the dispatch — it made them load-bearing. They are the only
channel from an `Assert::check` at arbitrary depth inside a running body back to
that test's regions; retiring them means giving `Assert` a non-ambient channel,
which is slices 3b + 3c above. Slice 3a deliberately did not touch them: a row
that denotes is still not a row that carries, and an interim second ambient
shape would only have to be deleted again.

Read the cells, not this paragraph, for the outcomes:
`a_false_test_predicate_fails_the_suite` ·
`a_true_test_predicate_passes_the_suite` ·
`a_failed_soft_assert_does_not_stop_the_body` ·
`call_indirect_refuses_a_bare_integer` ·
`test_cell_form_is_inert_off_the_test_path` ·
`test_fn_body_is_inert_on_the_run_path` ·
`test_fn_row_names_an_undeclared_effect` ·
`test_fn_row_names_the_assert_effect`. The `ckc test` path itself is gated by
`ck_driver/tests/test_cmd_run.rs`.

### The entry point

`./scripts/test.sh` mirrors the pre-commit hook exactly; any divergence is a
bug. Default mode runs `cargo fmt --check`, then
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
