# plan.md — the bootstrap's queue

**Status of this file.** CLAUDE.md §1 says this repo "has no roadmap of its
own", and that still governs: work happens here only when `ckc.ck` needs it.
This is not a roadmap. It is the **queue** — what is measured, what is open, and
what the owner has already ruled — written down so the next session does not
re-derive it. Every number here was measured on 2026-08-17 at commit
`0659629d`; a number without a measurement behind it does not belong in this
file (Law 3).

---

## 1. Where the tree stands

Gate: `./scripts/test-rotate.sh`. Last full run — **2 failing targets, since
fixed**; every non-container target re-verified green afterwards. `cargo fmt`
clean, `clippy --workspace --all-targets -D warnings` **0 warnings**.

| Ledger | Value | Direction |
|---|---|---|
| `CELL_COUNT` | 440 | equality |
| `BROKEN_CELL_COUNT` | 47 | down on a fix, up to pin a new bug |
| `UNMARKED_CELL_COUNT` | 146 | down |
| unbounded inventory | 22 components / 10 apps | shrink only |
| `door::CARRIER_COUNT` | 10 | shrink only |
| corpus apps | 36 | — |

**`--test capability` HAS now been run** (2026-08-18, on the merged tree). It is
no longer the standing debt §6 describes: the peer session's perf pass
(`ed1248a1`) made the gate run the cells 12-way under an optimized compiler
instead of one at a time unoptimized, which is what turned an authorised
6-minute event into an ordinary verification step.

The run came back **RED on 2 targets**, and every failure was real:

- `grammar_structure` — M4's site row read `Types.ck:468`, the corpus measured
  `:467`. The header was the defect; fixed in `22f92ea0`.
- `--test capability` — **3 cells of 440**, none of them a regression on correct
  code:
  - `const_generic_fn_call` moved FORWARD (`typecheck: E0760` → `codegen:
    Unsupported`);
  - `impl_method_signature_size_param` stopped at a stage **the matrix has no
    outcome form for** — a monomorphisation refusal, which is a real pipeline
    stage with no verb in `Capability`'s five;
  - `money_unknown_currency_tag_is_accepted` went `runs: 42` → `typecheck:
    E0742`, which is the bug the cell documents being **fixed** (`Money<ZZZ>` is
    now refused, and `Money<USD>` still compiles clean — measured). E0742's text
    explains a *tag*-slot refusal in terms of numbers, so the refusal is right
    and the diagnostic carries the wrong fact (Law 2).

The five `money_*` / `tag_newtype_*` cells §6 was worried about were **already
green at `b5668540`** and had simply never been observed. The BROKEN ledger was
overstating by five for that reason alone — which is the cost of the constraint,
now quantified.

---

## 2. What landed this round

Five slices, merged from worktrees into `wip_v2`:

- **`30cb2264`** — a type-level value expression in a value slot folds, and the
  slot cursor advances for *every* argument node. `Pair2<1 + 1, Int>` no longer
  blames `Int` for `size`'s E0742. Evaluator went into `ck_resolve::const_values`
  as a second entry point, not a third evaluator.
- **`2237a6a4`** — value generic binders. `GenericParam` carries a kind
  (`Type { var }` / `Value { ty }`) mirroring `ck_hir::ParamKind`; binders are
  collected from every enclosing generic scope including an impl head; the
  position-specific carve-out that skipped `ImplDecl`'s argument list is
  **deleted**. One rule at every slot: *a name in a value slot is legal iff it
  is bound.*
- **`4a421ced`** — `with mut` over a whole record local is a copy over its own
  frame, not a rebind (a rebind aliases two live records onto one frame).
  Discharged 23 rows from the unbounded inventory.
- **`5ccda797`** — `match` over an `or`-union return lowers. This one also fixed
  a **silent miscompile**: `abi_layout_of` was picking the first member with a
  layout row, so a `Refusal` return was flattening as a `Tally` base.
  `UnsupportedMatch` upstream was the only thing preventing a wrong answer.
