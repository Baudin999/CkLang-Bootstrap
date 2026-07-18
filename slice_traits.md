# slice_traits.md — the runbook for slice 6 (traits, incl. Show)

The orchestrate-ready implementation plan for **plan.md slice 6**. Its law is
[`plan_traits.md`](plan_traits.md). This file is the *how*, and it corrects the
one load-bearing claim the leaf gets wrong. Paths relative to `src/rust/crates/`.

## Why a slice file exists (the leaf's false premise)

`plan_traits.md` §2 says "the trait machinery is already built… reuse what exists."
Two gaps make that not-quite-true, and both are **generic key widenings, never
per-type arms**:

1. **Subject — already closed by slice 2.** Today the coherence table skips any
   `impl` whose subject is a Primitive / `String` / `EmptyString` (`coherence.rs`
   module doc: "a first argument that is a primitive (no TypeId yet)… is skipped",
   `:22–24`). Slice **3b** dissolves this by making every scalar a declared
   `Ty::Nominal` with a real `TypeId` — so `impl Add<i64, i64, i64>` gets a subject
   like any nominal. This slice inherits that; it builds **no** `CoherenceSubject`
   enum and touches **no** `Ty::Primitive`/`String`/`EmptyString` variant (3b
   deleted them).
2. **Arity — the residual real work.** The table is keyed `(TraitId, TypeId)` — a
   **single** subject. But binary-op traits are `Op<A, B, R>` (owner decision,
   2026-07-10; `plan_traits §1a`), so the key must carry the **operand pair**, not
   one type. Widening `(TraitId, TypeId)` → `(TraitId, TypeArity[≤6])` so
   `Add<i8, f32, f32>` and `Sub<Time, Time, TimeSpan>` register distinct rows keyed
   on their input positions is what this slice does — one hash probe still, no solver.

## Owner decisions — recorded (recommendations; confirm before Step 1)

1. **Coherence-key representation — resolved (subject by 3b, arity by §1a).** The old
   `CoherenceSubject`-enum question is gone: slice 2 makes every scalar a declared
   `TypeId` (`Ty::Nominal`), so no enum, no synthetic ids, no `ItemRef` change. And
   per `plan_traits §1a` the key is a **bounded `TypeArity` list — `(TraitId,
   TypeId[≤6])`** (bucketed `2^k = 8`): one slot for a relational/unary trait, the
   operand pair for a binary-op trait, with `R` a determined output never in the key.
   The `ProjectCoherenceTable` `rows` map (`coherence.rs:81`) re-keys from `(TraitId,
   TypeId)` to `(TraitId, TypeArity)`; still one hash probe, no solver. This slice's
   Steps 1–2 fold into 3b (subject) + the §1a arity widening. **Gate: slice 2 lands
   before this slice.**
2. **Body split — recommend landing the Primitive impl BODIES here** (`= Floor.iadd`,
   …), not just the declarations + coherence infra. plan.md orders **intrinsics (1)
   before traits (6)**, so `Floor.*` is live and the bodies are legal. **Gate:**
   confirm slice 1 has actually landed `Floor.ck` before starting — the bodies
   cannot resolve otherwise.

## Depends on

- **Slice 1 (intrinsics / `Floor.ck` live)** — hard. Impl bodies call `Floor.iadd`
  etc.; the floor leaves must exist and be callable.
- **Slice 4 (values_02 — `String` as a value type)** — for the `Concat` and
  `Show<Int>` bodies (which build a `String` from a buffer). Declarations can land
  ahead; those specific bodies gate on String-value construction.
- **Consumed by slice 7 (operators)**, which binds `+`/`==`/`++`/`<` to these
  methods and deletes the `binop_lower` arms. This slice does **not** touch
  `binop_lower` (`plan_traits` §5 defers it to operators).

## ADD to the `.ck` spec files

