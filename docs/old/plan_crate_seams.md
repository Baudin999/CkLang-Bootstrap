# plan_crate_seams.md — make the crate/module seams well-formed, not glued

**Status:** structural-refactor plan, drafted 2026-07-08. This plan is for an
[`/orchestrate`](.claude/commands/orchestrate.md) run: the orchestrator derives
the slice list below, dispatches one fresh sub-agent per slice, and personally
verifies each against the four gates before landing. **No slice writes feature
code in the orchestrator context.**

This plan removes the coupling documented in the *"Where CkLang's crates/mods are
glued, not well-formed"* audit: logic marooned in `ck_driver`, cross-layer type
laundering, duplicated front-end wiring, and leaky module facades. It converts
each fix into a **machine-readable architecture rule** (a new `R#` in
`ck_driver/tests/architecture/main.rs`) so the seam cannot re-glue — per the
non-negotiable quality stance, every rule lands as an **error-level gate in all
three layers** (unit test + pre-commit + CI), not a warning.

---

## 0. Coordination law — read before touching anything

This plan runs **concurrently with the ISA-shrink / lowering work**
([plan.md](plan.md) work order → [plan_lowering_supervisor.md](plan_lowering_supervisor.md),
[plan_counter.md](plan_counter.md)). They overlap on `ck_driver/src/compile/*`
and `ck_codegen/src/*`. **The lowering plan wins on that surface.** Two rules:

1. **The lowering plan is the authority on `compile/{supervisor,kernel,state,
   testfloor,receive,state_probe}.rs` and `ck_codegen/src/{raise,assert,leaf}.rs`.**
   Those modules are *deleted or rewritten* when `Bootstrap.ck` source lands
   (lowering Tiers 3–4). **This plan does not extract, relocate, or refactor them.**
   Touching them now = wasted work + a merge fight on the active `wip` branch.

2. **This plan owns only what the lowering plan leaves behind:** the *surviving*
   compiler passes (analysis, not synthesized IR), the cross-crate type ownership,
   the duplicated front-end wiring, and the module facades. These are orthogonal to
   the ISA and safe to attack now.

The split, concretely — after the lowering plan finishes, these still sit in the
driver and are **this plan's** target (all are pure algorithms, none becomes CkLang
source): `compile/mono.rs` (monomorphization, LC6), `compile/raise.rs`
(may-raise dataflow, LC10), `compile/user_fns.rs` (call-graph reachability, S1),
`compile/recursion.rs` (recursion safety), `compile/maps.rs` (union layout, LC5),
`compile/cross_module.rs`, and the front-end drivers `load.rs` / `compile/mod.rs` /
`compile/typecheck.rs`.

**Branch:** land on the active `wip` branch (master is owner-frozen per
[plan.md](plan.md) LIVE POSITION), one slice per commit. If the freeze has lifted
by the time a phase starts, follow the current [plan.md](plan.md) directive.

---

## 1. Goal

Every crate boundary expresses a **real semantic seam**, and every seam is
**guarded by an error-level architecture rule** so an AI author cannot silently
re-glue it. Concretely, at done:

- No crate `pub use`-launders a type it does not own across a layer boundary; a
  type is imported from its owning crate.
- The front-end pipeline (`lex→parse→link→resolve`) is assembled **once**, behind
  one reusable seam; `resolve_module_bodies` is not re-run per downstream pass.
- `ck_types` / `ck_resolve` `lib.rs` export a **curated facade**, not their
  internal helpers.
- The genuine compiler passes that survive the lowering work live in a **library
  crate**, not the CLI driver — reusable and unit-testable without the CLI.
- `[workspace].members` == on-disk `crates/*` == `EXPECTED_GRAPH` (the `ck_codegen`
  implicit-member drift is closed).

**Acceptance (the observable):** `scripts/test.sh` is green with zero warnings,
the new `R5`–`R8` architecture rules pass, and a sub-agent can call the front-end
seam and the extracted pass crate from a `#[test]` **without** going through
`ck_driver::run`.

---

## 2. Phases

Each phase closes at a **sign-off boundary** (orchestrator pauses for the user).
Within a phase, proceed slice by slice. Every slice: name the acceptance check,
dispatch one fresh sub-agent with the exact files, verify the four gates yourself,
land one commit. **Every slice that fixes a seam also lands its guard rule** — a
fix without a rule is debt that re-accumulates.

### Phase A — Type ownership: stop the cross-layer laundering  *(orthogonal, safe now)*

The worst glue: a type is sourced from the wrong layer, so downstream code cannot
tell where a concept lives.