- **`1659d9e4`** — the stdlib slice, whose brief was wrong (see §3).
- **`87a25d1b`** — `ml_othello` deleted (owner), and the eight gates that leaned
  on it settled rather than edited-to-compile.
- **`0659629d`** — the merge regression fix (§4).

---

## 3. Owner rulings already given — do not re-litigate

1. **`Collection<T, size: Size>` in `Types.ck` is canonical.** `List.ckh:77`'s
   five-method `Collection<C, T>` is the one that renames. **Not yet done.**
2. **Every BROKEN cell is to be fixed.** The bootstrap must reach 0 errors; it
   is the tool the real application gets built with.
3. **`ml_othello` is deleted.** Done.
4. **The list-literal `max 128` is bad design if it is real.** It was not real —
   a 200-item literal checked clean. **It is real now** (2026-08-18): the parser
   counts, the 129th element is **E0148**, `ck_parser::LIST_LIT_MAX_ITEMS` is
   reconciled against `Grammar.ckx` by `grammar_stage1.rs`, and two capability
   cells pin both directions. The other 28 `max N` bounds in `Grammar.ckx` are
   still declared-and-unenforced.
5. **No new agents** without asking. **One container run at a time**, asked for
   each time.

---

## 4. Open — highest value first

### 4a. The monomorphised size table (owner's own framing)

The owner expected the coherence table to carry computed sizes. **It does not** —
`ProjectCoherenceTable` is `(TraitId, TypeArity) → ImplId` plus impl type args,
trait dispatch only. Size lives in `ck_types::arena_size` (`type_size` /
`arena_size` over a `TypeLayout` adapter), computed on demand by the driver's
`--mem`, and it returns `UnboundedReason::*` rather than erroring. The refusal
the owner wants *does* exist — **E0760**, the door — but it is staged, and
downgraded for apps on `door::CARRIERS`.

The gap is precisely measurable and small:

```
# TOTALS  apps: 10  components: 22
#     14  un-instantiated generic parameter
#      8  unresolved type
```

**Zero rows under `tests/corpus`** — the whole real corpus is bounded. All 22
are in `corpus_test_run`, and **14 are exactly the monomorphisation gap**: the
size walk prices a generic fn's *declaration* with its parameter
un-instantiated, never its instantiations.

```ck
fn identity<T>(x: T) -> T = x        // priced HERE, generically → ?
fn main() -> Int {
  let a = identity(3);               // never priced per instantiation
  let b = identity(true);
  0
}
```

The monomorphisation stamps already exist — `generic_cross_module` proves the
registry threads across modules. It is the size walk that does not consume them.
Closing this closes 14 of 22 and is the direct route to "an uncomputable size is
an error". The remaining 8 are "unresolved type" in the mock apps.

### 4b. The `Collection` rename (ruling 1)

```ck
// Types.ck:93 today — passes the ELEMENT where the collection belongs
newtype List<T, size: Size> composes Collection<T, size>, …
newtype Map<K, V, size: Size> composes Collection<V, size>, …

// after — matching String's already-correct shape at Types.ck:61
newtype List<T, size: Size> composes Collection<List, size>, …
```

Blocked on one thing: `size_of` only becomes *implementable* once a value binder
can be read in a method body. Today both spellings are compiler walls —
`fn size_of(c: List) -> Size = n` is **E0301** (the impl head binds `n`, the body
cannot read it) and `= c.size` is **E0718**. So the rename and that body-side
binder work land together, or `size_of` stays E0728 with a tidier trait name.

Note `composes` clauses are **never read back** by the compiler — measured. A
clause with no matching impl checks clean. That is itself a hole worth a cell.

### 4c. The 54 BROKEN cells (ruling 2)

By declared outcome, the clusters:

