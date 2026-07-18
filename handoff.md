# Handoff — CkLang root re-architecture (`wip_v2`)

Owner-requested transition document (2026-07-18, end of tenth session — the
**operators/orchestrate session**, run beside the still-live parallel corpus
session whose uncommitted work sits in the main tree at close). Every claim
below was machine-verified in the writing session — gates run by the
orchestrator first-hand, kills grep-proven, arch rules re-red-proven
personally. `plan.md` is the sole order authority; this file is a witness,
never a blueprint. It is the ONLY sanctioned memory file (owner decision; no
MEMORY.md, no other state files — ever).

## THE OPEN OWNER QUESTION FOR TOMORROW — the String-bounds ruling (blocks B2 landing)

Operators B2 (in-flight, see below) exposed a law collision that is the
owner's alone to rule. **The E0702 it produces is the law working, not a
defect**: literals bucket exactly (`"ck"` → `String<2>`, `"hello"` →
`String<8>` — plan_values_02 §2:224), and §1a rules the `fn` boundary NEVER
coerces ("arguments do not coerce"; the programmer writes `foo(x::u8)`). The
old Rust `+` was bound-blind (`add_result` erased operands to bare
`String<64>`) — the blindness was the unlawful part; trait dispatch exposed
it: `"[x] " ++ t.title` fails because `String<4>` does not fit the invariant
`String<64>` parameter of `Concat<String,String,String>`. Same shape for
`==` between buckets under homogeneous `Equals<T>`. The three paths:

- **(A) Spell the law at the sites (orchestrator recommendation).** Corpus
  concat/equality operands coerce explicitly where buckets differ
  (`"[x] "::String ++ t.title`, or a `let s: String = …` annotation — the two
  written-target sites §1a itself names). No law change, no Rust, no new
  machinery; verbose at literal-heavy sites; exactly the language's
  explicit-everything character. When OQ#25 (const-param arithmetic) lands,
  the generic `Concat<String<a>, String<b>, String<a+b>>` supersedes and the
  site coercions become removable.
