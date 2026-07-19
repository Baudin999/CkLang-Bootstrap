# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-19, end of thirteenth session —
the **slice-8 / lift-out session**: the operator-inline perf repair, the
wheel_v3 never-regress mandate encoded as gates, and slices 8-pre → 8c of the
prelude/literals arc, including the owner-adopted redesign that made the
literal-pattern engine CkLang instead of Rust). Every claim below was
machine-verified in the writing session — gates run by the orchestrator
first-hand, content scans grep-proven, R8 red-proven personally (sed method,
both directions), the final workspace suite exiting 0. `plan.md` is the sole
order authority; this file is a witness, never a blueprint. It is the ONLY
sanctioned memory file (owner decision; no MEMORY.md, no other state files —
ever).

The twelfth session (operators-B2 landing, OQ#25 const-param, the four-root
repair arc) is this file's previous revision — git history, commit `79d8dc2`
(base `5bdae51`) — not restated here. Open debts carry in the register below.

## THE HEADLINE — the suite exits 0, and the pattern engine is CkLang

Two firsts this session:

1. **`cargo test --workspace` exits 0** — 197 test binaries, zero Rust-level
   failures (the only FAILED strings are the 3 by-design soft-assert canaries'
   captured CkLang-runner stdout, debt #54, unchanged). Every prior session
   carried at least one tolerated red; this session closed them all (tensor
   coverage → the ruled RUNTIME_EXEMPT tier; the orchestrator's own R3 debt →
   the registry split).
2. **The literal-pattern engine is CkLang, running inside the compiler.**
   `LiteralDSL.ck` carries `match_literal`/`capture_shape` (the RouteParser
   span idiom); Rust carries only the generic bounded evaluator (opcode-keyed,
   R8-pinned content-free). The originally planned Rust bounded-regular engine
   was DELETED FROM THE PLAN UNBUILT. Slice 8c consumed the matcher in
   production for the first time: capture synthesis at settle time runs the
   CkLang `capture_shape` through the evaluator. This is the owner-named start
   of "lifting CkLang fully out of Rust"; stage 2 (the compiled matcher
   replacing the interpreter — the self-host seam) is recorded in
   plan_literals.md as a next-phase item after actors.

## Owner rulings this session (all recorded in law where they bind)

- **wheel_v3 can never regress in performance** — encoded as two error-level
  gates (`e3d80d9`), not a promise: the deterministic call-count ceiling
  (135, ratcheting, objdump mnemonic-exact, default suite) and the 12,000
  passes/5s floor on the race gate. Standing orchestrator rule held all
  session: re-race at every landing (55,068 → 55,114 → 54,822 → 55,306 →
  53,352 → 53,243 → 52,858 → 54,947 — all healthy; the ~±4% is host noise).
- **`??` is NOT part of the language** (supersedes the `??` mention in the
  2026-07-11 fold-sublanguage settle; plan_literals.md scrubbed). Option
  handling in folds is const-folding `match`. `??` may return ONLY as pure
  CkLang content — an Operators.ck row + a Prelude trait impl, zero Rust —
  once the glyph vocabulary is content-driven (debt #48). Never as Rust.
- **The lift-out redesign adopted** ("I will follow your recommendation"):
  matcher in CkLang, evaluator in Rust, stage-2 self-host seam after actors.
  The fold-sublanguage "no loops" widened to **bounded loops** (`while<N>`) —
  bounded-everything makes compile-time execution decidable; still not a
  general CTFE. Recorded in plan_literals.md.
- **String/List literal retrofit: NOW** (slice_prelude decision 4) — the full
  `check_lit.rs` kill rides slice 8d, next session.
- **Bare-variant constructors: the files move, not the compiler** — canonical
  files spell `Marker::Prefix("#")`; no expression-position bare-variant
  resolution was built.
- **Fold params spelled manifestly** — each claim writes its captures record
  literally; the checker checks it against the pattern (no carve-out).
- **Tensor stones are runtime-gate exceptions** — no `#[test]` required;
  encoded as the justified, stale-checked `RUNTIME_EXEMPT` tier (`b82dc88`,
  11 rows, per-row justification, no prefix wildcard).

## What this session landed (nine commits on `wip_v2`, oldest first; the
interleaved `feat(tensor)` commits are the owner's parallel session, not ours)

| commit | what |
|---|---|
| `02eaf8e` | **perf(lowering): the direct-to-instruction inline law.** The user-reported 5.4× wheel_v3 regression (55k → 10.2k passes/5s) diagnosed by disassembly: operators-B2 landed dispatch but not plan_traits' "aggressively inlined" emission — every glyph op was a real call onto a 5-instruction Prelude impl fn. Fix: `ConstEvalBodies::inline_leaf` (shape-keyed: single Call, opcode-carrying callee, params forwarded in order — leaf identity by OPCODE PRESENCE, no strings) + the `method_impls` inline map; zero ck_codegen changes. Carve-outs, all structural: via-trait bodies, non-forwarding args, turbofish-pinned leaves, the E3 mock-op body (the one load-bearing call boundary; test-only). wheel_v3 10,489 → 55,068; bitwise_v3 → 9,829 (baseline 9,848); calls 262 → 135. Rust +296/−18. |
| `e3d80d9` | **gate(perf): the wheel_v3 never-regress mandate** — ceiling 135 (ratchet) + floor 12k. Verified in-worktree, ported. |
| `3d7e42b` | **slice 8-pre — the canonical DSL files enter the language.** `SyntaxKind::PatternLit` (opaque backtick span; types `Unknown` — NO PatternLit→"Pattern" binding); trait consts (`const name: Type`) + impl consts (`const name [: Type] = expr`) parse and store structurally (initializer resolution deferred to 8c by design); the owner's authoring rulings applied to LiteralDSL.ck/Types.ck (?? → match, qualified variants, manifest fold params, E0146 parens). LiteralDSL.ck checks CLEAN; Types.ck → exactly 4 E0301 (the then-missing fold helpers). MAX_FILE_LOC 845 → 850 (syntax_kind.rs flat enum; ratification queue). Rust +460/−43. |
| `b3d0e20` | **slice 8a — LiteralDSL.ck live + the world-type tier lands.** Stdlib gains LiteralDSL.ck (verbatim) and Types.ck gains Currency/Color/Money(per-tag impls, NO blankets)/Geo/the temporal tier. The 8 `impl Literal` claims PARKED as OWNED-DIVERGENCE comments — the stop-trigger fired lawfully: each trips E0751 until capture synthesis exists (8c). Zero Rust. .ck +342. |
| `7ad190c` | **slice 8b-i — the bounded compile-time evaluator; the Rust pattern engine dies unbuilt.** `bounded_eval.rs`/`bounded_eval_model.rs` + const_eval side-tables: Lit/Ref/Coerce/Call/MethodCall/ShortCircuit/FieldAccess/Record/Block/Let/WithMut/While<N>/Match; floor leaves folded by opcode; synthetic memory (mmap/handle_at/load/store by turbofish width); while<N> bounds ENFORCED, call depth 64, step budget 8M, memory cap 1MiB; soft precise errors. R8 widened to all three engine files, red-proven by the orchestrator. Law: bounded loops recorded; stage-2 seam recorded. Production Rust ~+1030 (the sanctioned mechanism). |
| `1ab5c46` | **slice 8b-ii — the matcher is CkLang.** `match_literal` + `capture_shape` in LiteralDSL.ck (+358, both copies byte-identical): lockstep pattern-bytes vs lexeme-bytes walk, Class/Char(multi-byte `°`)/Seq/Alt/Optional/Sep/bareword-refs, capture spans at 16-byte stride, shape tags 0=Int 1=Float 2=Char 3=String (+10 Option-of). Rust adds only the provider-capture harness (`matcher_eval.rs`, content-scan clean, placed in ck_driver for 8c reuse) + two principled evaluator fixes (Region as_int = word 0; TypeAssert binders bind). Proof 9/9: Color/Money/Geo positives+negatives, shape tags. |
| `b82dc88` | **gate(coverage): the RUNTIME_EXEMPT tier** (owner ruling — tensor stones exempt; 11 justified rows; stale+overlap self-checks; coverage gate red → green). |
| `24a76a4` | **slice 8c — LiteralClaims settle; the 8 claims go LIVE, type-clean.** Impl-const initializers resolve; the cross-module qualified variant path lands as the ONE generic law (project-global nominal roster + the same variant-access law same-module paths use); `literal_claims.rs` (470) settles the claim table shape-keyed and runs `capture_shape` through the evaluator (first production consumption); capture synthesis reconciles the spelled fold param against the `Captures` placeholder (E0751 strict everywhere else); the 3 fold helpers authored (`days_from_civil` as `match` — debt #64 honored); both Types.ck copies synced. **Minted: E0754** (marker claimed by two types) **+ E0755** (markerless claim) — ratification queue. Re-bless: route/Parser.ck trap.md, four E0301 spans +8 cols to the member segment (`String::from_chars` — the head now resolves; line 58's genuinely-dead head correctly unmoved). stdlib-type-clean GREEN with claims live. |
| `5d5c4a5` | **refactor(gates): runtime_registry splits under R3** — the orchestrator's own +99 debt from `b82dc88` (941 > 850, caught one landing later by the full-suite re-run) paid structurally: `runtime_registry/{main 30, registry 733, coverage 202}`, pure motion, same target name; R3's walk already recursive (no escape). registry.rs sits at its structural floor (const body + per-entry docs = 726), 14% headroom, flagged. |

## Gates at stop (orchestrator-run, at `5d5c4a5`)

fmt 0 · clippy `-D warnings` 0 · build 0 warnings · **full workspace suite
EXIT 0** (197 binaries; the 3 canary echoes are captured stdout of green
tests) · arch **22/22** (R8 red-proven personally on the new engine files) ·
stdlib-type-clean **GREEN with the 8 claims LIVE** · corpus trap conformance
green · matcher integration 9/9 · settle 2/2 + negatives 3/3 · call-ceiling
green (135) · race floor green · closing race **54,947** passes/5s
(78,498-validated). `dead_code = "deny"` remains OFF per the owner's
slices-1–8 window — slice 8 is not yet closed (8d/8e remain); re-enable rides
8e as planned.

## Awaiting owner ratification (the batch, grown this session)

- **Diagnostic codes:** E0754 (marker collision, plan_literals §6·3), E0755
  (markerless claim, §6·1) — new this session; plus the twelfth session's
  E0748–E0753 batch still listed as wanted.
- **MAX_FILE_LOC 845 → 850** (syntax_kind.rs flat-enum growth, justified
  in-file) — on top of the prior 822→840→845 chain still queued.
- **R8 banned-literal roster** does not yet include world-type names
  (`"Money"` etc. would pass the scan) — widen when world-type content becomes
  temptation material (8d), or ratify the current primary-name roster as
  sufficient.
- Carried unchanged from the twelfth session: the `ShortCircuit` deviation
  ruling, the sret law-premise note on `slice_function_calls.md`.

## Operating protocol (this session's lessons; prior sessions' carry forward)

- **A sub-agent's suite summary is a claim, not a gate.** The 8c agent's
  full-suite capture was truncated (the corpus binary never appeared in its
  filtered log) and it reported clean-except-r3; the orchestrator's own re-run
  caught the route trap drift. Likewise the 8b-ii "55k restored" claim was
  first re-measured at 10k — through a STALE installed `ckc` (`deploy.sh` had
  not run after the compiler change). Both directions of the lesson: re-run
  the tier first-hand, and re-run it against the binary you just built
  (`src/rust/target/release/ckc` directly, or re-deploy first).
- **The orchestrator's own landings get the same post-check.** The
  RUNTIME_EXEMPT landing ran the registry test but not the arch tier; +99
  lines pushed the file over R3, caught one landing later. Every landing —
  however trivial — gets the arch suite.
- **Stop-triggers keep paying.** 8a's agent parked the claims instead of
  weakening E0751 (the reconciliation was genuinely 8c machinery); 8b's agent
  declined to land an unverifiable matcher half and the split landed
  verified instead. Neither red was forced green.
- **Measured-then-dispatched held**: the gap-matrix scout (14 construct
  probes) turned slice 8's "can proceed" runbook optimism into closed briefs;
  the probe caught that surface `if` would have died at lowering (debt #64)
  inside a "validated" helper.
- Carry forward verbatim (twelfth handoff): closed-brief + stop-trigger
  ladder, sibling worktrees off committed checkpoints, fixtures-never-lead
  (span REFINEMENT from a lawful resolve change is a legitimate re-bless, with
  justification), SendMessage resume-with-ruling, budget honesty, model
  ladder, tuple discipline, never-`git checkout --`-against-live-work.

## Tracked-debt register (deltas from the twelfth-session register)

- #51 (div/mod avoidance) — remains CLOSED; 8a's probe re-confirmed `/`/`%`
  lower via Floor.sdiv/srem on the Int path.
- #64 (surface `if` lowers to `Unsupported`) — **still open, bit twice this
  session** (the parked `days_from_civil` if-body would have died at runtime;
  re-authored as `match`). Owner scheduling still wanted: sugar over `match`,
  parallel surface, or dead grammar.
- #48 (novel-glyph lexer) — still open; now load-bearing for the `??` return
  path (owner ruling above).
- **NEW #69 — suite container-contention flake**: `alloc_roundtrip_run` red
  once under the parallel full suite ("`ck` exited with a status code",
  0.21s), deterministic green ×2 in isolation. Runtime tests share the alpine
  container under `cargo test` parallelism. Deserves a repro/serialization
  pass before it erodes trust in suite reds.
- **NEW #70 — `conforms` compares NamedTuple positionally, ignoring field
  names**: capture-record names are inspection-only; a fold param spelling the
  right types in the wrong name order passes conformance. Tighten when named
  tuples gain name-aware conformance, or rule it as intended.
- **NEW #71 — capture_shape fail-softs**: Optional captures (tags ≥10) and
  sub-pattern-ref captures synthesize `Ty::Unknown` (reconstructing
  `Option<T>` would name `Option` in Rust — forbidden); DateTime's
  `<d: Date>`/`<t: Time>` type-refs return −1 from capture_shape. Scalar
  strictness is real (the mismatch negative proves it); optional/sub-pattern
  strictness is deferred — likely wants the synthesis to go through the
  evaluator/coherence rather than Rust naming.
- **NEW #72 — the settle pass builds a fresh MatcherHarness** (a full
  independent stdlib compile) whenever an app declares its own claims; share
  the closure's provider when the lexer integration (8d) touches this path
  anyway.
- All other entries (1, 5–9, 17, 20, 22, 24, 30, 39–42, 45–48, 53, 55, 60,
  65, 67, 68) carry forward unchanged.

## State at stop

- Branch `wip_v2`; tip `5d5c4a5` (this handoff commit lands on top). The
  session's nine commits interleave with the owner's parallel tensor-session
  commits (tensor_bisect/unlearn/isolate/compose/fedv2/FED-6) — no conflicts;
  landing sets were kept strictly isolated.
- Main tree: owner's untracked `meta.stream` + `ml-challenges.md` — DO NOT
  TOUCH.
- Worktrees: `.claude/worktrees/agent-a7daeb438c6d8e48a` SPENT (the perf-gate
  slice; ported and landed as `e3d80d9` — safe to delete on owner word), plus
  the previously-listed spent set from earlier sessions.
- The installed `ckc` (`~/.local/bin` → libexec) was re-deployed mid-session
  and is current as of `02eaf8e`-era code; NOT re-deployed after 8b/8c
  (compiler changed). Run `./scripts/deploy.sh` at pickup before using the
  installed `ckc` for anything measured.

## NEXT SESSION — ordered work

1. **Slice 8d — the literal pipeline goes end-to-end + the KILL half.**
   Lexer marker dispatch (markers from the settled LiteralClaims table; on a
   trigger, run `match_literal` through the evaluator → one
   `TypedLiteral{claim, captures, span}` token, naming no type); literal
   self-typing at check (claim → TypeId); the `from_literal` const-fold at
   lower (the evaluator over the fold body → the newtype's repr words →
   iconst, per plan_literals §5); a RUNTIME corpus stone proving
   `#12121200` folds and runs. **THE KILL (owner ruled "retrofit NOW"):**
   String/List literals move onto the Literal path — delete the hardcoded
   bindings in `check_lit.rs` (`Lit::Str`→String, `synth_list_at`→List) and
   the string-text re-read; the forbidden-branch arch-test lands with the
   kill. Watch #72 (share the harness) and #70/#71 (strictness) en route.
2. **Slice 8e — closeout.** `data Color` docs rename; re-enable workspace
   `dead_code = "deny"` + sweep (the owner's "after slice 8" condition is
   then met); docs truth-up: `docs/traits.md:26` "no associated constants"
   (stale against plan_literals §2 since 8-pre — verified no lock backs it),
   `docs/*` literal-pipeline pages, R8 roster widening if ratified.
3. **Owner ratifications** (the batch above).
4. **Debt #69** (suite container flake) — cheap, worth killing early.

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -12    # handoff → 5d5c4a5 → 24a76a4 … 02eaf8e
git -C ~/Projects/CkLang status --short      # meta.stream + ml-challenges.md — DO NOT TOUCH
cd ~/Projects/CkLang && ./scripts/deploy.sh  # the installed ckc is stale (post-8b/8c compiler)
cd src/rust && cargo test --workspace --no-fail-fast   # EXPECT: exit 0, 197 binaries
cargo test -p ck_driver --test architecture            # 22/22
cargo test -p ck_driver --test matcher_eval_run        # 9/9 — the CkLang matcher via the evaluator
cargo test -p ck_driver --test literal_claims_settle   # the live claim table
ckc run tests/corpus/primes_actor_garage_wheel_v3      # ≥ ~53k passes (floor 12k, ceiling 135 calls)
```
Then read `plan.md` (the slice-8 entry is rewritten — evaluator + CkLang
matcher) → `plan_literals.md` (bounded loops; the stage-2 seam) →
`plan_execution.md` → this file. The next act is slice 8d.