| Count | Outcome |
|---|---|
| 16 | `codegen: Unsupported` |
| 7 | `runs: 42` |
| 3 | `lower: ListLayout` |
| 3 | `typecheck: E0001` |
| 2 each | `lower: WithMutTarget`, `codegen: Backend`, `typecheck: E0755 / E0718 / E0008`, `runs: 0` |
| 1 each | `lower: UnionValue`, `lower: RecordLayout`, `lower: PayloadLayout`, `typecheck: E0760 / E0728 / E0722 / E0702 / E0302 / E0140 / E0118 / E0023`, `runs: 1` |

`codegen: Unsupported` is a third of the ledger and the obvious first sweep.

### 4d. The trap ledgers — the real "0 errors" target

11 of 36 corpus apps refuse at `ckc sizes`; the other 25 are clean. Every one of
the 11 now carries a `trap.md`. **Re-measured 2026-08-18** — the same eleven
apps, 80 diagnostics between them:

| app | errors | codes |
|---|---|---|
| `algorithms_BFS_trapped` | 13 | E0702 x9, E0723 x2, E0728 x2 |
| `algorithms_BST_trapped` | 4 | E0702, E0723, E0728 x2 |
| `algorithms_DFS_trapped` | 12 | E0702 x5, E0708 x2, E0728 x5 |
| `algorithms_Dijkstra_trapped` | 1 | E0301 (`Map::new`) — hides 17 behind it |
| `algorithms_MergeSort_trapped` | 9 | E0712 x3, E0723 x2, E0728 x4 |
| `algorithms_TopoSort_trapped` | 11 | E0702 x6, E0723, E0728 x4 |
| `calc` | 6 | E0704 x2, E0718, E0722, E0723 x2 |
| `snake` | 4 | E0301 x3, E0078 — resolution-stage, all declared |
| `stdlib` | 8 | E0751 x8 (`from_literal` vs `Captures`) |
| `todo_effect` | 8 | E0701, E0702 x3, E0704, E0718, E0723, E0728 |
| `types` | 4 | E0718 x2, E0726 x2 |