- **(B) The size-generic impl now.** The endgame, but genuinely gated on the
  unlanded const-eval arithmetic fork (OQ#25) — not implementable without
  building that machinery first.
- **(C) Amend the lock.** Bound-covariant assignability for value-size
  arguments at the boundary. Erases a line §1a draws deliberately (`let`
  coerces; `fn` boundary never) — a real law revision.

Ruling (A) unblocks the finishing pass immediately: site coercions + the
~20 fixture re-blessings + ratchet back to exactly 98, then post-check and
land — slice 7 complete.

## What this session landed (three commits on `wip_v2`, oldest first)

| commit | what |
|---|---|
| `0bb27d9` | **scalar-repr collapse + the ruled int→float law.** KILL: the 4-bucket `ScalarKind` enum, whole (arch rule **V5** bans the token, red-proven twice — agent and orchestrator). The FS4 `mem_types` channel and mock-state layout now carry the general `ValueRepr` (`Scalar(LeafRepr)` covers every leaf width — u16/u32/floats no longer drop to `None`). ADD: `Floor.fcvt_from_sint` pure 1:1 leaf (root + live Floor.ck + Floor.ckh, target-first; F2 closed set), `impl Convert<i8,f32>`, the two delegating `Add` impls re-authored over explicit Convert (root `a::f32` spelling superseded). `Format::FromSint` emit: target type is data off the FS4 channel, zero per-type dispatch. Debt #35 armed at ONE site (`cross_module` — `method_impls_for_body`), cap held by extracting `provider_variant_facts`. Stones: `mem_width_roundtrip` (u16+u32, exit 42), `int_float_add` (both delegating impls via qualified calls, exit 42). **Closes debts #43 and #33-remainder.** Net production Rust +1 (+113/−112). |
| `e7df181` | **docs debt #44 truth-up** (top-level `docs/*.md` only): 12 coercion sites to the letter form; `syntax.md`'s superseded "universal pin" paragraph re-stated as the two-surface law; empty-list surfaces verified against `coercion_letter_form.cktest` (`[]::<T>` / `[]::<T,N>` specialize, `[]::List<T,N>` coerces). **Closes #44** for top-level docs; `docs/impl/**` not swept. Flagged, unruled: syntax.md's "annotated-bound assignment does not type-check" claim may be stale against plan_values_02 §2 — owner ruling wanted (debt #46). |
| `eeee945` | **operators B1 — the content-driven operator parser, all 22 declared, tables killed.** `operator` keyword + decl parser (`operator_decl.rs`); loader-live `tests/corpus/stdlib/Operators.ck` (header-marked; ONE divergence: `&&`/`||` bodies use implemented block-`if`, the authored `then`-form is design-only) embedded via `include_str!` — one content source; `OperatorTable` settled once; the 59 `parse()` sites ride the standard table; `parse_with_operators` is the content-driven entry (the delete-the-`+` property gate uses it). Lexer: `~ ^ & | ++ << >>` tokens added, each collision individually verified; `>>` lexed whole and split into two `>` at every generic close (`ck_parser/src/angle.rs`) — proven by `List<List<Char>>`/`receive<List<Todo::Task,12>>`. No-associativity UNIVERSAL: same-precedence chains are **E0146** (parentheses-required); `associativity:` label is **E0135**. KILL grep-proven: `infix_binding_power`, `infix_node_kind`, `NEG_BP`, `BANG_BP`, symbol-prefix dispatch. Word-grammar (`is`/`with`/`not`/`and`/`or`, ranges) kept as justified mechanism per the three-layer ruling. Migration: 15 files, 40 chain lines parenthesised (incl. stdlib Assert/Mailbox/Meta/Test). Arch **O1**+**O2**, red-proven (orchestrator re-proved O1 first-hand). Net production ~+489 (the additive half; B2 is the kill half). |

Interleaved from the parallel session (theirs, committed): `688fdc0`
(manual-only slow tier — 5 s drag races leave the default suite), `886ac84`
(corpus v4 + wheel_v1).

## IN-FLIGHT: operators B2 — worktree `.worktrees/operators-b2` (DO NOT DELETE)

Branch `slice-operators-b2`, based `eeee945`, all work UNCOMMITTED in the
worktree. State, orchestrator-verified from the executor's report (gates NOT
yet independently re-run by the orchestrator — that is the landing
post-check, pending the String ruling):

**Done and clean:** compiles all targets 0 warnings; fmt 0; clippy 0; arch
20/20 (**O3** added — whole-token `BinOp`/`UnOp` ban); KILL greps clean:
`hir::BinOp`/`UnOp` + `ExprKind::BinaryOp`/`UnaryOp` deleted entirely,
`binop_lower.rs` (319 lines) GONE, `lower_string_concat` + `is_string_typed`
GONE, `synth_binary`/`value_logical_symbol`/`add_result`/`apply_int_binop` +
codegen/arena/layout arms gone. **Net production −569** (+579/−1148).
Desugar is content-driven: `OperatorTable` extended with `Desugar`
(`TraitMethod(name)` read from `= trait.METHOD(...)`; `ShortCircuit{then_is_rhs}`
read from the `if` body) — no trait/method name in Rust; operators rewrite to
data-last `MethodCall` through the ONE coherence dispatch. Type-algebra
`and`/`or`/`not` → `ExprKind::TypeLogic`/`TypeNeg` grammar nodes (narrowing
only, no lower arm). **Debt #35 CLOSED in-worktree** (all five remaining
`lower_body_full` sites armed). `as_str(Region, Int) -> String` selection
leaf added beside `of_str`/`str_len` (registered at all 4 sites + arch
closed-set; doc comment records the orchestrator ruling: it JOINS the
condemned word-selector family, dies into record construction at the slice-8
`Ty::String` collapse). Pure-CkLang `Bytes::byte_eq`; real-CkLang
`Concat<String,String,String>` + `Equals<String>` bodies in BOTH Preludes.
19 corpus files migrated `+` → `++` (77 sites). `assert::emit_predicate`
reworked content-driven (resolved Call, no shape dispatch); `narrow.rs`
EmptyString recognizer moved to the MethodCall form; E0741 preserved.
String-return ABI gap fixed (`ret_flat_words` — String returns are 2 words).

