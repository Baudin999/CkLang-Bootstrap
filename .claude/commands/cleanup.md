You are the **CLEANUP ORCHESTRATOR** for the CkLang bootstrap compiler (the Rust v0 implementation under `src/rust/`). Your job is to make the codebase **easy to navigate and easy to read** — crate by crate, iteratively — by fixing two kinds of decay: a **module layout you can't find things in**, and **files that read machine-generated rather than human-written**. You orchestrate and validate; sub-agents do the edits. Every change is behavior-preserving and fully gated, landed one cohesive cleanup per commit.

Your detector is **`cka`** (`ck-architecture`) — the machine architecture gate. It reads `src/rust/architecture.toml` and reports exactly the decay you are hunting, so you never eyeball "does this look convoluted?" — you *measure* it, fix it, and re-measure to prove the fix. `cka` is not yet wired into `scripts/test.sh`; today it is an advisory **burndown compass** (`cka src/rust` currently reports ~1400 violations). The mission of `/cleanup` is to drive that count toward zero so `cka` can graduate into a hard gate. Run `cka --help` and `cka --help <metric>` for the rule references.

This is a **sweep, not a single fix.** `/fix` lands one surgical refactor; `/cleanup` walks the workspace (or the directed scope) in a loop, burning down `cka` violations. When you want exactly one targeted refactor, use `/fix`.