- Land **`Prelude.ck`** (trait declarations `Add`/`Sub`/`Mul`/`Div`/`Rem`/`Neg`/
  `Ord`/`Equals`/`BitAnd`/`BitOr`/`BitXor`/`BitNot`/`Shl`/`Shr`/`Not`/`Concat`/
  `Convert`/`Pow`/**`Show`**, and every Primitive impl over `Floor.*`) into
  the live stdlib (`tests/corpus/stdlib/`) and register it in the always-linked set
  (the closure loader, `ck_driver/src/load.rs`). The roster is already authored in
  root `Prelude.ck`.
- **`Show` (absorbed from `plan_show.md`, `plan_traits` §7):** `Show<Int>` CkLang
  itoa, `Show<Bool>`/`<Char>`/`<String>`, `Show<f64>`/`<f32>` to a precision const.
  `Show<Int>` needs integer `/`,`%` (the `Div` operator → `Floor.sdiv`/`srem`, with
  the divide-by-zero `Panic::raise`) and String-value construction — so its **body**
  lands once those are in; the **declaration + coherence** land here.

## Steps (ordered, anchored)

- **Step 1 — widen the coherence key from one subject to a bounded operand arity.**
  The table is keyed `(TraitId, TypeId)` (`coherence.rs:81`); `resolve_impl_key` →
  `lookup_type` (`ck_types/src/coherence.rs:391–403`) resolves a **single**
  `ItemRef::Type(TypeId)` subject. Re-key the `ProjectCoherenceTable` `rows` map to
  `(TraitId, TypeArity[≤6])` — the ordered **input-position** `TypeId`s (one slot for
  a relational/unary trait, the operand pair for a binary-op trait; `R` is the
  determined output, never in the key — `plan_traits §1a`, `plan_coherence §1`).
  Population walks each `impl`'s input positions. Still one hash probe, no solver.
  **One generic widening — no `CoherenceSubject` enum (3b made every scalar a
  `TypeId`), no per-type arm.** (Every subject is now `Ty::Nominal`, so `lookup_type`
  needs no primitive variant — the `ItemRef` change the old step planned is moot.)
- **Step 2 — route nominal receivers through the arity key.** With scalars now
  `Ty::Nominal` (3b), `resolve_method_call` already reaches `coherence.traits_for`
  for them (`ck_types/src/method_call.rs:325`); the old `_ => Vec::new()` arm that
  discarded `Ty::Primitive | Ty::String | Ty::EmptyString` candidates
  (`:338–341`) is **gone with those variants**. The change here is threading the
  **operand pair** (not just the receiver) into the lookup key so a binary-op call
  probes `(Trait, [A, B])`; extend `receiver_subst` (`:287–290`) accordingly.
- **Step 3 — KILL the Rust name-keyed primitive-trait table.** Delete the
  `PRIMITIVE_TRAITS` const and the `decide` primitive arm that grants
  `Equals`/`Hash` "by language definition" (`coherence.rs:55` and `:163–170`). Once
  `impl Equals<i64>` etc. register real rows from `Prelude.ck`, `decide` probes the
  table for primitives too. **Keep** `DERIVABLE_TRAITS` (`:44`) — auto-derive is a
  separate concern.
  - **Do NOT pull forward** the `binop_lower` helpers (`is_int_typed`/
    `is_string_typed`/`is_scalar_typed`/`distinct_scalar_cmp_ty`/`scalar_binop`,
    `binop_lower.rs:206–358`): `plan_traits` §5 defers them to the operators slice.

## Arch-test (mandatory, error-level)

In `ck_driver/tests/architecture/main.rs`: **no Rust name-keyed primitive-trait
table survives** — `PRIMITIVE_TRAITS` is gone, and primitive trait-satisfaction
flows only through registered coherence rows. (The `binop_lower`/`BinOp`-match test
belongs to the operators slice, not here.)

## KILL (Rust shrink)

`PRIMITIVE_TRAITS` const + the `decide` primitive arm (`coherence.rs:55`,
`:163–170`). The coherence-key widening (Step 1) and receiver routing (Step 2)
generalize existing code — they add no branch keyed on a type name.

## Definition of done (per `plan_execution.md` §6)

`impl Add<i64, i64, i64>` (and the roster) register real coherence rows; `1 + 1` /
`s ++ t` / `a == b` resolve to their methods; `Prelude.ck` is live and
always-linked; `PRIMITIVE_TRAITS` is deleted (dead-code gate green); the arch-test
is present and passing; the 692-test suite is green.

---

# APPENDIX — measured state + runbook revision (orchestrator scout, 2026-07-17)

**This appendix supersedes the runbook above where they disagree.** A read-only
Opus scout probed the live tree (post lowering-completeness slices, pre-alloc-
landing); every claim below was measured, not inferred. Headline: **the runbook
above badly understates the slice** — the authored `Prelude.ck` produces **240
errors** today (E0035 ×185, E0046 ×45 + cascade); the real work is 3–4
sub-slices. The five owner rulings of 2026-07-17 (commit 27a06d6) are law:
E0730 scoped to method-sugar traits (operator traits exempt — `fn add(a: A,
b: B)` is lawful); `= expr` bodies legal in impl/trait (unify fn-body parsing);
`Floor::` canonical; NamedTuple is its own internal type carrying (label, type)
pairs; bare-width literals conform (pins landed).

## Measured probe table (all reproduced)

| # | Probe | Outcome | Deciding anchor |
|---|---|---|---|
| P1 | `trait Add<A,B,R>{fn add(a:A,b:B)->R}` | E0730 at declaration | `trait_methods.rs:286`; `diag.rs:677` |
| P3 | `trait Ord<T>{fn lt(a:T,b:T)->Bool}` | clean | ″ |
| P4 | `impl Add<i8,i8,i8>` + `impl Add<i8,f32,f32>` | E0709 collision | key `(TraitId,TypeId)` `coherence.rs:81`; subject = first arg `ast.rs:308` |
| P6 | `impl Ord<Money>` + `x.lt(y)` | clean — static dispatch works | `method_call.rs:325` `traits_for` |
| P7 | `fn f(a:i8)->i8 = a` in impl | E0035 | `fn_decl.rs:95-101` (ruled: unify) |
| P10 | whole `Prelude.ck` as app | **240 errors** | ″ + `impl_decl.rs:101` (E0046, debt #10) |
| P11 | `composes Nonexistent` | silent (debt #14) | `coherence.rs:299` |
| P12 | `composes Ord` w/o impl, `a.lt(b)` | E0728 — non-derivable composes registers no row | `coherence.rs:44,55,299` |
| P13 | `s.size` param value-field | E0718 (debt #11) | `field_access.rs:100-103` |
| P14 | `impl Show<(| a:u8,b:u8 |)>` | silent — seal unenforced (debt #13) | no seal check |
| P15 | `impl Bar<5>` literal in type slot | silent (debt #12) | `ast.rs:323` |
| P17 | `t.nonexistent` on a tuple | silent Opaque→Unknown | `field_access.rs:112` |
| P18 | `operator infix + {…}` | E0013 — no production (operators slice) | parser |

Scalar impls DO key (slice 2's TypeIds; `coherence.rs:409`, unit test :432);
only the ARITY collides (P4). `PRIMITIVE_TRAITS` fallback: `coherence.rs:55,
159-173` (debt #4). `+`-as-concat transitional: `binop_lower.rs:51-53` —
**operators-slice kill, traits does not touch binop_lower**. Show: no code
exists. Stdlib auto-enumerates by `read_dir` (`ck_load/src/loader.rs:267-296`)
— the runbook's "register in load.rs" step is STALE; dropping `Prelude.ck` in
the dir links it.

## The gap map (fix shapes)

- **G1 coherence key → `(TraitId, TypeArity[≤6])`**: re-key `rows` +
  `impl_type_args` (`coherence.rs:81,89`); population walks input positions
  (`register_impl:331`); generic positions wildcard (§1b of plan_coherence).
  Readers: `impl_of`/`implements` (`predicate_check.rs:103`), `traits_for`/
  `type_args_for` (`method_call.rs:288,325`), `decide` (+`fields.rs:329`).
  ~200-300 LoC incl. 15 unit-test sites.
- **G2 binary-op dispatch needs the operand pair**: `method_call.rs:325` uses
  only the receiver TypeId; thread the `[A,B]` key (~40 LoC).
- **G3 `= expr` bodies** (ruled): `fn_decl.rs:95-101` (~20 LoC parser unify).
- **G4 E0730 scoping** (ruled): `trait_methods.rs:286` — fires only for traits
  whose method has exactly one primary-typed parameter.
- **G5 E0046 impl-member surface** (debt #10): `impl_decl.rs:101,112`.
- **G6 delete `PRIMITIVE_TRAITS`** (debt #4): needs T-2's real impl rows first;
  re-specify `decide_primitive_satisfies_only_language_defined_traits:597`.
- **G8 `s.size`** (debt #11): `record_field_id` surfaces type parameters.
- **G9 silent fail-softs** (debts #12/#13/#14 + tuple Opaque): add diagnostics;
  #14 must stay silent until the FULL `Types.ck` lands (the trimmed live
  roster relies on the silence — sequencing).

## Sub-slice split (dependency order)

- **T-0 parser**: `= expr` in impl/trait (ruled) + E0046 impl-member forms.
  Unblocks everything. Sonnet-tier under a closed brief. **LANDED 2026-07-17**
  (trait-decl bodies stay signature-only per docs/traits.md's no-default-bodies
  lock — "impl/trait position" in the ruling reads as "when implementing").
- **T-1 coherence key + E0730 scoping** (both ruled). Opus.
- **T-1b impl-body pipeline** — INSERTED 2026-07-17 (orchestrator measurement):
  impl method bodies are parsed and coherence-KEYED but **never name-resolved,
  typechecked, lowered, or emitted** — no `ImplDecl` reference exists in
  ck_resolve/ck_hir/ck_lower/ck_driver, impl methods are never allocated a
  `FnId` (`ck_resolve/lib.rs:311` `unreachable!`), and no corpus test contains
  an `impl`. TY5 "method-call sugar built" is true at the TYPE level only:
  `method_call.rs:96` records `ResolvedMethod{trait_id, method}` into
  `TypeckResults.resolved_method`, which lowering receives but never reads —
  `lower.rs:378` `lower_method_call` sends every trait method to
  `ExprKind::Unsupported`. See "T-1b runbook" below. Without T-1b, T-2's
  Prelude lands parse-clean but DEAD (stdlib_type_clean green vacuously).
  Runs after T-1 (shares method_call.rs/coherence.rs). Opus.
- **T-2 land `Prelude.ck` + full `Types.ck`; DELETE `PRIMITIVE_TRAITS`**
  (debt #4). Show/Concat DECLARATIONS only — bodies stay pending (Concat's
  `String<sa+sb>` gated on OQ#25; Show<Int> itoa needs Div lowering =
  operators slice). Arch-test: no name-keyed primitive-trait table survives.
  Opus.
- **T-3 fail-soft cleanups + `s.size`** (debts #11-#14) — gated on the
  NamedTuple implementation (ruling 4A). The 2026-07-17 analysis measured only
  the RECORD lowering law as landed; the tuple lowering arm (tuple literals ride
  that positional frame law, and tuple values cross a `fn` boundary as a
  word-list) landed with S7. The tuple/labels (projection) slice runs before or
  alongside T-3.

## Regression surface

15 coherence unit tests (re-keyed by T-1); `method_call` Convert tests; E0730
tests (T-1 changes them); arithmetic corpora (calc/primes*/float_arith —
LOW risk: traits only adds rows until operators redirects `+`); the V3c
composes fixtures + trimmed-Types.ck silence (#14 sequencing); zero corpus
.cktest goldens assert coherence codes (churn is in unit tests). Arch harness:
R1-R6/P1-P3/V1-V3 exist; traits adds its own rule (T-2).

## Open items reserved to the owner (from the scout, still unruled)

- E0726 (`{}::<Admin> with u`): scout reads CORRECT-BY-DESIGN (specialization
  is not construction) — confirm before anyone "fixes" it.
- Trait-field vs parameter value-field (debt #11): `Types.ck` composes
  `Sized<String,size>` AND declares `size` as a parameter — confirm one field,
  not two.
- Debt #12: distinguish legal value-parameter args (`Sized<Buf,12>`) from a
  bare literal in a type slot before diagnosing.
- **NEW 2026-07-17 — the `not` keyword collision**: `plan_traits` rosters
  `Not<T>` with method `not`, but `not` is a hard lexer keyword
  (`ck_lex/keywords.rs:30`), so `fn not(...)` fails at the name slot (10 of
  Prelude.ck's 12 post-T-0 residual errors). Rule one of: rename the roster
  method · make `not` contextual in name position · drop the word-keyword.
  Until ruled, T-2 lands Prelude WITHOUT the `Not` trait+impl (re-filed debt).

## T-1b runbook (read-only Opus scout, 2026-07-17; anchors at wip_v2 ~3640a83 — re-grep before editing)

The reference path: **every stage is keyed by `FnId`** (collect
`ck_resolve/lib.rs:279` → bodies `bodies.rs:204` `bodies_by_fn` → signatures
`driver.rs:245` → typecheck `driver.rs:210`/`check.rs:161` → discovery
`user_fns.rs:148`+`:397` (`user_callees` scans `Ref(Item(Fn(id)))`) → mono
`compile/mono.rs:119` (mints stamp FnIds `:199`) → codegen `user_fn.rs:194`,
symbol `ck_user_fn_{FnId.0}`). Impl methods join that spine; **the one law**:
resolved MethodCall → `(trait_id, receiver TypeId)` → `coherence.impl_of`
(`coherence.rs:102`) → `(ImplId, method) → FnId` → ordinary direct `Call`
(data-last: `args…, receiver`). Static, no vtable (plan_coherence §1a).
FORBIDDEN shortcut: name-matching dispatch in codegen — erase to `Ref(Fn)` in
lowering instead.

Gaps in dependency order (~200-300 LoC total):
1. **(c) identity first**: mint one `FnId` per impl method at collection via
   `interner.alloc_fn` (`ck_hir/lib.rs:451`); registry = side table
   `(ImplId, method Symbol) → FnId` on the Interner (mirrors `record_fields`;
   `ImplData` `ck_hir/lib.rs:203` carries no method list). Add
   `ImplDecl::methods()` accessor (`ck_syntax/ast.rs:330`, ~4 LoC).
2. **(a) resolve**: `bodies.rs:259-264` `DeclHead::Impl(_) => {}` arm → walk
   methods, produce `ResolvedBody` into `bodies_by_fn` keyed by the minted
   FnId (~25-40 LoC). Impl head type-args go in the vacant item scope level
   (`bodies.rs:22-25`).
3. **(b) typecheck**: `driver.rs:177-183` `DeclHead::Impl(_) => None` →
   `check_impl_bodies` sibling: per method, `check_fn_body` against the TRAIT
   method signature (`TraitMethodTable.lookup`) with impl-head args
   substituted (same substitution as `receiver_subst`, `method_call.rs:281`)
   (~40-70 LoC).
4. **(f) call sites (the linchpin)**: extend `ResolvedMethod`
   (`method_call.rs:145`) to carry the `ImplId` (computable at `:95` via
   `impl_of`, currently dropped). Driver settles a span-keyed
   `MethodCall span → method FnId` table (the `GenericStamps` template,
   `mono.rs:10-13`, threaded like `user_fns.rs:363-388`); `lower.rs:378`
   rewrites the resolved MethodCall to `Call(Ref(Item(Fn)))`. Discovery then
   auto-finds it (~60-80 LoC).
5. **(d) generic-impl mono — DEFERRABLE** (nothing exercises it until Concat):
   instantiation args come from the coherence row (`type_args_for`,
   `coherence.rs:134`), NOT `generic_insts` — needs its own stamp channel.
   Preserve mono's deterministic arena-order minting (`mono.rs:14-17`).
6. **(e) codegen: 0 LoC** — `emit_user_fns` emits any FnId handed to it.

Breakage points: `user_fns.rs:413` `fn_decls_by_id` maps top-level fns ONLY —
impl-method discovery needs an impl-aware decl map or lookup fails silently
(`resolve_work` `user_fns.rs:275` skips, doesn't error; same silent-miss at
`driver.rs:238`). Fixtures with erroneous impl bodies start diagnosing once
(b) lands (intended). Receive-slot (`driver.rs:280`) and mock-op
(`user_fn.rs:82`) paths show the side-channel + synthetic-FnId patterns;
impl methods are simpler (`param_base = 0`).