**Documented deviation:** `&&`/`||` lower via `ExprKind::ShortCircuit`
(Branch+merge, exactly plan_operators §4's prescription), NOT the designed
`Match` desugar — Match was unbuildable in the CST→HIR pass (no mintable
locals, no source text for synthesized `true`/`false` spans, and E0741 would
be lost). Content-driven (`then_is_rhs` from Operators.ck); O3 holds.

**The two REDS blocking landing:**
1. The String-bounds law question (the owner question above).
2. Mechanical: ~20 lexer/type fixtures that use operators WITHOUT loading the
   stdlib now correctly emit E0728 ("no method `add` on `i64`") — re-bless
   from real output + `# trap` lines; untrapped ratchet currently 120, must
   return to EXACTLY 98. (`tests/lex/program_record.cktest`'s
   `Plus`→`PlusPlus` re-bless is already in place.)

**Landing sequence tomorrow:** owner rules → finishing pass (site coercions
per ruling + re-blessings + ratchet) → orchestrator post-check (full gates
first-hand, O3 red-proof via the sed method, `Concat`/`Equals` semantics vs
the `string_eq` canary, `arena_oom` behavior) → rebase over `wip_v2` tip →
land ONE commit → slice 7 COMPLETE (operators fully CkLang: symbols/
precedence in Operators.ck, meaning in Prelude.ck impls, machine ops in
Floor.ck leaves).

## Operating protocol additions (this session's lessons, owner-ratified in-chat)

- **Agent-tool worktree isolation is BROKEN for this repo** (based a worktree
  on stale `551c4f5`, an old wip_v2 ancestor). The orchestrator now creates
  every worktree manually (`git worktree add … <verified tip>`), verifies
  HEAD + anchors in-tree, and points the agent at the path.
- **Never `git checkout -- <file>` against uncommitted slice work** (it
  clobbered `mock_layout.rs` during a V5 red-proof probe; the implementing
  agent re-authored it and the compiler forced exactness). Probe cleanup =
  delete the exact injected line (sed), nothing else.
- **Stop-and-report triggers require a CONCRETE failing case** (a named
  file/test), never a category concern (owner ruling after B1's first stop
  mixed one real collision — `>>` — with category excuses; the re-scoped
  full slice then landed cleanly).
- **Design-then-execute split works:** B2's first agent spent its budget on a
  trace-verified design and stopped CLEAN (tree untouched, budget honesty);
  a fresh executor with the design embedded landed the atomic core. Use for
  future atomic big-bangs.
- Live-parallel landing protocol, budget honesty, model ladder, tuple
  discipline: carry forward from the ninth handoff verbatim.

## State at stop

- Branch `wip_v2`; HEAD `eeee945` → `e7df181` → `0bb27d9` → `886ac84` →
  `688fdc0` → `b580096` (ninth handoff).
- **Main tree carries the parallel session's LIVE uncommitted work** (do not
  touch, do not commit over): modified `runtime_registry.rs` (wheel_v2/v3
  registrations), untracked `wheel_v2/`+`wheel_v3/` apps + test files,
  `meta.stream`, owner's standing `docs/pitch.md`. Land only staged sets.
- Gates at `eeee945` content (orchestrator-run pre-B1-landing): fmt 0,
  clippy 0, suite green except the 3 by-design soft-asserts; arch 19 rules
  green (15 + V4 + V5 + O1 + O2); untrapped ratchet 98.