**No app closed, but most of the ledger did.** `List::filter` / `map` /
`contains` / `len` and `++` (`Concat`) **all resolve now** — the E0728 rows that
dominated five trap files are gone, replaced by the bound arithmetic behind them
(E0702 / E0723: `[v, ..rest]` narrows and `xs ++ [v]` widens, and neither fits
the fold's own parameter). `E0706` no longer fires anywhere. The **last missing
list row is `Equals`**; `fold` is the only other absent method. Seven of the ten
trap files had drifted and were corrected in the same commit.

**Why they drifted, which is the structural finding.** `ck_driver/tests/corpus.rs`
reconciles `closure_diagnostics` — **resolution only** — so the machine-read
```trap``` blocks cover resolution and nothing else, deliberately (`app.rs`: "the
type stage belongs to the check command, not the reconcile's front-end-
completeness contract"). Only `snake` and `algorithms_Dijkstra_trapped` refuse at
resolution; every other refusal is typecheck, and every typecheck claim in every
`trap.md` is therefore **unreconciled prose**. That is the Law 3 hole, and it is
why a re-measure was needed at all.

**`types` was the undeclared refusal; both halves are now settled.** `Eq` was a
stale spelling — the live roster is `Equals` (`stdlib/Types.ck:93-95`,
`DERIVABLE_TRAITS = ["Equals", "Hash"]`) — so the E0753 x2 was an authoring bug
in the app and is fixed. The remaining 4 are real compiler gaps (the
parameter-as-field read, and `{}::<T> with v` read as an anonymous record) and
are declared in a new `tests/corpus/types/trap.md`.

### 4e. Item 4, parked by the owner

Qualified `Mod::SIZE` in a type slot. Needs `ProjectModuleTable` threaded into
`lift_type_ref` and everything downstream. Not started, deliberately.

### 4f. Smaller, named

- `impl Types::Collection<…>` is **E0753** — a qualified trait name is not
  admitted in an impl head, so a shadowed trait cannot be implemented at all.
- `Collection::at(0::usize, strs)` on a `List<String<64>, 4>` typechecks as
  `Option<Int>` — the impl head binds `Int` as the element and receiver matching
  ignores the list's actual element. Harmless today only because `at` does not
  lower (`PayloadLayout`).
- A value binder still lifts to `Ty::Unknown` at a type position; nothing
  monomorphises it yet. Pinned by `const_generic_fn_call`.
- A trait head's own top-level value slots are not collected as binders (the
  interner records generic params per `TypeId`, not per `TraitId`). Unreachable
  today; noted in `param_args`' module doc.
- The other 28 `max N` bounds in `Grammar.ckx` are declared and unenforced. Each
  one that gains enforcement gets a row in `grammar_stage1.rs ·
  the_parser_enforces_the_declared_list_literal_bound`'s shape.
- Dead `docs/…` links: **none left** under `src/` or `tests/` as of 2026-08-18
  (124 delinked in `src/`, 8 in `tests/`). Prose citations by filename remain,
  which is what CLAUDE.md §6 now prescribes.

---

## 5. Facts that cost time to establish — do not re-derive

- **`docs/` exists in NEITHER repo.** `07a49fef` deleted it here and it was never
  added to `~/Projects/CkLang`. It is recoverable only from history at
  `07a49fef^`. `ck_docs_linkchecker` was deleted (owner) because it could never
  go green. CLAUDE.md §6 used to say the directory lives in the sibling; that
  sentence was false and is **corrected** (2026-08-18). The count of dead links
  in `src/` was recorded here as "two doc comments" and was in fact **124
  occurrences across 29 files**; `tests/` carried 8 more. All now delinked (the
  prose citation stays, the link is gone).
- **The gate had no `--no-fail-fast`.** One stale red hid three live ones,
  including two architectural violations. Fixed in `e606c79b`; do not remove it.
- **`--test capability` has no per-cell selection.** Two `#[test]` functions;
  `capability_matrix_matches_the_compiler` runs all 437 cells with container
  executions. A filter selects test *functions*. Verify a cell by hand with
  `ckc check` instead.
- **`BROKEN_CELL_COUNT` does not only ratchet down.** The harness's own
  assertion sanctions raising it to pin a newly found bug.
- **The machine is thermally concentrated, not thermally loaded.** One
  single-threaded process pins one core at ~88°C while load average sits near 1
  and every other core idles at 35°C. It is single-core boost, not fleet size —
  a single test binary reproduces it. Mitigation is `rotate-exec.sh --serial`
  (rotate *which* core absorbs it) and keeping run gates out of the loop. Builds
  are fine and unrestricted; the test suite is the constraint.
- **A 200-item list literal checks clean.** — no longer true as of 2026-08-18:
  the parser counts and the 129th element is E0148 (ruling 4, §4f).
- **`composes` clauses are never read back.** A clause with no impl checks clean.

---

## 6. The lesson from this round, worth keeping

Every agent verified honestly inside the limits it was given, and the limits had
a hole exactly the shape of a real bug: forbidding `--test capability` on thermal
grounds removed the only harness that runs the `money_*` cells, and a genuine
regression — E0742 on correct code, eleven cells — reached a merge because of it.

The regression itself was an asymmetry, and it is the shape to watch for: closing
a blind spot on **one** of two paths that must agree. `resolve_head_type_id`
gained a project-roster fallback; `resolve_named_type` did not; so a head
resolved globally while its parameter's declared type stopped at module scope.
The module doc had already *claimed* the invariant — "what checks and what lifts
can never disagree" — which is exactly the kind of prose Law 3 says to distrust
until a cell holds it.

When a constraint forbids a gate, write down which claims that gate was the only
witness for. That list is the risk register for the merge.
