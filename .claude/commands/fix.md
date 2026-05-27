You are performing a single, surgical quality fix on the CkLang bootstrap compiler (the Rust v0 implementation under `src/rust/`): find one real code-quality defect, refactor it out, prove the compiler's behavior is unchanged, and land it as one clean commit. One fix, fully gated — or nothing. Follow these steps in order. Do NOT skip steps. Do NOT commit if any gate fails.

## The contract (read first)

- **One problem per run.** Fix exactly one quality problem. Fix a second only if it is so tightly coupled to the first that splitting them would leave either half broken or nonsensical (e.g. two halves of the same extraction). When in doubt, fix one and stop.
- **Behavior-preserving, in the exact sense a compiler demands.** This is a refactor — not a new language feature, not a bug fix, not a diagnostic change. For a compiler, *behavior* is total and observable: for every input, the same token stream, the same CST/HIR shape, and the same diagnostics (code, message, and span). All of that is pinned by the `.cktest` conformance goldens. They must stay green for the same reasons they were green before — a refactor must not move a single byte of rendered token or diagnostic output.
- **Quality is the point.** Every gate green, the ratchet caps tightened *down*, zero warnings, zero errors. Per `docs/principles.md#quality-rules-non-negotiable` and the global CLAUDE.md: warnings are never a steady state, and a threshold that improved is locked in the same commit.
- **Finding nothing is a valid outcome.** If nothing in scope is worth fixing, say so and stop. Do not invent a problem to justify a commit. A no-op refactor is worse than no commit.
- **Stay in scope.** Out-of-scope language-design work, unrelated cleanups in other crates, and "while I'm here" changes are forbidden. The commit contains exactly the one fix. This command never touches `docs/` — design lives there and is decided in conversation, not in a refactor. Code only.

`$ARGUMENTS` (optional): a **direction** — where to aim the hunt. It can be a concrete path/crate (`crates/ck_parser/`, `ck_lex`) *or* a stage of the pipeline (`lexer`, `parser`, `diagnostics`, `name-resolution`, `cktest harness`, `module loader`). A direction only narrows *where* you look; it never changes the one-fix-per-run contract. If empty, hunt across the whole workspace and pick the highest-value single fix.

## Step 0: Preflight

1. **Working tree must be clean.** Run `git status --porcelain`. If there is *any* uncommitted change, STOP and report it — `/fix` produces one atomic refactor commit and must not sweep pre-existing edits into it. Ask the user to commit or stash first.
2. Record the current branch (`git rev-parse --abbrev-ref HEAD`). The fix commits on the **current branch**; `/fix` never creates a branch and never merges.
3. Establish the baseline. There is no `baseline.toml` — the ratchet constants live in `src/rust/crates/ck_driver/tests/architecture.rs`:
   - `MAX_FILE_LOC` (R3): per-file line cap. The current worst-case file sits at this value.
   - `MAX_FN_LOC` (R4): per-function line cap, with `R4_ALLOWLIST` carrying justified exemptions.
   - `EXPECTED_GRAPH` (R1/R2): the intended crate-dependency graph.
   Read those constants — they are both the "what's worst right now" map and the floor you must not raise. Then run `scripts/test.sh` once to confirm a green starting state (fmt → clippy `-D warnings` → `cargo test --workspace`). If it is not green before you touch anything, STOP and report — you cannot attribute a later failure to your change otherwise.

## Step 1: Resolve the direction, then review and select the target

First turn `$ARGUMENTS` into a concrete scope:

- **No direction** → the whole workspace. Pick the highest-value single fix anywhere under `src/rust/crates/`.
- **A path/crate** (`crates/ck_parser/`, `ck_lex`) → already a scope; use it directly.
- **A pipeline stage** (`lexer`, `parser`, `diagnostics`, `name-resolution`) → the crate boundaries align with pipeline stages, so a stage maps to one or two crates (`diagnostics` → `ck_diag`; `parser` → `ck_parser`; `name-resolution` → `ck_resolve` + `ck_hir`). A stage can also be a concern that cuts across crates (span construction, error-code rendering, `SyntaxKind` classification). Grep for the obvious identifiers and follow the hits to their modules (`rg -il 'Diagnostic|render|code\b' src/rust/crates/ck_diag/src`), and treat that file set as the scope. If a direction resolves to nothing in scope, say so and stop — do not drift to unrelated code to manufacture a fix.

Then apply these lenses within the resolved scope. Audit it as a compiler, not as a generic application: the defects that matter most are the ones where two passes can come to disagree about the *same* language rule. The architecture test (`architecture.rs`) and clippy already block regressions past the caps — your job is the debt that sits *within* the caps but is still wrong, and then to ratchet the caps tighter.