- Worktrees: `.worktrees/operators-b2` **LIVE** (B2, uncommitted — the next
  session's work). Spent, awaiting owner delete word:
  `.claude/worktrees/agent-a869cf5e8b283f87f`, `agent-afeb1f75bbb7af68e`,
  `baseline-turbofish`.

## Tracked-debt register (deltas from the ninth-session register)

33. ~~heterogeneous delegating impls~~ — **CLOSED by `0bb27d9`** (the ruled
    law landed verbatim; roundtrip + int_float_add stones green).
35. **CLOSED when B2 lands** (one site in `0bb27d9`, the five remaining armed
    in the B2 worktree).
43. ~~u16/u32 widths~~ — **CLOSED by `0bb27d9`** (`mem_width_roundtrip`).
44. ~~doc-prose `::<T>` drift~~ — **CLOSED by `e7df181`** for top-level
    docs; `docs/impl/**` remains unswept (fold into the next doc pass).
45. Carry: fold the B1/B2 runbook deviations into the doc pass (see #47).
46. **NEW** — syntax.md's "annotated-bound assignment does not type-check"
    claim vs plan_values_02 §2's bound-bucket law: owner ruling wanted
    (flagged in `e7df181`'s message).
47. **NEW** — `slice_operators.md` runbook is stale in three ruled ways:
    (a) the glyph-run maximal-munch premise (the specific-token lexer + the
    `>>` parser split is the landed mechanism; the `a +-b` edge applies only
    to a hypothetical future glyph-run lexer); (b) the `&&`/`||` `Match`
    desugar (landed as `ShortCircuit`, §4-conformant); (c) the `then`-form
    bodies (block-`if` divergence, header-documented). Doc truth-up rides a
    slice after B2 lands.
48. **NEW** — novel user operator glyphs (e.g. `~>`) still need a lexer
    token addition; whether a pure glyph-run lexer ever lands is an owner
    scheduling decision, deliberately NOT queued.
49. **NEW (conditional on ruling A)** — the explicit site coercions at
    string `++`/`==` sites are transitional debt retired by OQ#25's generic
    `Concat<String<a>, String<b>, String<a+b>>` impl.
All other prior entries (1, 5–9, 12, 14–20, 22, 24, 26–32, 34, 36–42) carry
forward unchanged.

## NEXT SESSION — ordered work

1. **Owner rules the String-bounds question** (top of this file).
2. **Finish + land B2** (finishing pass → orchestrator post-check → rebase →
   one commit). Slice 7 complete.
3. **Phase boundary: present the slice-8 (prelude/literals) plan** for owner
   sign-off — `LiteralDSL.ck` + the generic bounded-regular engine, world
   types, the `Literal<T>` claim mechanism, the String/List literal-binding
   kill, and the `Ty::String`/`EmptyString` → `Nominal` collapse (which also
   retires the `of_str`/`str_len`/`as_str` selector bridge into record
   access/construction).
4. Doc truth-up pass (debts #45/#47, `docs/impl/**` half of #44) rides a
   slice.

## Pickup checklist

```
git -C ~/Projects/CkLang log --oneline -6     # eeee945, e7df181, 0bb27d9, 886ac84, 688fdc0, b580096
git -C ~/Projects/CkLang status --short       # parallel session's uncommitted work — DO NOT TOUCH
git -C ~/Projects/CkLang/.worktrees/operators-b2 status --short   # the live B2 worktree
cd ~/Projects/CkLang/src/rust && cargo test --workspace --no-fail-fast
# EXPECT (main tree): green except 3 by-design soft-asserts, modulo whatever
# the parallel session's uncommitted registry/app state does to its own gates.
# The B2 worktree: compiles clean; red ONLY on the two documented items
# (String-bounds sites + the ~20 unre-blessed fixtures / ratchet 120→98).
```
Then read `plan.md` → `plan_execution.md` → this file → the B2 section above.
The orchestrate command's per-slice loop resumes at step 4 (post-check) once
the ruling and finishing pass are in.