- **A1 — De-launder `Resolution` / `BinOp` / `UnOp`.** These are owned by `ck_hir`
  (`ck_hir/src/expr.rs:29`, operator enums in `ck_hir`). Delete the re-exports at
  `ck_lower/src/floor_ir.rs:83` (`pub use ck_hir::{BinOp, Resolution, UnOp};`) and
  `ck_resolve/src/bodies.rs:44` (+ its bubble to `ck_resolve/src/lib.rs:40`). Fix
  the consumers (`ck_codegen/src/lib.rs:47`, `ck_driver/src/dispatch.rs:11`,
  `ck_driver/src/user_fns.rs:31`) to `use ck_hir::{...}` directly.
  *Done when:* those types are imported only from `ck_hir`; build green.
- **A2 — Decide the `ActorId` fork.** Same concept, two owners:
  `ck_hir/src/lib.rs:77` (compiler handle) and `ck_wire/src/lib.rs:33` (host mirror).
  This is a **design decision, not a mechanical fix** — the orchestrator surfaces
  it to the user (unify behind one definition vs. keep the deliberate host/compiler
  split with a doc-linked comment). Do **not** silently pick. Record the decision
  in a doc.
- **A3 — Guard it: architecture rule `R5` (no cross-layer re-export laundering).**
  Add to `ck_driver/tests/architecture/main.rs`: assert `ck_lower/src` and
  `ck_resolve/src` contain no `pub use ck_hir::{... Resolution|BinOp|UnOp ...}`
  (grep the sources; error on match). Justified allow-list entries only, each with
  a one-line reason. This is the rule that makes A1 permanent.

*Note:* `ck_syntax`'s `pub use ck_lex::SyntaxKind` (`ck_syntax/src/lib.rs:57`) is an
**intentional, documented facade** (spans lexer-token + parser-node kinds) — leave
it, but list it in `R5`'s justified allow-list so the rule is explicit about the
one sanctioned re-export.

**Sign-off boundary A.**

### Phase B — Facade purity: stop exporting internals  *(orthogonal, safe now)*

- **B1 — Curate `ck_types` / `ck_resolve` `lib.rs`.** They are `mod`+`pub use`
  dumps that leak implementation helpers as public API:
  `deepest_chain_rec`, `substitute_ty`, `frame_size`, `scalar_width`,
  `capture_size` (`ck_types/src/lib.rs:92-98`) and the flat re-export pile at
  `ck_resolve/src/lib.rs:37-70`. Demote each helper with no cross-crate consumer to
  `pub(crate)`; keep only the real contract (`Ty`, `assignable`, `Primitive`,
  `ResolvedModule`, `ProjectModuleTable`, …) public. Find true consumers by grep
  before demoting; anything genuinely used across a crate boundary stays public but
  moves under a named facade module.
  *Done when:* `cargo build --workspace` green with the helpers `pub(crate)`.
- **B2 — Constructor-mediate boundary structs.** `SyntaxNode` ships public mutable
  fields (`ck_syntax/src/lib.rs:63-68`) that bypass the `SyntaxBuilder` span
  invariant; `Diagnostic`/`Label` are all-`pub` despite their constructors
  (`ck_diag/src/lib.rs:91-112`). Make the invariant-bearing fields read-only
  (accessor + constructor) — *scope-limited*: only fields whose free mutation can
  break an invariant. Leaf value-types with documented `pub` conventions
  (`ck_span::Span`, `ck_hir` `define_id!` handles) stay as-is.
  *Done when:* consumers construct via the builder/constructor; no external field
  writes; build green.
- **B3 — Guard it: architecture rule `R8` (facade pub-symbol ratchet).** Add a rule
  that counts public symbols re-exported from `ck_types/src/lib.rs` and
  `ck_resolve/src/lib.rs` and **ratchets down** (per the ratchet law — tighten the
  cap in the same commit that removes a symbol). Forbid `*_rec`-suffixed public
  symbols outright.

**Sign-off boundary B.**

### Phase C — One front-end seam: kill the duplicated wiring  *(orthogonal, safe now)*

The root symptom of the driver-as-compiler problem: there is no single
`run_frontend(closure) -> ResolvedClosure`, so the pipeline is re-assembled and
re-resolved everywhere.

- **C1 — Introduce `ResolvedClosure` + `run_frontend`.** One function that runs
  `link_project` + `collect_project_effects` + `resolve_module_bodies` **once** and
  returns the resolved bodies **cached** in an owned value. Today the sequence is
  hand-assembled in 4 places (`load.rs:58`, `load.rs:225`, `compile/mod.rs:145`,
  `compile/mod.rs:285`) and `resolve_module_bodies` is re-run at **13 sites**
  because `closure_load` discards its bodies (self-documented at
  `compile/mod.rs:376-378`).
  *Done when:* the seam exists and returns cached resolved bodies.
