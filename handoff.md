# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-16, end of fourth session). Every
claim below was **machine-verified in the writing session** — gates run by the
orchestrator (never inherited from a sub-agent's self-report), kills
grep-proven, arch-tests red-proven twice (sub-agent + orchestrator,
independently, Edit-reversal probes). Judgment calls are marked as such.
`plan.md` is the sole order authority; this file is a witness, never a
blueprint. It is the ONLY sanctioned memory file (owner decision; no MEMORY.md,
no other state files — ever).

## State at stop

- Branch `wip_v2`; HEAD is this handoff commit, with `179462f` beneath it.
  Working tree **clean**. Session ended at the **phase boundary**: the values
  slice (V1–V4) and the function-calls slice (FC-a + FC-b) are both COMPLETE;
  the orchestrator paused for the owner per the cadence, with one open
  escalation (§1b, below).
- Gates at `179462f` (orchestrator-run immediately before landing):
  `cargo fmt --check` 0 · `cargo clippy --all-targets -- -D warnings` 0 ·
  `cargo test --workspace` exit 0 (147 test binaries; architecture 14/14 —
  R1–R6 + V1–V3; untrapped ratchet exactly 112). The stdout
  `test result: FAILED` lines are the documented in-container soft-assert
  corpora (`one_equals_two`, `strings_differ`) — trust the workspace exit code.
- `dead_code = "deny"` still OFF (owner-sanctioned; closeout slice re-enables).

## Commits this session (oldest first)

| commit | what |
|---|---|
| `e657903` | **docs(function-calls)**: runbook rewritten to MEASURED reality after the original's "what already exists" section was proven false in dispatch (records crossed as one frame base-pointer word; no `Ty::Nominal → RecordLayout` resolver existed; `lower_union_return` mis-anchored). Owner decisions added: boundary pack/unpack over a record-local rework; FC-a/FC-b split landed back-to-back before V4. |
| `acd3f07` | **FC-a** (records by value): generic recursive TypeId-keyed `RecordLayouts` snapshot (`compile/record_abi.rs`), threaded like `LeafReprs`; `ValueRepr::Record(Arc<RecordLayout>)`; caller flatten / callee repack / `ReturnMode::ValueWords`. KILL: the `Nominal => vec![pointer]` blanket, the S1/FS4 `Err` arm + comments, the multi-word-return refusal + `is_scalar_return` (whole subtree). Arch-test **R5** (no type-name literal in the ABI path). Corpus stone `record_fn_cross` (exit 42, freestanding). LoC caps HELD. Net +1044/−272 (additive by design — the machinery did not exist). |
| `8cadc9b` | **FC-b** (unions by value): a mixed-union frame IS a tagged record — `build_union_layouts` merges union frames into the ONE `RecordLayouts` snapshot via the shared `build_abi_layouts` (both entry paths agree). KILL: `lower_union_return` + `copy_union_frame`/`copy_union_words`/`union_width_of` (whole arena-copy subtree). Arch-test **R6** (deleted symbols stay dead). `union_copy_run` passes UNCHANGED (the by-value proof). Net +144/−141 production. **plan slice 5 complete.** |
| `179462f` | **values V4** (String<N> + base roster; **debt #3 CLOSED**): `Ty::String`/`Ty::EmptyString` variants + `builtin_ty` fabrication rows DELETED (0 production hits). String = `Ty::Nominal{String,[Value N]}`; recognition by well-known TypeId everywhere (sanctioned name→id binding at resolve, dies with literals slice); `ValueRepr::Str` survives as the two-word handle shape. Corpus `Types.ck` roster: `newtype String<size: Size> = (| position: usize, len: usize |)` + LOCKED `type String = String<64>` + `record EmptyString {}` + List/Map/Set (composes trimmed). §1b coercion turbofish wired for string literals through the generic `value_turbofish` path (`"world"::<String>`, fit-gated §1.4; `""::<String<N>>` §2a; E0715/E0739). Arch-test **V3** = plan_parameters §8.6, red-proven. ~20 corpus sites coerced (§1a: the boundary never coerces — the law's own accepted verbosity); goldens re-specified from real output; ratchet back at exactly 112. Net +1039/−295 (production +818/−204, honest — the id-registry/threading is the price; FC-a precedent). **The values slice (V1–V4) is complete.** |

Earlier sessions: slices 1 (floor) + 2 (primitives); values V1, V2, V3a, V3b,
V3c — see the git history of this file.

## Decisions of note this session

- **Resequencing (orchestrator, verified-dependency pattern of the alloc
  reorder):** V4's original dispatch stop-and-reported that deleting
  `Ty::String` before a generic record word-list ABI existed would force a fake
  leaf or a re-homed name-match (both lock violations — the sub-agent refused
  correctly). Execution order became **function calls → V4**; `plan.md`'s
  subject order untouched.
- **TypeId-keyed lowering is NOT the forbidden re-homing (orchestrator
  ruling):** the name lookup stays at the ONE sanctioned literal-binding site
  (checker/driver); downstream consumes the TypeId/layout row as shape data —
  exactly the `RecordLayouts` pattern R5/R6/V3 enforce. Forbidden remains any
  name-string probe in ck_lower/ck_codegen.
- **The bucket-vs-boundary tension was already law:** `"world"` → `String<8>`
  meeting a `String<64>` param is a type error BY DESIGN — leaf §1a says the
  call-site coercion verbosity is "accepted, not a defect to fix" (the deleted
  pin channel). Ruled option (c): wire the §1b coercion surface for strings,
  rewrite the corpus to it. Option (b) (literal synthesizes at `String<64>`)
  rejected — contradicts §2 and §1a; not escalated because the law had spent it.
- **OPEN ESCALATION — the §1b two-turbofish split (owner decision needed):**
  `plan_values_02.md` §1b mandates two surfaces told apart by the first
  character — `x::<…>` specialization vs letter-led `x::Name<…>` coercion. The
  IMPLEMENTATION has only `::<T>`, serving both roles, for every type (List
  included; predates this session). V4 extended `::<T>` to strings and recorded
  the divergence as owned debt rather than silently rewriting the law. The
  letter form is likely entangled with path syntax (`x::Name` vs `Mod::f`) —
  a parser-design question. Owner must rule: implement §1b's letter form
  (and migrate `::<T>` coercions), or amend §1b. Debt #21.
- **Orchestrator process rule (self-inflicted, recorded):** never `git
  checkout` a file while a slice is uncommitted — a red-proof probe wiped
  FC-a's `user_fn.rs` edits once (recovered by resuming the sub-agent).
  Red-proofs are now Edit-inserted and Edit/sed-reversed.

## Next work (per `plan.md` — do NOT re-derive from anything else)

**The alloc slice (plan.md slice 3) is NEXT** — its measured dependencies
(values: record construction + the two-word record value ABI; function calls:
`ValueRepr::Record` word-list crossing) are **all landed now**. Runbook:
`slice_alloc.md`; its KILL-list is ready (the `Memory.ck` rump,
`ck_resolve/src/intrinsics.rs:27`, the two `SyscallSpec` arms
`ck_codegen/src/resolution.rs:119–128`, the two F2 `CONDEMNED_COMPOUNDS`
Memory rows `ck_driver/tests/architecture/floor.rs:91–101`, ~30 corpus
`Memory::os_acquire/os_release` sites rewired to `Alloc::*`). Re-grep every
anchor before dispatch — this session proved runbook anchors rot.

Then: traits (6), operators (7), prelude/literals (8), closeout (9). Actors
stay DEFERRED (owner).

## Tracked-debt register (each entry has an owner; none may rot)

1. Three `== "Region"` string probes (`ck_driver/src/compile/fn_main.rs`,
   `state.rs`, `kernel.rs`) — owners: module-system work + (partially) alloc
   slice; re-measure at alloc dispatch now the record ABI exists.
2. `Memory.ck` rump (2 condemned compounds) + their F2 allow-list rows —
   owner: alloc slice (NOW unblocked).
3. ~~`Ty::String`/`Ty::EmptyString` variants~~ — **CLOSED by V4 (`179462f`).**
4. `PRIMITIVE_TRAITS` row-less fallback in `coherence.rs::decide` — owner:
   traits slice.
5. The four literal-tie spellings confined to `ck_hir/src/leaf.rs` — owner:
   literals slice.
6. `Marshal::OpenAt` String-path convenience — owner: prelude/String work.
7. `dead_code = "deny"` off — owner: closeout slice.
8. Alias transparency renders diagnostics with the leaf name — owner:
   module-system work.
9. `fn tick` commented in the live floor — actors phase (deferred).
10. Root `Types.ck` remaining gap: E0046 (impl-member surface) — owner: traits
    slice.
11. Value-field role of a lowercase parameter (`s.size`) — owner: traits slice.
12. Literal in a TYPE slot absorbs silently to `Unknown` — owner: traits slice.
13. Named-tuple seal unenforced — owner: traits slice.
14. Unknown-composed-trait diagnostic absent — owner: traits slice (V4 trimmed
    `composes` in the live roster relies on this staying silent; the V3c clean
    fixtures pin it).
15. `Ty::Tuple` label erasure — owner: traits slice.
16. Rep components referencing the newtype's own generics lift to `Unknown` —
    owner: whichever slice generalizes record-field generics.
17. E0741 span oddity (2 bytes, one col before the operand) — owner: any
    values-area slice through `check.rs` next; else literals.
18. **Nested-record CROSSING is an honest hard error** (`unsupported Floor IR
    form`) — ABI flattens fully but construction keeps a nested record as one
    frame-pointer word (both FC-a owner decisions satisfied as stated; the gap
    closes when construction inlines nested records). Orchestrator-probed: NOT
    a silent miscompile. Owner: function-calls follow-up.
19. **Transitional `+`-as-concat** (id-recognized, result = default
    `String<64>`) — owner: operators/traits slices (`++`/`Concat`).
20. **`Panic::raise` hint accepts any `String<N>`** (id-based fit relaxation on
    the bespoke hint path) — owner: traits slice.
21. **§1b two-turbofish split unimplemented language-wide** (`::<T>` serves
    both roles; letter-form `x::Name<…>` parses for nothing; corpus spelled
    `::<T>` meanwhile) — owner: OWNER DECISION (open escalation above), then a
    dedicated surface slice.
22. **Stale doc-comment references to the deleted `Ty::String`/`Ty::EmptyString`**
    (`narrow.rs`, `mock.rs` prose; the intentional history notes in `leaf.rs`/
    `builder.rs` stay) — owner: a Haiku doc sweep riding any values-area slice.

## Operating mandates (owner-set; unchanged unless noted)

- **Strict subtraction** per `plan_execution.md`; the orchestrator personally
  re-runs gates, grep-proves every KILL, and red-proves every arch-test before
  landing. One slice per commit on `wip_v2`, never `master`.
- **Model ladder (2026-07-13)**: tier by the brief's judgment density — this
  session ran FC-a, FC-b, and V4 all on **Opus** under closed briefs with
  stop-and-report triggers; every stop was correct and cheap, validating the
  ladder. The orchestrator runs Fable.
- **2026-07-13 mandates**: no laziness; owned-and-cleaned divergence only;
  working compiler is the goal; no Rust idioms in the language; corpus-test
  deletion sanctioned with a reason.
- **Tuple discipline** (`CLAUDE.md` + `plan_values_02` §2a — carry VERBATIM in
  every sub-agent brief): `Tuple<u8, usize>` unnamed ·
  `(| position: u8, size: usize |)` named tuple, sealed, never usable in a
  trait · `(| 2, 3, 4 |)` the literal.
- **Arch-test harness**: `ck_driver/tests/architecture/` — R1–R6 (main.rs; R5
  ABI-no-name-literal, R6 union-copy-stays-dead), P1–P3, V1–V3 (values.rs; V3
  is plan_parameters §8.6). Every KILL slice adds its error-level, red-proven
  rule; red-proofs via Edit-reversal, never `git checkout` (see process rule).

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -3   # expect this handoff commit, 179462f beneath
cd ~/Projects/CkLang/src/rust
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --workspace
# all exit 0 before dispatching anything
```
Then read `plan.md` → `plan_execution.md` → `slice_alloc.md` (re-grep every
anchor — runbooks rot), resolve the §1b escalation with the owner if it blocks
nothing (it does not block alloc), run the alloc pre-check, and dispatch on
Opus with a closed brief.