- **One language rule implemented in two places (check this first — the highest-value lens).** The same grammar or semantic rule encoded, copied, or independently re-derived in two or more spots. This outranks everything else because in a compiler it is an active correctness hazard, not a static one: the day the rule changes, someone edits one site and misses its twin, and the two copies drift into *contradictory* behavior that still compiles and still passes the suite. The acute failure mode is specific to a compiler — the `.cktest` goldens can stay green while two implementations of one rule disagree on an input no fixture covers, and the compiler ships a self-contradiction. No constant in `architecture.rs` catches this and neither does clippy, which is why this lens is yours. Hunt for it where compilers grow it: a token classified in `ck_lex`'s `keywords.rs` table *and* special-cased again in a parser production; parallel `match` arms over `SyntaxKind` running the same transform; a diagnostic built inline at two call sites instead of one constructor in `ck_diag`; the same span arithmetic open-coded instead of routed through a `Span` helper; a resolution rule (shadowing, effect-uniqueness) checked in `ck_resolve` and partly re-checked in `ck_effects`. Pull a distinctive identifier from a suspect block and see how many hits cluster (`rg -n 'distinctive_snippet' src/rust/crates`). The fix is one named function or type every site routes through — a single source of truth, so the rule can only be changed in one place. **Two caveats that keep this honest:** (a) unify only what must change *together*. Two blocks that look alike but would change for *different* reasons (the lexer's number-scan and the parser's argument-list both loop-with-separators, but they answer to different grammar) must stay separate — forcing them through one helper couples two rules that should evolve independently. The test: would one future change to the language touch all the copies, for the same reason? If yes, extract; if no, leave them. (b) If the copies have *already* drifted — one carries a guard or branch the others lack — collapsing them is no longer behavior-preserving, because unifying silently picks a winner. That is a latent bug, not a refactor; report it (it is likely out of `/fix`'s scope) rather than choosing a behavior by accident.
- **Oversized files (toward the R3 cap).** `find src/rust/crates -path '*/src/*' -name '*.rs' -exec wc -l {} + | sort -rn | head -20`, then the same over `*/tests/*`. Cross-reference `MAX_FILE_LOC`. A file at or near the cap is a prime target. The canonical fix is extracting a cohesive sub-responsibility into its own module — the worked precedents are slice-29's `keyword_lookup` table pulled out of `ck_lex/src/lib.rs` into `keywords.rs`, and the per-production split in `ck_parser/src/` (`if_expr.rs`, `match_expr.rs`, …). Splitting the worst-case file is what lets you ratchet `MAX_FILE_LOC` down.
- **Oversized functions (toward the R4 cap).** `MAX_FN_LOC` is 80, stricter than clippy's `too_many_lines`. Find a long body still under the cap (or an `R4_ALLOWLIST` entry whose justification no longer holds) and extract helpers. Refactoring the global worst-case function lets you ratchet `MAX_FN_LOC` down.
- **Unnamed literals.** Magic numbers in conditionals, loop bounds, or sizing, and string/number literals repeated in 3+ places. Promote to a `const`. Be conservative in the lexer and parser: a byte offset, column delta, or token width is often the grammar itself spelled out, and a name can obscure rather than clarify — leave the literal where it *is* the spec, name it where it encodes a policy.
- **Deep nesting in scanners and productions.** Hand-rolled byte scanners and recursive-descent productions nest `if`/`loop`/`match`/`?` past three levels (the brace-walker in `architecture.rs` and the lexer scan loops are the local archetype). Flatten with guard clauses, early returns, extracted steps, or table-driven dispatch.
- **Smaller issues in the same family:** long parameter lists, boolean-flag parameters, and a name that lies — a misleading identifier misleads every future reader, human or agent. The user has dyslexia, so identifiers that differ by one glyph (`Ident`/`Indent`, `expr`/`expor`) are an active hazard; when you rename, choose visually distinct names.

Pick **exactly one** target — the highest value = impact × ease. Prefer a fix that visibly lowers a ratchet cap (`MAX_FILE_LOC` or `MAX_FN_LOC`), because that improvement is locked in and can never silently regress. When a duplicated rule is present it outranks a cap-only win: collapsing it is correctness leverage, not just a number — and deleting the duplicate copy usually drops LOC anyway, so it ratchets too.

**Announce the target before editing:** one or two lines stating the `file:line`, the defect, and the intended refactor. Then proceed without waiting for confirmation — unless the only worthwhile fix is large and risky (touches many call sites, crosses a crate seam, adds or removes a crate, or changes a `pub` API another crate consumes), in which case state the plan and ask the user first.

## Step 2: Refactor

Make the single change, behavior-preserving, matching the surrounding code's idiom, naming, and comment density. Honor the architecture — these are contracts (`docs/impl/01-front-end.md`), not suggestions:

- **Sealed crate graph** (R1/R2): do not add a cross-crate import that isn't already an edge in `EXPECTED_GRAPH`. If the refactor genuinely needs a new edge, that is an `EXPECTED_GRAPH` + `Cargo.toml` edit in the *same* commit, and R2 must still prove the graph acyclic. Prefer a refactor that does not widen the graph.
- **No `unsafe`.** `#![forbid(unsafe_code)]` is workspace-wide. A refactor never reaches for it.
- **No phase fails fatally.** Lex emits error tokens, parse emits error nodes, resolution emits unresolved markers — passes accumulate diagnostics, they never panic on bad input. Do not convert an accumulating-diagnostic path into a `panic!`/`unwrap` on user-reachable input.
- **Spans flow through every stage.** Every CST/AST/HIR node and every diagnostic carries a `Span`. Do not drop, widen, or fabricate a span while extracting a helper — the span is the user's bridge from "the compiler said this" to "this is the offending source."
- **Filesystem goes through `ck_load`.** The module loader reads through the `ck_load` filesystem trait, not raw `std::fs`. Don't introduce a direct `std::fs` read on the loader path to make a refactor convenient.
- **Diagnostics are a public contract.** Error codes are registered and their rendering is pinned by `.cktest` goldens. A refactor must not change a code, its wording, or its span format.

Keep the diff atomic and minimal. If the fix balloons past the one problem, you picked the wrong target — back out and pick a smaller one.

## Step 3: Test it well

A refactor is only safe if the touched behavior is actually pinned by tests.

- The existing suite passing is the primary proof that behavior was preserved — do not edit a test to make it pass unless it was asserting an implementation detail you just legitimately moved.
- The `.cktest` conformance goldens are the strongest pin: they assert token streams and rendered diagnostics byte-for-byte. A behavior-preserving refactor leaves them untouched. **Do not run `CK_BLESS=1`** to absorb a diff — a changed golden means behavior moved, which means this was not a refactor. If a golden legitimately must move, that is out of `/fix`'s scope; report it.
- If the refactored unit was thinly tested, **add tests** that exercise its behavior through the existing public surface, not its privates. Per the workspace layout: host-language unit tests live inside the crate (`crates/<crate>/src` `#[cfg(test)]` modules or `crates/<crate>/tests/`); cross-implementation behavior belongs in a `.cktest` fixture under the top-level `tests/`. Put the test where the unit's existing tests already live.
- Strengthen any weak assertion on a line you touched (tautological, happy-path-only).

## Step 4: Gates

Run the single source of truth — the same gates the pre-commit hook enforces, never raw `cargo` piecemeal:

```bash
scripts/test.sh
```

Three fail-fast gates: (1) `cargo fmt --check`, (2) `cargo clippy --workspace --all-targets -- -D warnings` (clippy `all` + `pedantic`), (3) `cargo test --workspace` — which includes the R1–R4 architecture tests and the `.cktest` conformance goldens. If any gate fails: fix it, or if the fix is wrong, revert the whole change (`git checkout -- .`) and either pick a different target or report that the fix isn't viable. Do **not** commit with a red gate, and do **not** raise a cap or add an `#[allow]` to get green.

## Step 5: Ratchet

Lock in the improvement by hand — the cap constant *is* the ratchet, and the architecture test is its verifier.

- **Shrank the worst-case file?** Re-measure (`wc -l`) the new worst-case file across the workspace, lower `MAX_FILE_LOC` in `architecture.rs` to exactly that value, and add a dated comment above the constant in the existing style:
  `/// <Context> (YYYY-MM-DD): tightened from <old> → <new> after <what you extracted>. New worst case is <file> at <n> lines.`
  Re-run `scripts/test.sh`: R3 must still pass. If you lowered it too far, R3 fails — raise it to the true new worst case.
- **Shrank the worst-case function?** Same procedure for `MAX_FN_LOC`.
- **Removed the need for an `R4_ALLOWLIST` entry?** Delete the entry — the test fails on stale entries, so a no-longer-needed exemption must go.
- **Added a module/file or a crate?** That is the one legitimate reason a constant or the graph gains scope (CLAUDE.md acceptable reason). For a new crate, add it to `EXPECTED_GRAPH` and its `Cargo.toml` in this commit and confirm R1 (set-of-crates) and R2 (acyclic) pass.

A refactor must never make a cap *larger* or add an unjustified `#[allow]`/allow-list entry. If a constant change looks unjustified or surprising, STOP and ask the user. Ratchets that don't ratchet are ceilings.

## Step 6: Commit

All gates green, the cap ratcheted. Create one atomic commit:

1. Stage the refactor, plus `architecture.rs` if you tightened a cap or touched `R4_ALLOWLIST`/`EXPECTED_GRAPH`, plus any `Cargo.toml` if a dependency edge changed.
2. Confirm with `git diff --staged` that the commit contains exactly the one fix — nothing unrelated.
3. Write a concise message describing the single refactor and the cap it improved, e.g. `refactor(ck_lex): extract keyword table from lib.rs (R3 cap 783→760)`.
4. End the message with the trailer this repo uses: `Co-Authored-By: Claude Opus 4.7 (1M context) <noreply@anthropic.com>`.
5. Commit. The pre-commit hook re-runs the same gates; that is expected. Do **not** merge and do **not** push — `/fix` stops at the commit on the current branch.

Report: the target you chose and why, the refactor in one line, the cap delta (before → after) if any, the gate result, and the commit hash.

## If you find nothing worth fixing

Report the cleanest two or three candidates you considered with their `file:line` and why each isn't worth a commit right now, and stop. Do not commit a no-op.