- **C2 — Migrate the surviving call sites** to consume the cached `ResolvedClosure`
  instead of re-resolving. Migrate only sites in **surviving** modules
  (`typecheck.rs:216`, `raise.rs:98`, `fn_main.rs:442`, `cross_module.rs:89`,
  `mem.rs:114`, `recursion.rs:150`, `test_compile.rs:127`, `load.rs`, `mod.rs`).
  **Leave the sites in lowering-owned modules** (`supervisor.rs:237`,
  `receive.rs:552`, `state_probe.rs:111`) — the lowering plan deletes those modules;
  do not fight it (Coordination law §0).
  *Done when:* surviving passes read cached bodies; no behavior change; meta stream
  shape-identical on the `RUNTIME_TESTED` corpus.
- **C3 — Collapse the double table cascade.** The 8-table type-check build is
  written twice (`compile/mod.rs:491-527` and `compile/typecheck.rs:149-185`,
  acknowledged at `typecheck.rs:18`). Extract one page-iterator; both callers use it.
  *Done when:* one cascade fn, two callers, build + tests green.

**Sign-off boundary C.**

### Phase D — Relocate the surviving compiler out of the driver  *(GATED — starts only after lowering plan #1 lands)*

**Precondition:** [plan_lowering_supervisor.md](plan_lowering_supervisor.md) has
landed `Bootstrap.ck` source and retired the synthetic
`entry_body`/`behavior`/`router` builders. Verify this first — if the hand-built-IR
modules still exist, Phase D is **blocked**; report and wait. This ordering
guarantees the extracted crate contains only genuine algorithms, never
soon-to-be-deleted boot glue.

**Scope discipline — one crate, not a crate per pass.** The passes go into *one*
dedicated crate whose single responsibility is "compiler analysis over a resolved
closure." `mono`, `raise`, `recursion`, etc. are **modules** inside it, each with
its own unit tests — **not** separate crates. Do not fragment into `ck_mono` +
`ck_raise` + `ck_recursion`; that is the over-doing-it failure mode. If a slice
ever proposes a second new crate in this phase, stop and surface it.

- **D1 — Create the pass crate.** One new workspace member (proposed name
  `ck_pipeline`; the orchestrator confirms the name with the user). It sits above
  `ck_types`/`ck_lower`, below `ck_driver`. Add it to `[workspace].members`,
  `EXPECTED_GRAPH`, and give it `[lints] workspace = true`.
  *Done when:* empty crate compiles and is wired into the arch graph.
- **D2..Dn — Move one surviving pass per slice, into a module of that one crate**
  (one responsibility each): `mono.rs` (LC6) → `raise.rs` analysis (LC10) →
  `user_fns.rs` (S1) → `recursion.rs` → `maps.rs` union-layout (LC5) →
  `cross_module.rs`. **The payoff is the point of the whole phase:** each slice ships
  a Rust `#[test]` that drives the pass on a small CkLang fixture and asserts its
  output — e.g. feed `max::<Int>(..)` + `max::<F64>(..)` to the `mono` module and
  assert exactly two stamps (`max_Int`, `max_F64`) — with **no container and no
  `ck_driver::run`**. A slice that moves a pass but does not make it unit-testable in
  isolation has missed its reason to exist. Each slice: move the module, adjust
  visibility, add the isolating unit test, update `EXPECTED_GRAPH`. The driver keeps
  only orchestration (`container.rs`, `link.rs`, `meta.rs`, `harness.rs`, `run.rs`,
  `progress.rs`, `dispatch.rs`, `lib.rs`).
  *Done when (each):* pass lives as a `ck_pipeline` module, driver calls it, its
  isolating unit test passes, four gates green.
- **D3 — `lower_body` layering inversion: accept-the-seam by default, do NOT add a
  crate.** CST→HIR lowering physically lives in `ck_resolve`
  (`ck_resolve/src/lower/mod.rs:58`) but is called *down-pipeline* by `ck_types`
  (`ck_types/src/driver.rs:237,299`). A separate `ck_lower_hir` crate would fix the
  ordering on paper but is exactly the over-fragmentation the user warned against —
  **default to leaving it and recording a one-line rationale comment at the call
  site.** Only revisit if a concrete need appears (e.g. a third consumer of
  `lower_body`), and if so, surface it to the user rather than splitting unilaterally.
- **Dn+1 — Guard it: architecture rule `R6` (driver holds no compiler passes).**
  Assert `ck_driver/src` contains no monomorphization/dataflow/layout algorithm
  markers and no `ck_lower::floor_ir::BodyBuilder` hand-construction outside the
  sanctioned link/entry seam. **Coordinate with the lowering plan** — if it already
  adds a driver-name-locate / no-hand-built-IR gate (its Tier 3), extend that rule
  rather than duplicating it.

