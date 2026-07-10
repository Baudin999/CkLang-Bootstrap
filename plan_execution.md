# plan_execution.md — execute the plans as strict subtraction, gated

This settles **how** the slice sequence in `plan.md` is executed, now that the
approach is decided (owner decision, 2026-07-10): **modify the existing compiler
in place, on the `wip_v2` branch, as a strict subtraction — gated so nothing
survives that the plan killed.** Not a from-zero rewrite; not an incremental
refactor that tolerates half-migrated debt. Deletion under a proof.

It is not a log. It is the discipline every slice obeys, stated once.

## 0. The one principle — the plan says what dies; a gate proves it's gone

Each slice leaf (`plan_intrinsics`, `plan_traits`, `plan_operators`, …) names two
things: what the new model **adds**, and what the old model **loses**. Execution
treats the second list as binding. A slice is not done when the new code works —
it is done when **the killed code is deleted and a machine gate refuses to build
if any of it survives.** Addition is the easy half and the compiler will tell you
when it's wrong. Subtraction is the half that rots, so subtraction is the half we
gate.

The transitional state — old model and new model coexisting, "we'll remove the
old arm later" — is the exact debt this project exists to refuse. There is no
"later." The plan defines the end state; the gate makes any deviation from it a
red build.

## 1. Modify in place, on `wip_v2` — and why it is *less* transitional, not more

The instinct is that modifying in place is the *more* transitional path — a long
stretch of Frankenstein where both models coexist. That is true of an *ungated*
in-place migration. It is false of a **gated** one. When every deletion is
transitively forced (§3) and every slice's kill-list is a mandatory arch-test
(§4), the codebase cannot rest in a half-migrated state: it is either the old
model (build green), or mid-deletion (build red until the deletion completes), or
the new model (build green). The red middle is a *commit*, not a *release* — it
never survives to `main`.

This buys what a rewrite cannot:

- **The 692-test acceptance suite stays green throughout** (199 corpus `.ck` +
  493 golden `.cktest`). It is both the safety net that catches a nicked artery
  the instant it bleeds, and the specification the plans are written to satisfy.
  A from-zero rewrite re-earns all 692 before anything runs; in-place subtraction
  keeps them as a continuous proof of equivalence.
- **The irreducibly-mechanical leaves are kept because they already *are* "what
  should be"** — the Cranelift emission mechanics, the raw lexer scan. These are
  the target, not accretion, so they are not rewritten.

Everything else the plans touch is **deleted and re-expressed**, never tweaked.

## 2. The transitionality ban

- **No construct the plan killed may be kept "for now" without a gated deletion
  date.** "For now" without a gate is invisible debt (`CLAUDE.md` operating rule
  1); it is forbidden.
- **The one sanctioned transitional device is the ratcheting allow-list** the
  slice leaves already define (e.g. `plan_intrinsics` §3/§5: a condemned registry
  entry stays only while allow-listed **with a one-line owning-slice
  justification**, and the owning slice deletes it in the same commit). An
  allow-list entry without a written owning-slice reason is the same as a warning
  left forever — a red build.
- **Ratchets ratchet** (`CLAUDE.md` operating rule 3). When a slice removes a
  killed construct, it lowers the allow-list / tightens the arch-test in the same
  commit. A gate that never tightens is a ceiling, and ceilings are the debt we
  are subtracting.

## 3. Dead-code detection is the forcing gate

Subtraction is only *transitively complete* if removing a construct's last caller
forces removing the construct. Rust's own dead-code lint, promoted to an **error**
(not a warning), is exactly that forcing function:

- **Workspace-wide `dead_code = "deny"`** (live), added beside the existing
  `[workspace.lints.rust] unsafe_code = "forbid"`. The compiler becomes the gate:
  delete the `BinOp::Add` arm, and `lower_string_concat` / `is_string_typed`
  become dead → the build fails until they too are deleted → the deletion
  propagates to the leaves of the dead subtree automatically. You cannot remove
  the caller and *forget* the callee; the build won't let you.
- **`unused = "deny"`** (the broader group — unused imports, variables, `mut`) is
  an available *further* tightening, added when the tree is clean enough to hold
  it. `dead_code` alone is the subtraction forcing gate; `unused` is hygiene on
  top.
- **The `pub` blind spot is closed by discipline, not tolerated.** Rust's
  `dead_code` assumes a `pub` item is external API and does not flag it. This
  compiler is not a published library, so the rule is **`pub(crate)` by default,
  `pub` only across a real crate seam** — the narrowest visibility that compiles.
  A killed construct left `pub` to dodge the lint is a defeat of the gate and is
  itself a violation to catch (a stronger cross-crate reachability check may be
  added if visibility discipline proves insufficient).

*(`dead_code = "deny"` is wired now, in `src/rust/Cargo.toml`. `unused = "deny"`
and any stronger cross-crate reachability check are later steps.)*

## 4. Three layers — the same contract, thrice enforced

Per the quality stance (`CLAUDE.md` operating rule 5), every gate lives in all
three layers or it can be bypassed:

- **Build / unit test** — `dead_code = "deny"` fails `cargo build`; each slice's
  **forbidden-branch arch-test** (the final section of every slice leaf) runs as a
  `#[test]` in `ck_driver/tests/architecture/main.rs` and fails `cargo test` if a
  killed construct reappears. These are **error-level and mandatory** — the slice
  leaves that wrote them as "optional" are overridden here: an anti-divergence
  check is an error or it is nothing (this closes `prompt.md` item E8).
- **Pre-commit** — the same `cargo build`/`cargo test` gate blocks the commit
  locally.
- **CI** — the same gate blocks the merge to `main`, so the red middle of a
  subtraction (§1) never lands.

## 5. The method discipline — design from the plan, quarantine the old code

The failure mode of an in-place migration is the same one that biases a code
reader: **the existing code grounds you in "what is," and you port its shape
without noticing** (owner observation, 2026-07-10). The 31K-LOC `ck_driver` is
not a template to preserve; it is evidence of what accreted. So:

- **Each subtraction is designed from the slice leaf (what should be), not from
  the code being cut.** The plan is the source; the existing code is a witness you
  cross-examine for a concrete fact (a call site, an error code, a golden's
  expected span), never a blueprint you trace.
- **If a construct cannot be justified from a `plan_*.md`, it does not survive the
  slice** — it is not "load-bearing," it is un-planned, and the dead-code gate
  plus the arch-tests are what make "un-planned" mean "deleted."

## 6. Definition of done, per slice

A slice is complete only when **all** hold:

1. the slice leaf's **additions** are implemented and the 692-test suite is green;
2. the slice leaf's **kill-list** is deleted — nothing on it remains in the tree;
3. the **dead-code gate** is green (no orphan of the deleted subtree survives);
4. the slice's **forbidden-branch arch-test** is present, error-level, and passing
   (it would go red if the killed construct returned);
5. any allow-list the slice touched is **tightened** in the same commit.

Anything less is a slice reported done with debt still breathing — which, on this
project, is not done.