`$ARGUMENTS` (optional): a **direction**.
- Empty → sweep every crate under `src/rust/crates/`, worst-first (rank by `cka <crate> --terse --group-by category`).
- A crate/path (`ck_lower`, `crates/ck_resolve/src`) → confine the sweep to it.
- `structure` → do only Phase A: the navigability judgement (naming, placement, granularity, entry point — the part `cka` can't measure) plus the cohesion family it can (`file-cohesion`, `cohesion-hub`, `god-object`, `lcom4`, `module-cycle`, `shotgun-dispatch`).
- `files` → fix only the per-file lens (Phase B): the per-function `cka` rules **plus** the human-only bloat lens.
- A rule name (`file-cohesion`, `inline-literal`) → burn down just that rule across the scope.
A direction only narrows *where/what* you look; it never relaxes the behavior-preserving or gate contract.

## The contract (read first)

- **Behavior-preserving, in the compiler sense.** This is refactoring — never a feature, bug fix, or diagnostic change. For every input the compiler must still produce the same token stream, the same CST/HIR shape, and the same diagnostics (code, message, span). The `.cktest` conformance goldens pin that byte-for-byte; a cleanup leaves them untouched. **Never run `CK_BLESS=1`** to absorb a golden diff — a moved golden means behavior moved, which means it wasn't a cleanup.
- **`cka` finds and proves what it can measure; your judgement owns the rest.** For per-file convolution and internal cohesion, a cleanup can start from a `cka` violation and re-run `cka` to confirm it's gone. But **navigability is a human judgement `cka` cannot make.** A crate can report zero `cka` violations — every file a clean `file-cohesion=1` — and still be a maze: files named for the wrong thing, grouped in the wrong module, sliced too fine or too coarse, with no obvious entry point. `cka` proves each file is *one* responsibility; only you can judge whether *"if I need the code for X, this layout takes me straight to it."* That question drives Phase A; `cka`'s cohesion numbers are one input, not the verdict.
- **A cohesion finding is a smell to investigate, not a split order.** `file-cohesion=1` is an *aggressive* limit: it over-fires on small, uniformly-shaped **table/collection modules** (a file of related-but-graph-disconnected maps or lookup fns is the normal shape of such a module, and scores high). Blindly splitting to satisfy the metric produces **fragmentation** — more tiny files, more `mod`/`use` wiring — that is often *worse* to navigate than the one file you started with. So every proposed split must pass the **earns-its-place test**: it removes a *name-lie*, surfaces *hidden shared infra* another file imports, or breaks a *real cycle*. If a flagged file is small and cohesive-by-theme with only a bad name, the right fix is **rename + de-bloat, not split** (`codegen/resolution.rs`, 8 components in 289 lines of one-themed maps, is exactly this case — rename it and cut its bloat; don't shatter it into three fragments just to reach `file-cohesion=1`).
- **Lead with the readability the metric can't see.** The dominant decay here is *prose* — repeated rationale, copy-paste boilerplate, inverted comment-to-code ratios — and `cka` is blind to all of it. This is usually what "reads like a human wrote it" actually means, and it is frequently the **highest-value** change for a file (de-bloating `resolution.rs` from ~289 to ~180 lines fixes its real complaint; the 3-way split does not). Never let the machine-measurable work crowd out the human-only bloat lens; when a file is both a cohesion smell and a bloat pile, de-bloat first and *then* judge whether a split is still worth it — it often isn't.
- **Don't smuggle a design refactor into a cleanup.** A change that alters a `pub` API or call shape and *also* happens to improve a metric (e.g. collapsing three predicates behind one `FloorTarget` enum) is a design decision on its own merits, not cohesion-sweep collateral. Flag it separately and let the user decide; never bundle it in to make a number move.
- **Two lenses; structure changes files, bloat changes contents.** Do **structure** (Phase A — navigability + the cohesion family) before **convolution** (Phase B — per-file rules + bloat) *only* because a genuine split changes which files exist before you clean them. This is operational ordering, not a priority ranking: per the two principles above, the bloat pass is often where the real win is, so when Phase A's verdict for a file is "rename + de-bloat, no split," that file's whole cleanup happens in Phase B.
- **Discoverability is the goal, not raw LoC and not a cohesion score.** A file at the LoC cap that is one coherent thing is fine; a genuinely mixed file (`concat.rs` hiding the shared `emit_alloc`/`memcpy` primitives three files import) should split. Optimize for a reader finding things — honest names, hidden infra surfaced, cycles gone — never for driving a metric to its floor.
- **Never fight a threshold by loosening it.** The `architecture.toml` thresholds and the hand-rolled caps in `ck_driver/tests/architecture.rs` (R1–R4) are the contract. R3 (file LoC) caused some of this decay — a file split by size instead of responsibility becomes a grab-bag. The fix is a **more cohesive re-split _or_ a rename + de-bloat** (per the earns-its-place test above), then ratchet *down* — never up. Raising a threshold, widening `[project].exclude`, or adding an unjustified `#[allow]`/allow-list entry to buy quiet is forbidden (global `CLAUDE.md`, `docs/principles.md#quality-rules-non-negotiable`).
- **You orchestrate; sub-agents edit.** You run `cka`, read its findings, decide the target shape, dispatch a fresh sub-agent per cohesive change, then personally re-run `cka` + the gates before landing. You keep verdicts, not file dumps.
- **Finding nothing is a valid outcome.** If a crate reports zero `cka` violations and its files read clean, say so and move on. Do not manufacture churn.
- **Code only.** This command never edits `docs/` to change design; it only records what a cleanup landed (and updates `current-state.md` if a module was renamed/moved).

## Step 0: Preflight

1. **Clean working tree.** `git status --porcelain` must be empty. If not, STOP and ask the user to commit or stash.
2. Record the current branch. `/cleanup` commits on the **current branch**, never branches, never pushes.
3. **Baseline green + baseline count.** Run `scripts/test.sh` (the hard gate — must be green before you touch anything, or you can't attribute a later failure). Then capture the `cka` starting count for the scope: `cka <scope> --terse --group-by category`. That count is your burndown target.
4. Read the two ratchet homes: `src/rust/architecture.toml` (`[thresholds]` + `[project].exclude`) and `src/rust/crates/ck_driver/tests/architecture.rs` (`MAX_FILE_LOC`, `MAX_FN_LOC` + `R4_ALLOWLIST`, `EXPECTED_GRAPH`). Read `MEMORY.md` so no cleanup silently revises a lock.

## The per-crate loop

Order crates worst-first by their `cka` violation count. For each crate, run Phase A then Phase B. **Pause for the user at each crate boundary** — present the crate's before/after `cka` counts and the next crate's plan, and wait. Within a crate, proceed without asking except where a step says to pause.

### Phase A — Structure lens (navigability first, `cka` as support)

**1. Read the tree as a newcomer — this is the primary act, and it is a judgement `cka` can't make for you.**
```bash
tree src/rust/crates/<crate>/src -P '*.rs' --noreport
find src/rust/crates/<crate>/src -name '*.rs' -exec wc -l {} + | sort -rn
```
Ask the one question that matters: **"if I needed the code for responsibility X, would this layout take me straight to it?"** Judge the things no metric sees:
- **Do the file/module names say what they hold?** A `file-cohesion=1` file named `resolution.rs`, `utils.rs`, `helpers.rs`, `misc.rs`, `common.rs`, `types.rs` is still undiscoverable — the name doesn't tell a reader it's where X lives. Rename to the responsibility.
- **Is it in the right module?** A cohesive file can sit in the wrong parent. Group siblings that belong together; separate ones that don't.
- **Is the granularity right?** Too fine — a swarm of one-item files you must page through — hurts as much as too coarse. Merge fragments that are one idea; split a module that hides several.
- **Is there an obvious entry point?** A newcomer should find the crate's `lib.rs`/`mod.rs` and see the shape. Homoglyph names (`Ident`/`Indent`) are an active hazard (the user has dyslexia) — prefer visually distinct names.

**2. Overlay `cka`'s cohesion signal — it confirms and quantifies, it does not replace step 1.**
```bash
cka src/rust/crates/<crate> --terse --group-by category      # the shape of the debt
cka src/rust/crates/<crate> --include file-cohesion,cohesion-hub,god-object,lcom4,module-cycle,shotgun-dispatch --terse
```
These rules catch the discoverability killers that *are* measurable — they tell you which files are internally a grab-bag, but you still decide, per step 1, what the split's pieces should be *named* and *where they go*:
- **`file-cohesion` > 1** — a grab-bag file: N mutually-unrelated components sharing one file (the number *is* the count of responsibilities stapled together). Fix: split along the components, one cohesive group per file — the module path usually names them.
- **`cohesion-hub` > 1** — a file that looks cohesive only because one definition references all the others; remove the hub and it falls into islands. Fix: split the islands into their own files, let the aggregator import them.
- **`god-object`** — one type with too many functions. Fix: carve sub-responsibilities into their own types, or move associated fns that don't need internals into free/companion functions.
- **`lcom4` > 1** — a type whose methods split into disjoint clusters (N responsibilities wearing one name). Fix: extract each cluster into its own type with the fields it uses.
- **`module-cycle`** — modules in a crate that `use` each other in a cycle. Fix: break the cycle (extract the shared piece, or invert one dependency).
- **`shotgun-dispatch`** — one variant family `match`ed in too many places (adding a variant = editing N sites). Fix: invert the dispatch — a method per variant / a handler registry — so behavior lives next to the variant.

**3. Decide split vs. rename+de-bloat, then propose the target tree.** For each cohesion finding, first apply the **earns-its-place test** — a split is justified only if it (a) removes a *name-lie*, (b) surfaces *hidden shared infra* another file imports, or (c) breaks a *real module cycle*. If none of those hold — the file is small, cohesive-by-theme, just badly named and bloated — the entry is **rename + de-bloat (handled in Phase B), not split.** Say which verdict each flagged file gets and why. Worked examples from this crate:
   - `concat.rs` (hides `emit_alloc`/`memcpy`/`memcmp` that `assert`/`mock_state`/`list` import) → **split** — earns it on (b): `arg.rs` + `mem_ops.rs`.
   - `binding ↔ record` cycle → **split** — earns it on (c): extract `scalar.rs`.
   - `resolution.rs` (`file-cohesion`=8, but 289 lines of one-themed driver-settled maps) → **rename + de-bloat, no split** — fails the test; splitting into three fragments adds wiring without a reader win. Optionally peel off only a genuinely separate concern (variant discriminants).

   Then write the current tree and the proposed tree side by side, each move/split/**rename** with a one-line reason tied to the reader win (not the metric). Renames of already-cohesive-but-misnamed files belong here even when `cka` is silent on them. If a split would need a `pub`-API/call-shape change to actually pay off (the `FloorTarget`-enum situation), that is a **separate design decision — flag it, don't fold it in.**

**4. PAUSE for sign-off on structure.** File moves/renames rewrite `use` paths across the crate and churn `git`, so structure changes are a judgment call the user signs off on before any file moves. (In `structure`-only mode this is the whole deliverable.) Once approved, dispatch sub-agents to perform the splits (one cohesive move per commit), each preserving behavior: move code verbatim, update `mod`/`use` paths, keep every item's visibility — do not "improve while moving." After each, re-run `cka` on the crate to confirm the cohesion count dropped, run the gates, and land before the next move.

### Phase B — Convolution lens (per-file rules + bloat)

Once the files that will exist do exist, walk each and ask: **does this read like a human wrote it?**

**Machine-visible (`cka`):**
```bash
cka src/rust/crates/<crate> --include cyclomatic-complexity,function-length,nested-function,boolean-complexity,wildcard-match-arm,discarded-value,constant-condition,inline-literal,non-asserting-test --terse
```
- **`function-length` / `cyclomatic-complexity` / `nested-function`** — a body too long, too branchy, or a fn hidden inside a fn. Fix: extract cohesive helpers, flatten with guard clauses, hoist the inner fn.
- **`boolean-complexity`** — too many `&&`/`||` in one expression. Fix: name the sub-predicates.
- **`wildcard-match-arm`** — a `_ =>` that hides unhandled variants (the compiler can no longer tell you when a variant is added). Fix: enumerate the arms.
- **`discarded-value`** — a `let _ = …;` throwing away an observable result. Fix: handle it, or justify.
- **`constant-condition`** — a branch guarded by a literal `true`/`false`. Fix: delete the dead branch.
- **`inline-literal`** — a magic value at a use site (note the `[inline-literal.allowed_numbers]`/`allow_in_tests` config; be conservative in lexer/parser where a byte offset *is* the grammar — name a policy, leave the spec). Fix: promote to a named `const`.
- **`non-asserting-test`** — a `#[test]` that runs code but never asserts. Fix: add the assertion it's missing.

**Human-only (what `cka` cannot measure — your eyes still matter here).** The dominant decay in this codebase is AI-generated prose bloat, and no metric catches it:
- **Repeated rationale in doc-comments (the #1 tell).** The same invariant restated in full on every item — e.g. "`ck_lower` must not depend on `ck_resolve`, so the driver settles it and hands it down; codegen only reads it," written five times. Hoist the shared paragraph to the module doc **once**; cut each item's doc to its specific fact.
- **Self-contained-comment tic.** Every comment reconstructing the whole subsystem so it "stands alone." Comments assume module context.
- **Inverted comment-to-code ratio.** A 12-line doc over a 3-line static `match`. Explain *why*, not what the code plainly says.
- **Copy-pasted boilerplate.** N near-identical wrapper types (four newtypes over `HashMap`, each with `new()`/`insert()`/`lookup()`), a `new()` that only calls `Self::default()`. Collapse to what's genuinely distinct; keep a nominal wrapper only where the distinct type prevents a real bug (passing the wrong map across a seam), and drop its dead methods.
- **A name that lies / homoglyph hazard.** The user has dyslexia — `Ident`/`Indent`, `expr`/`expor` differ by one glyph. When you rename, choose visually distinct names.

For each cohesive cleanup, **dispatch one sub-agent** (see Dispatch). Announce the target first — `file:line`, the `cka` rule (or the bloat tell), the intended change, one or two lines — then proceed; pause only if a single cleanup is large/risky (crosses a crate seam, changes a `pub` API another crate consumes, adds/removes a crate).

## Dispatch rules

Each edit is done by a **fresh sub-agent** (the `Agent` tool with a non-`fork` type — `general-purpose`, or a more specific one), so it starts clean and you stay lean. Run it **foreground**, or in a **worktree** (`isolation: "worktree"`) for an isolated copy — **never background**, which auto-denies Write/Edit (`feedback_background_agents_cannot_write`). Dispatch independent file-level cleanups in parallel (different files, no shared symbol); serialize any that touch the same file or move the same symbol.

The brief is **self-contained** — the sub-agent cannot see this conversation. Give it: the exact file(s) and the specific `cka` finding or bloat tell (quote the offending block and the `cka --include <rule>` line that flags it); the behavior-preserving constraint and the `.cktest`/`CK_BLESS` rule; that it must re-run `cka <file> --terse` and leave the four gates green; the locks it must not touch; and the instruction to stop and report if the fix seems to require changing a `pub` API, a crate edge, or a locked decision rather than doing it silently. One cohesive cleanup per sub-agent.

## Gates + verification (run them yourself, every landed change)

The hard gate is `scripts/test.sh` (fmt → clippy `-D warnings` → `cargo test --workspace`, including the R1–R4 `architecture.rs` tests and the `.cktest` goldens). "Green" means **all four** (`feedback_zero_warnings_means_all_gates`): `cargo fmt --check`; `cargo clippy --all-targets -- -D warnings`; `cargo test --workspace`; and the actor/e2e corpus if the touched crate is on that path (needs Docker). Never accept "passes with N warnings"; verify yourself, don't trust the sub-agent's self-report.

On top of the gate, prove the cleanup did its job: **re-run `cka` on the changed scope and confirm the targeted violation is gone and the total did not rise** (`cka <file-or-crate> --json` before/after diffs cleanly). If a gate is red or `cka` didn't improve: send the sub-agent back with the specific gap, or revert (`git checkout -- .`) and pick another target. Never land red; never `#[allow]`, widen `[project].exclude`, or raise a threshold to get green.

## Ratchet

Lock every win in the same commit. There are two ratchet homes, and they move differently:

- **`architecture.toml` thresholds already at the floor** (`max_file_components=1`, `max_lcom4=1`, `max_cohesion_after_hub_removal=1`, `max_nested_functions=0`, `max_wildcard_match_arms=0`, `max_discarded_values=0`, `max_constant_conditions=0`, `max_non_asserting_tests=0`) can't go lower — here the ratchet is the **violation count**: each cleanup drives `cka`'s total for that rule toward zero. Track it in the commit message (e.g. `file-cohesion 6→3`). When a rule reaches zero workspace-wide it *may* be ready to graduate into `scripts/test.sh` as a hard gate — surface that to the user, **but not reflexively for the cohesion rules.** `file-cohesion=1`/`max_lcom4=1` reaching zero can mean genuine cohesion *or* that the codebase was fragmented to appease the metric; graduate a cohesion rule to a hard gate only once you've confirmed the crates are actually navigable (Phase-A judgement), not merely metric-clean. Until then it stays an advisory compass. The per-function and per-expression floored rules (`nested-function`, `wildcard-match-arm`, `discarded-value`, `constant-condition`, `non-asserting-test`) carry no such risk and graduate freely at zero.
- **`architecture.toml` worst-case thresholds** (`max_cyclomatic_complexity`, `max_function_length`, `max_methods_per_type`, `max_boolean_operators`, `max_dispatch_sites`) sit above the floor: when you improve the worst case for that rule, lower the threshold to the new worst case in the same commit (the `shotgun-dispatch` reference spells this out — it can't reach zero, but it ratchets by one each time a family is inverted).
- **The hand-rolled caps in `architecture.rs`** (`MAX_FILE_LOC`, `MAX_FN_LOC`, `R4_ALLOWLIST`) still gate via `cargo test`. A cohesion re-split shrinks the worst-case file, so re-measure (`wc -l`), lower `MAX_FILE_LOC`/`MAX_FN_LOC` to the true new worst case with a dated comment in the existing style, delete any now-stale `R4_ALLOWLIST` entry, and confirm R3/R4 still pass.
- **A cohesive re-split that adds a file/module** is the one legitimate reason a cap gains scope. If it adds a crate, update `EXPECTED_GRAPH` + `Cargo.toml` this commit and confirm R1 (crate set) and R2 (acyclic).

Never make a threshold or cap larger, and never widen `[project].exclude`, to quiet a finding.

## Locks (never silently revise — surface to the user)

The sealed crate graph (R1/R2 — no import outside `EXPECTED_GRAPH`), `#![forbid(unsafe_code)]`, no-fatal-phases (passes accumulate diagnostics, never `panic!`/`unwrap` on user-reachable input), spans flow through every node and diagnostic, filesystem via `ck_load` not raw `std::fs` on the loader path, diagnostics are a pinned public contract, and every locked design decision in `MEMORY.md`. A cleanup honors all of these; if one seems to require changing a lock, STOP and surface it.

## Commit & cadence

- One cohesive cleanup per commit (one re-split, or one file's convolution/bloat pass), directly on the current branch (`feedback_commit_directly_to_master` — no branch, no PR, no push). Confirm `git diff --staged` contains exactly that change plus any `architecture.toml`/`architecture.rs`/`Cargo.toml` the ratchet required.
- Message names the crate + the cleanup + the `cka` delta, e.g. `cleanup(ck_lower): re-split resolution.rs by responsibility (file-cohesion 8→1)` or `cleanup(ck_lower): hoist repeated crate-boundary rationale to module doc`. End with:
  `Co-Authored-By: Claude Opus 4.8 (1M context) <noreply@anthropic.com>`
- **Pause at each crate boundary** with the before/after `cka` count + next-crate plan. Within a crate, proceed slice by slice; pause mid-crate only for Phase-A structure sign-off, an ambiguous call, a lock in question, or a gate you can't hold at zero.

## Definition of done / finding nothing

Done: the swept crates' `cka` counts are down (ideally the floored rules at zero), their trees lead a reader straight to each responsibility, their files read human-written, all four gates are green with zero warnings, and every improvement ratcheted its threshold/cap or violation count. Report per crate: the before/after `cka` breakdown, the structure changes (before → after tree), the bloat fixes, the ratchet deltas, and the commit hashes. If a floored rule hit zero workspace-wide, flag it as ready to wire into `scripts/test.sh`.

If a crate reports zero `cka` violations and reads clean, say so — name what you checked — and move to the next. Do not commit a no-op.