**Sign-off boundary D** (this is the largest phase — pause between every 2–3 slices
if the user wants tighter cadence).

### Phase E — Close the workspace-membership drift  *(orthogonal, safe now — can run anytime)*

- **E1 — List `ck_codegen` explicitly in `[workspace].members`.** It is currently
  an *implicit* member (cargo auto-includes it as a path dep inside the workspace),
  so it is functionally gated but cosmetically inconsistent — every other crate is
  listed. List it.
- **E2 — Guard it: architecture rule `R7` (member list == on-disk == graph).**
  The arch test today validates on-disk `crates/*` against `EXPECTED_GRAPH` but
  **not** against `[workspace].members` (`ck_driver/tests/architecture/main.rs:148-175`).
  Add the third equality: `[workspace].members` set == `crates/<dir>` set ==
  `EXPECTED_GRAPH` set. This closes the class of drift, not just this instance.
- **E3 — Dead-member decision (`ck_effects`, `ck_db`).** Both are 4-LOC stubs;
  `ck_effects` declares unused deps (`ck_span`/`ck_hir`/`ck_diag`) nothing exercises.
  [plan.md](plan.md) treats them as sanctioned scaffolding — so **do not delete**.
  Minimal fix: strip `ck_effects`'s speculative deps until it has code that uses
  them (an empty stub with no deps is honest; one with unused deps looks wired but
  isn't). Surface to the user; this is a judgment call, not a forced change.

**Sign-off boundary E.**

---

## 3. Gates (every slice — run them yourself)

Per [`scripts/test.sh`](scripts/test.sh) and the non-negotiable quality stance,
"green" is **all four**, zero warnings:

1. `cargo fmt --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace` (includes the `R1`–`R8` architecture rules and
   `.cktest` goldens) + `cargo build --workspace`
4. the actor / e2e corpus acceptance run for any slice that could shift runtime
   behavior (Phase C especially — prove the meta stream is shape-identical on the
   `RUNTIME_TESTED` corpus; needs Docker).

A new `R#` rule that fails today is not lowered to a warning — the violating code
is fixed in the same slice, or the rule ships with a **justified** allow-list entry
(one-line reason per entry). Ratchets tighten in the same commit that improves the
metric.

## 4. Locks no slice may touch

From [MEMORY.md](/home/baudin/.claude/projects/-home-baudin-Projects-CkLang/memory/MEMORY.md):
split-by-responsibility (lowering ≠ codegen ≠ container ≠ wire), no runtime Rust
footprint (Rust = compiler only), single execution path (no tree-walker), the
plural-lowerings contract (preserve the meta-stream diff). **And the Coordination
law §0**: the lowering-owned modules are off-limits to this plan. If a slice seems
to require revising a lock or editing a lowering-owned module, **stop and surface
it** — do not proceed.

## 5. Downstream doc updates

- [docs/impl/](docs/impl/) — record `ck_pipeline` (or the confirmed name) and the
  driver/pass split when Phase D lands.
- `ck_driver/tests/architecture/main.rs` — the `R5`–`R8` rules *are* the
  architecture documentation; their doc comments carry the rationale.
- Any `ActorId` (A2) / `lower_body` (D3) decision is recorded in the relevant
  `docs/` file the same session it is decided (decisions land in docs, not memory).

## 6. Sources

Audit *"Where CkLang's crates/mods are glued, not well-formed"* (2026-07-08):
type laundering `ck_lower/src/floor_ir.rs:83`, `ck_resolve/src/bodies.rs:44`;
`ActorId` fork `ck_hir/src/lib.rs:77` + `ck_wire/src/lib.rs:33`; facade dumps
`ck_types/src/lib.rs:28-99`, `ck_resolve/src/lib.rs:37-70`; leaky fields
`ck_syntax/src/lib.rs:63-68`, `ck_diag/src/lib.rs:91-112`; duplicated wiring
`load.rs:58/225`, `compile/mod.rs:145/285/376-378/491-527`, `typecheck.rs:18/149-185`
(+ 13× `resolve_module_bodies`); passes in driver `compile/{mono,raise,user_fns,
recursion,maps,cross_module}.rs`; layering inversion `ck_resolve/src/lower/mod.rs:58`
→ `ck_types/src/driver.rs:237,299`; member drift `ck_driver/tests/architecture/main.rs:148-175`.
Coordination: [plan.md](plan.md) work order, [plan_lowering_supervisor.md](plan_lowering_supervisor.md).
