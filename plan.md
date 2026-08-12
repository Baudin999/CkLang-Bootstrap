# plan.md — the root plan: CkLang runs itself, Rust only compiles

THESE plan*.md docs are the TOBE, the /docs/* are CURRENT. The TOBE docs are 
leading. Always. When in doubt, ask.

This is the **root planning document**. It owns the goal and the **slice
sequence**, and it dispatches into the per-subject leaf plans (`plan_*.md`) and,
where a slice needs orchestrate-ready implementation detail the leaf does not
carry, into a **slice file** (`slice_*.md`). It is the *only* doc allowed to cite
a `plan_*` leaf or a `slice_*` file.

It is not a log. Current implementation state is not recorded here.

## The doc architecture (read once, hold always)

- **`plan.md` is the root.** It names the goal and the ordered slices, and links
  each slice to its leaf and (when one exists) its slice file. Nothing else links
  to a leaf or a slice file.
- **`plan_*.md` are leaves — the law (soll).** Each is the settled ruleset for one
  subject (`plan_values_02`, `plan_literals`, `plan_intrinsics`, `plan_traits`,
  `plan_operators`, `plan_actor`). A leaf is the *what/why*: the rules the code
  must obey, stated once. A leaf is **never cited by any other doc** — not by
  `docs/*`, not by another leaf's prose except as a declared slice dependency.
  When the code disagrees with a leaf, the **code is wrong**.
- **`plan_*.md` (and the `.ck` design files) lead; `docs/*` follow.** The leaves —
  and the canonical `.ck` design files they govern (`Operators.ck`, `Floor.ck`,
  `Types.ck`, `Prelude.ck`, `Alloc.ck`, …) — are the **future and the law (soll)**: they lead.
  `docs/*` describe **current implementation (ist)** and are **never leading**. When
  a `docs/*` page disagrees with a leaf or a `.ck` design file, the leaf/`.ck` wins
  **by definition** and the `docs/*` page is stale-pending-slice — it is updated to
  match when that slice lands, never the reverse. Never edit a `docs/*` page to
  describe unbuilt behavior.
- **`slice_*.md` are slice files — the how (orchestrate-ready).** A slice file is
  the **file-anchored implementation runbook** for one slice: ordered steps naming
  the exact Rust to delete (the shrink) and the `.ck` to add, the arch-test to
  land, and the owner decisions the slice is gated on. A slice file exists **only
  where the leaf lacks enough anchored detail to orchestrate** — it is *additive*.
  Where a leaf already carries verified, file-anchored steps (e.g.
  `plan_values_02` Steps 1–5), **no slice file is written**; the leaf *is* the
  runbook. A slice file never restates the law — it cites its leaf and adds the
  mechanics.
- **Retiring a slice file (2026-08-12).** When a slice lands, its runbook is
  **deleted** — the law survives in the leaf, and a spent runbook is a second
  store that rots. **Three do NOT retire, because slices 2, 3 and 5 have
  *no leaf*:** `slice_primitives.md`, `slice_alloc.md`, `slice_function_calls.md`
  are the sole authority for their subject, and production Rust cites them by
  name (`ck_types/src/ty.rs`, `ck_hir/src/leaf.rs`, `ck_lower/src/layout/mod.rs`,
  `tests/architecture/primitives.rs`). Deleting one deletes law the code points
  at. They should be **promoted to leaves** (`plan_primitives.md`,
  `plan_alloc.md`, `plan_calls.md`) rather than deleted — an owner call, not
  taken here.
- **ist vs soll.** The `plan_*` / `slice_*` docs (this file + the leaves + the
  slice files) are the **future — the target (soll)**. `docs/*` describe **what is
  currently implemented (ist)**. When a plan and a `docs/*` page conflict, the
  **plan wins**: it defines where the code is going. `docs/*` is updated to match
  only as the slice lands.

## The goal (read this twice)

**Rust is involved in exactly one thing: compilation.** Everything that *runs*
is CkLang. There is no Rust runtime, no libc, no `ck_rt` — not for `ckc run`,
**and not for `ckc test`** (a test binary is not a special binary; a divergent
test link path is a divergent path we refuse to carry).

```
what runs                        what compiles
─────────────────────────       ─────────────────────────────
CkLang program                   Rust: ckc (lex → parse-operators →
CkLang stdlib:                          parse → resolve → typecheck →
  Buffer, File, Log, Clock,             HIR → Floor-core → Cranelift →
  Mailbox, Scheduler,                   static ELF)
  Supervisor, Test, Meta
CkLang root:                     Cranelift: MECHANICAL emission only —
  Floor, Alloc, Types,             the opcode named in Floor.ck's
  LiteralDSL, Prelude,             `intrinsic.<op>` body, emitted verbatim
  Operators
─────────────────────────
over the closed set of pure 1:1    The compiler stays dumb and generic;
`intrinsic.<op>` leaves: syscalls,  the language expresses itself.
`Memory`/`mmap` ops, the scalar
ISA (+ the one sanctioned tick grain)
```

The floor is the **closed set of pure 1:1 machine emissions** — the raw
syscalls, the `Memory` machine-ops, and the scalar ISA — each named explicitly as
`intrinsic.<op>` **in `Floor.ck`** and emitted verbatim, plus exactly one
sanctioned non-1:1 grain: the recurring tick (`Floor.tick`, `setInterval`-style —
owner-locked; **there is no scheduler cycle / loop-head**). The identifier after
`intrinsic.` *is* the opcode: codegen emits it with zero translation — no
`name → opcode` table, no per-op decision in Rust. An intrinsic **emits, it never
translates**: anything needing two instructions, a branch, or a compiler decision
is not an intrinsic — it is CkLang over the leaves (`plan_intrinsics.md`). When
something is missing, the answer is **write CkLang**, never grow the compiler.

## How the slices are executed → [plan_execution.md](plan_execution.md)

The slices below are executed **in place, on the `wip_v2` branch, as strict
subtraction — gated so nothing survives that a plan killed.** Each slice's
additions are the easy half; its **kill-list** is binding, and a dead-code gate
plus a mandatory error-level forbidden-branch arch-test refuse to build if any
killed construct reappears. No transitional half-migrated state, no "remove it
later." The full discipline — the modify-not-rewrite decision, the dead-code
forcing gate, the three-layer enforcement, and the per-slice definition of done —
is `plan_execution.md`.

## The resolution model — one definition per key → [plan_coherence.md](plan_coherence.md)

CkLang has **no overloading**: every call resolves to exactly one body. That single
invariant is enforced by **three distinct mechanisms with three keys** — **N4** name
resolution (`Mod::f` / `Actor::f`, keyed by path), **flattening** (closed-generic
monomorphization: one body specialized per type-argument tuple), and **TY4
coherence** (trait methods + operator desugars, keyed `(TraitId, TypeArity[≤6])`).
Coherence is the **sole** place a name maps to many bodies; it is resolved **at
compile time on static types** (no vtable, no `dyn`, no runtime dispatch); and it
must **never** be conflated with flattening (which is *emission*, not *dispatch*).
The full law — the `provide`-vs-`select` test, how a bounded generic composes both,
and the static-dispatch locks — is `plan_coherence.md`. `plan_traits` rests on it.

## The parameter model — types carry value components → [plan_parameters.md](plan_parameters.md)

A **lowercase parameter** on a `newtype`, `record`, or `trait` is, by one locked
declaration (2026-05-29), **both** a **type-level slot** (part of identity —
`String<5>` ≠ `String<8>`) **and** a **value-level field** (readable on every value).
That single mechanism is the whole answer to "where is the line between types and
values?" — the line is drawn by **which form you pick** (`<param>` vs a body field),
not by the value's nature, and it is the same over any value type (`String<size: Size>`,
`Car<passengers: u8>`, `Role<tag: String<12>>`, `while<depth: u16>`). It underpins
bounded-everything (the bound is a compile-time parameter the ring-fence sizes from),
and its follow-up — **const-parameterised** parameters and **arithmetic in a result
type** (`Concat<String<sa>, String<sb>, String<sa + sb>>`) — is `docs/types.md`'s named
OQ#25, gated on the `from_literal` const-eval fork. The full law, with every worked
example, is `plan_parameters.md`. `plan_traits` and `plan_coherence` rest on it.

## The layering — root, then stdlib (read once, hold always)

Everything is built in two tiers. The **root** is the self-contained bottom: the
`.ck` units that depend only on the one(s) below them, and that **supersede the old
low-level `tests/corpus/stdlib` units** (`Memory.ck`, `Sys.ck`) — those are deleted,
not kept. The **stdlib** (`Buffer`, `File`, `Log`, `Clock`, `Mailbox`, `Scheduler`,
`Supervisor`, `Test`, `Meta`, …) lives *on top* of the root and is ordinary CkLang
over it — the language slices below build the root; the stdlib is downstream of them.

```
root  (bottom-up, each depends only on the unit(s) below it)
──────────────────────────────────────────────────────────────
  Floor.ck      the closed 1:1 machine floor — depends on NOTHING
  Alloc.ck      region / arena library over Floor (supersedes Memory.ck)
  Types.ck      the type roster (scalar aliases, String/List, world-types, Error)
  LiteralDSL.ck the exotic-literal pattern DSL (char classes, grammar forms, claims)
  Prelude.ck    the operator-trait tier + Primitive impls
  Operators.ck  the operator symbols
──────────────────────────────────────────────────────────────
stdlib  Buffer, File, Log, Clock, Mailbox, Scheduler, Supervisor, Test, Meta, …
```

## The slices — the build sequence (soll)

The remaining language work, **in dependency order, root-first**. Each slice names
its **leaf** (the law) and its **slice file** (the runbook), writing the latter only
where the leaf is not already an orchestrate-ready, file-anchored plan. Later slices
depend on earlier ones.

1. **intrinsics — the root floor** → [plan_intrinsics.md](plan_intrinsics.md)
   *(no slice file — retired 2026-08-12; the leaf is the runbook.)*
   The floor lands first because everything stands on it. An intrinsic is a **pure
   1:1 machine emission**, named explicitly as `intrinsic.<opcode>` in `Floor.ck` and
   emitted verbatim — the identifier after `intrinsic.` *is* the opcode. Adds the
   **scalar ISA** and `Floor.tick` as floor leaves; deletes the name-keyed registry
   (`is_registered_intrinsic`); makes the source name the opcode (new parser +
   resolve + codegen plumbing — **not** pure deletion); **consolidates the old corpus
   `Memory.ck` + `Sys.ck` into `Floor.ck`**. `Floor.ck` **depends on nothing** — it
   declares its own machine types (`usize`/`Region`/`Handle`/`TickHandle`). Condemns
   every compound "lowering-pass special form" (`Supervisor::*`, `Test::*`, the
   `String`/`Bytes` word-selectors) to re-expression as CkLang in its owning slice.

2. **primitives — the scalar leaves become declared types** → *no leaf* ·
   [slice_primitives.md](slice_primitives.md)
   The scalar set (`i8`…`i64`, `u8`…`u64`, `f8`…`f64`, `Bool`, `bit`, `byte`,
   `Char`) stops being compiler-known-by-name and becomes **opaque leaf `newtype`s
   declared in `Floor.ck`**, each carrying a `{ size, signed, float }` machine-
   attribute block that a generic `(float, size) → Cranelift-type` function reads —
   no per-name arm. With every leaf now a real `TypeId`, the dedicated `Ty::Primitive`
   variant **collapses into `Ty::Nominal`** (the ~45-file shrink), so `impl Add<i8>`
   registers an ordinary coherence row and the traits slice's coherence-key problem
   **dissolves**. (The `Ty::String`/`Ty::EmptyString` collapse rides with the value
   slice, which owns `String<N>`.) Depends on slice 1 (Floor.ck loadable); feeds
   slice 6 (traits). Amends `plan_values_02 §4a` (leaves are declared, not by-name).

3. **alloc — the region / arena library** → *no leaf* ·
   [slice_alloc.md](slice_alloc.md)
   `Alloc.ck` lands as an always-linked root unit directly over the OS floor
   (`Floor.mmap`/`munmap`/`handle_at`/`load`/`store`): `os_acquire` / `os_release`
   (the `Region`-building wrappers — **NOT** floor leaves, since pairing an address
   with a size is >1 op), `slice` (pure offset carving), the typed `read`/`write`
   doorway, and the per-dispatch bump `Arena`. This **is** the whole memory model —
   no heap, no GC, no free-list, no borrow checker — and it **supersedes the old
   `Memory.ck`**. Depends on slice 1 (Floor loadable) **and — measured, 2026-07-11 —
   on the values slice (record construction, cross-module type-position resolution)
   and the function-calls slice (the record-by-value word-list ABI: a `Region` is a
   real two-word `{offset, size}` value, not one raw address word)**, so it **runs
   after them** (owner-approved reorder, 2026-07-11; the sequence below stays
   root-first by subject, execution order is values → function calls → alloc).
   Feeds the value law (`String`/`Concat` copy into a region), the ring-fence
   (slice 9 §1a), and the actor arena.

4. **values** → [plan_values_02.md](plan_values_02.md) *(leaf is the runbook —
   no slice file; Steps 1–5 are verified and file-anchored).*
   The value-type law: a literal self-types; one coercion with two surfaces
   (`let x: T = e` and the coercion turbofish `e::T`, distinct from the
   `e::<…>` specialization surface); the strict `fn` boundary (strict in, strict
   out — no implicit reshape); bounded PODs and the `2^k` bucket; `String<N>` (and
   `type String = String<64>` as the bare default); and the boundary crossing —
   **no pointers**, every value is a `(position, length)` offset into the actor's
   fenced region, so a send is **one copy-and-rebase rule** with no codec-vs-copy
   split. **Scope is Steps 1–5** and wiring the base `Types.ck` roster (String/List
   declared) always-linked; the `Types.ck` world-types + literal pipeline that its
   old Step 6 described are **relocated to slice 8** (they depend on traits,
   operators, and the pattern DSL, all later).

5. **function calls** → *no leaf* · [slice_function_calls.md](slice_function_calls.md)
   The `fn`-boundary / calling-convention half of values made concrete: the
   Cranelift **multi-value ABI** that passes and returns a POD's ordered word
   sequence, strict-in / strict-out. Selection is on shape/width, never on a type
   name. The multi-value machinery already exists generically (no name-keyed arm
   to kill); the gap is a `ValueRepr::Record` word-list case so a multi-field POD
   can cross by value. Depends on slice 4 (the record→word layout law); independent
   of traits/operators.

6. **traits** (incl. **`Show`**) → [plan_traits.md](plan_traits.md)
   *(no slice file — retired 2026-08-12; the leaf is the runbook.)*
   The operator-trait tier: `Add` / `Sub` / `Mul` / `Div` / `Ord` / **`Equals`**
   (not `Eq`) / `Concat` (on `String` *and* `List`) / `Convert` / `Pow` / **`Show`**
   (absorbed from the retired `plan_show.md`). **One law:** `+` is `Add` for
   everything; Primitives are **pre-claimed** impls whose bodies call a `Floor.*`
   intrinsic, not a second dispatch path. The real work the leaf understates: the
   coherence key must widen to the operand **arity** (`Op<A,B,R>`); impls-on-scalars
   already resolve because slice 2 made every scalar a `TypeId`. The compiler invents
   no method and adds no leaf.

7. **operators** → [plan_operators.md](plan_operators.md)
   *(no slice file — retired 2026-08-12; the leaf is the runbook.)*
   Operators are **declared in CkLang** — `operator infix + { precedence, trait }
   (…) = trait.add(…)`, the labeled form (**no associativity** — same-precedence
   chains require explicit parens, owner 2026-07-11) — and **nothing about an
   operator lives in Rust**: symbol set, precedence, and trait binding all come from
   `Operators.ck`. The parser is *already* a Pratt
   precedence-climbing engine; this slice extracts its hard-coded tables into
   `Operators.ck` and drives it content-first: **lex → parse operators → parse the
   rest → run**. An undeclared glyph (`^`) is a lex/parse error. The `binop_lower`
   `BinOp`-match arms die; `&&` / `||` are declared operators with an `if` body, so
   they lower like any `if` and `hir::BinOp` is eliminated entirely.

8. **prelude — the world value-types** → [plan_literals.md](plan_literals.md)
   *(no slice file — retired 2026-08-12; the leaf is the runbook.)*
   The `Literal`-claim mechanism (a `newtype` claims its literal by composing the
   `Literal<T>` trait) **plus the `Types.ck` world-types + literal pipeline relocated
   from values's old Step 6**: `Money`, `Color`, `Geo`, `Length`, `Date`… The pattern
   DSL is now **settled in `LiteralDSL.ck`** (the closed character-class set + the
   closed grammar-form set + the capture-typing rule). **The matcher is `LiteralDSL.ck`
   itself, run by a generic bounded evaluator** (owner-adopted redesign 2026-07-19):
   the planned Rust bounded-regular engine is deleted unbuilt; Rust grows ONE generic
   mechanism — the OQ#25 const-eval engine becomes a bounded compile-time evaluator of
   CkLang HIR (`ck_types/src/bounded_eval.rs`: forms + synthetic memory + `while<N>`
   bound + step budget, content-free by R8), and CkLang grows the `match_literal` /
   `capture_shape` matcher in the RouteParser span idiom. Stage 2 (after actors): the
   compiled matcher replaces the interpreter — the self-host seam. This slice lands
   `LiteralDSL.ck` + the evaluator, fills the
   world-type `impl Literal<…>` claims (now that traits + operators exist), lands the
   `LiteralClaims` settle pass, kills the hardcoded `String`/`List` literal→type
   bindings, and collapses the bespoke `Ty::String`/`Ty::EmptyString` variants into
   `Nominal`. **Remaining gate:** the String/List literal retrofit timing (the DSL
   and the `from_literal` foldable-sublanguage rule are now decided — owner,
   2026-07-11).

9. **actors** → [plan_actor.md](plan_actor.md) · [plan_actor_state.md](plan_actor_state.md)
   *(no slice file — retired 2026-08-12; the leaves are the runbook.)*
   The 2026-07-11 deferral is spent: this phase ran and the runtime landed. What
   the leaves still owe is the **messaging surface** — how actors address each
   other (`sender`, a shared protocol page, union/generic message types). Each
   open item is a cell in `tests/capability/`; read the cell, never a prose list.
   An actor is a `uniq` state region + named `fn` slots — the compiler stops
   knowing "actor" as a special shape (delete the keywords, the `SpawnExpr`, the
   `*_facts` name-probes). The scheduler is a tick-driven actor: `Floor.tick`
   (`Clock::tick(handler, ms)`, handler **inlined**, not a function pointer) is the
   one grain — **no cycle, no loop-head**. Includes the **ring-fenced computed
   memory bound** (values §1a, over slice 3's `Alloc.ck` arena) and receives the
   condemned `Supervisor::*` / `Test::*` intrinsics for re-expression as CkLang
   `state`/direct-call.

10. **handles — typed memory views** — **DEFERRED behind the actors phase (owner,
    2026-07-17); designed and ruled, not scheduled** → [plan_handles.md](plan_handles.md)
    `Handle<R>` projection (field access on a typed handle computes the offset
    from the one record-layout law — layouts become checked declarations, never
    prose) and whole-record `Alloc::read<R>`/`write<R>` (the record law expands
    them over the scalar leaves — ruled **Alloc, never Floor**: a multi-field
    store fails the one-instruction test). No `size_of` resurrection (locked
    deletion); strides go through the const-parameter story. Runs after actors
    so it targets only the hand-authored layouts the compiler-computed
    ring-fence leaves behind. The meta-stream wire-format question is reserved
    to the owner at scheduling time.

## Owner-directed intrusion slices (out of sequence)

Slices the owner pulled forward out of the settled sequence above. An intrusion
obeys every law a numbered slice obeys; it is listed here, never renumbered into
the build order, and it must not widen the surface or the floor.

- **let-mut — loop-carried mutable locals** (owner directive, 2026-07-18).
  Motivation: a `while<N>` body cannot carry a mutable local across the
  back-edge, so hot loops keep cursors in scratch `Region` words — disassembly
  of `corpus/primes_actor_garage_bitwise` showed the sieve's count walk spending
  11 of 12 memory ops per iteration on cursor/accumulator bookkeeping (plus the
  region-base stack reloads that exist only to serve it), while the compiler's
  own `while<N>` bound counter rides a loop-head block param in a register.
  The surface is **already law** — `let mut` + `with mut`
  ([docs/syntax.md](docs/syntax.md) §Mutation: one mutation operator, no bare
  `=`, `i with mut i + 1` is the named accumulator/counter idiom) — so the
  slice is pure implementation, **no new surface, no new floor leaf**: parse
  `let mut`; a mutability flag on HIR `Let`; the declared-`mut` check in
  `ck_types` (`with mut` on a non-`mut` local is an error; the full M4
  ownership pass stays its own later slice). **The lowering law (owner ruling,
  2026-07-18): a `let mut` binding is FIXED MEMORY — it carries its
  `(offset, size)` in the frame arena (arena 0), and `with mut` lowers by the
  SAME generic store law actor `state` fields already use** (a Floor-IR
  `Store` through the floor's memory leaves, `state_lower`'s law generalized
  to one target family) — one law, no second mechanism. **Condemned by the
  same ruling:** Cranelift `Variable`/`use_var` machinery in `ck_codegen`
  (a lowering decision living in codegen — codegen chooses nothing) and
  register-SSA/block-param threading of user locals (a foreign binding model;
  the `while<N>` bound counter's block param is compiler-internal plumbing,
  not a law for user bindings). The measured win is the death of the double
  indirection: today's scratch-`Region` cursors pay a region-base stack
  reload before every access — a frame-arena base rides a register with
  fixed slot offsets. Mutation remains a visible store: that is the point
  (copy-vs-mutate cost stays in the source, never an optimizer's choice).
  Close-out owns: the `for-in` body story if scoped out, and re-expressing
  the corpus scratch-cursor loops over the new form.
  **Landed (2026-07-18), by the ruling's law:** `let mut` parses; HIR `Let`
  carries `mutable`; E0746 rejects `with mut` on a non-`mut` binding
  (`tests/types/with_mut_non_mut_local.cktest`); the lowering is the ONE store
  law generalized to both target families (`ck_lower::state_lower` — a
  `FrameAlloc` one-word slot per `let mut` binder, reads `Load` it, `with mut`
  `Store`s it; `MutTarget::{State, Slot}`), with **zero `ck_codegen` changes**
  and no Floor-IR surface growth. A first parallel-session attempt lowered the
  binder as a Cranelift `Variable` (the condemned path) and was discarded; its
  front-end half was salvaged. Gates: `let_mut_local` (exit 7) + `let_mut_loops`
  (exit 42, the four loop-carried shapes) in `RUNTIME_TESTED`.
  **Payoff measured (2026-07-18)** — `corpus/primes_actor_garage_bitwise_v2`,
  the `let mut` re-expression of the bit-packed sieve (old app kept for the
  A/B; formatter unchanged — its in-place mutation crosses fn boundaries, a
  `Region` contract). `objdump` on the count walk: **12 → 6** memory
  instructions per iteration (the five scratch-handle stack reloads are dead,
  `with mut` fuses to one RMW `add mem`); strike walk 10 → 7. Same-core
  5 s races on the i9-14900KS: **E-core: 1569 → 1909 passes (+21.7%)** —
  where raw memory-op count rules, the slot law wins big. **P-core: ~2890 →
  ~2518 (−12.9%)** — Raptor Cove's fast store-forward/memory renaming
  accelerates the OLD code's plain `mov` cursor stores to near-zero latency
  but cannot rename Cranelift's fused RMW stores, so the loop-carried cursor
  chain lengthens. That fusion is Cranelift **instruction selection** (the
  Floor IR emits separate `Load`/`Store`); if the P-core deficit matters, the
  lever is isel, not the lowering law. Gate:
  `primes_actor_garage_bitwise_v2_run` (5 s race, 78,498-validated).
  **REVISED — the register law (owner ruling, 2026-07-18, "option b"),
  SUPERSEDES the store-law implementation above.** The owner reversed the
  storage decision after the P-core measurement: the store law's loop-carried
  RMW `Store` chain cost ~12% on Raptor Cove (it cannot rename Cranelift's fused
  RMW stores), so a scalar `let mut` now lowers as **a REGISTER value threaded
  through Floor-IR block params, never a memory slot.** The ruling, quoted:
  *"A scalar `let mut` local lowers as a REGISTER VALUE threaded through Floor-IR
  block parameters — never a memory slot. This is a TOTAL, unconditional law,
  not an optimization: CkLang has no address-of, no pointers to locals, and no
  reference captures, so a scalar `let mut` provably never escapes; therefore
  'always a threaded register value' is exactly as deterministic and manifest as
  'always a store.'"* The mechanism (`ck_lower::mut_lower`): each in-scope
  mutable local names a current backing local (a read is a `Ref`, a `with mut`
  an SSA rebind), and **every** in-scope mutable local threads through `while<N>`
  / `for` loop heads and `match` merges as a block param — the counter's
  block-param shape generalized to a vector, seeded by the entry jump and
  updated on the back-edge; a value read after a loop rides the head param out
  through the exit (the head dominates it, so no exit param and no `Branch`-arg
  is needed). Threading is **unconditional** for every in-scope local. **Still
  CONDEMNED** (both by this ruling): (1) any *conditional/heuristic* placement —
  same source, different cost by an invisible criterion — and (2) Cranelift
  `Variable`/`declare_var`/`def_var`/`use_var` machinery in `ck_codegen` (the
  threading decision lives in the PASS; codegen stays dumb and emits ordinary
  block params). Actor `state` fields **KEEP the store law** (memory, visible
  stores — `state_lower`): they are the persistent, observable mutable state.
  The `MutTarget::Slot` family, the `mut_slots` map, and the per-`let mut`
  `FrameAlloc` are DELETED. **Landed (2026-07-18), zero `ck_codegen` changes:**
  `let_mut_local` (exit 7), `let_mut_loops` (exit 42 — the four register-threaded
  shapes hold), `primes_actor_garage_bitwise_v2_run` (5 s race). Disassembly of
  `let_mut_loops`'s `accumulate` confirms the cursors ride registers (`add
  rax,rdx` / `add rdx,1` across a bare `jmp` back-edge, no per-iteration
  stack traffic).

- **word-grain count walk — the grain payoff** (owner directive, 2026-07-18).
  A pure-CkLang sibling of the register-law drag racer: zero compiler change,
  no new surface, no new floor leaf. `corpus/primes_actor_garage_bitwise_v3`
  is byte-for-byte `_v2` except the count walk's GRAIN — instead of 499,999
  per-candidate byte-load/bit-test/branch iterations it reads the flag region
  as 7,812 aligned `load::<u64>` words (+ a 4-byte tail as `u8` loads, once
  per pass) and counts each word's set bits with a SWAR popcount written in
  CkLang over leaves the floor already has (`band`/`ushr` + overflow-free
  shift-adds; the `* 0x0101…` trick deliberately avoided so no wrap semantics
  are leaned on). The count needs no walk bookkeeping: candidate 1's
  never-struck bit and the unbitted prime 2 cancel, so
  `count = 500,000 − set_bits`. The strike walk is untouched — striking IS
  the `algorithm=base` contract, and its same-word RMW chains are the
  measured P-core store-forward hazard, so the byte RMW stays. **Measured
  (2026-07-18, same-core 5 s races, i9-14900KS, every pass 78,498-validated):
  P-core 3,622 → 9,848/9,904 passes (×2.72); E-core 2,002 → 4,331 (×2.16).**
  Disassembly attribution: the word loop is `load u64` → `call pop_bits` →
  three adds → back-edge; `pop_bits` is the branchless 20-instruction SWAR
  ladder, leaf for leaf — the compiler added nothing (it even makes a real
  call per word), the entire win is the source's grain choice. The lesson,
  doctrine-shaped: **the grain of a Region walk is a SOURCE decision** — the
  performance the "temporal projection / register window" school buys with
  alias analysis and deferred stores, CkLang buys by writing the word. Found
  en route: `Floor::load::<u32>` is an unsupported Floor IR form in codegen
  (only the corpus-exercised widths lower) — handoff debt #43. Gate:
  `primes_actor_garage_bitwise_v3_run` (5 s race, 78,498-validated,
  freestanding).

- **const-param — impl-generic value parameters + result-type arithmetic
  (OQ#25)** (owner ruling **B**, 2026-07-19: *"solve problems… no extra logic
  in Rust… it's not about the String<x> in particular, it's about types and
  type arithmetic in general"*). Pulled forward to unblock the operators
  slice's String-bounds collision. **Landed (2026-07-19, `fa75f9e`):**
  `impl Concat<String<sa>, String<sb>, String<sa + sb>>` and
  `impl Equals<String<n>>` are real — the generic-arg value-expression
  grammar, the impl-head binder environment, capture/unification at
  method-call resolution (repeated params must agree — E0749), and the
  **const-eval fold engine** (`ck_types/src/const_eval.rs`): `sa + sb`
  desugars through the content-driven OperatorTable, resolves through
  coherence to the ordinary `impl Add<u16,u16,u16>`, and that body's
  `Floor::iadd` leaf is folded by opcode — no glyph, trait name, or type
  name in the engine (arch **r8**, error-level, sed-red-proven). Bounded:
  a computed size past `Size`'s max is **E0748 at the call site**. Computed
  bounds are exact, never bucketed (`plan_values_02` §2 held). The engine is
  the deliberate seed of slice 8's `from_literal` fold. Companion ruling
  (same day, recorded in `plan_values_02` §5): the **≤1-instruction coercion
  law** — identity retypes (word-layout-equal, e.g. `String<6>→String<64>`)
  lower as no-ops; any >1-instruction coercion is permanently stdlib CkLang,
  never compiler machinery. Owner remark, deliberately NOT queued: a future
  "autofit into larger types" resolution step ("make the law tight; maybe
  in a year").

- **`ckc disassemble` — assembly visibility as a compiler verb** (owner
  directive, 2026-07-20). Every historical perf diagnosis in this repo was a
  hand-run `objdump` over the emitted freestanding ELF; this slice makes that
  a `ckc` verb. `ckc disassemble <path> [query]` drives the SAME compile+link
  path `ckc run` uses (minus the container exec), links the static ELF into a
  Drop-cleaned scratch dir, shells out to host `objdump -d`, and prints it —
  with `query`, filtered to the function block(s) whose emitted symbol
  contains it (case-insensitive); a no-match query lists the available
  symbols and exits 1. It only REVEALS what was emitted: no new compilation
  mode, no name→symbol map — headers name the FnId-keyed emitted symbol
  (`ck_entry`, `ck_user_fn_<id>`); Floor IR interleaving reported out (no
  pretty-printer exists; building one would be compiler machinery — a
  candidate future slice). New module `ck_driver/src/disassemble.rs`
  (`pub(crate)`), gated end-to-end by `ckc/tests/disassemble_run.rs` against
  the real binary; zero new deps, zero arch-cap changes. First of the
  owner-directed tooling trio (T1 disassemble · T2 run-debug crash autopsy ·
  T3 checked Alloc doorway).

- **IO — the floor widening, the wayward, File/Net** (owner directive,
  2026-07-19) → [plan_wayward.md](plan_wayward.md) · [plan_file.md](plan_file.md) ·
  [plan_net.md](plan_net.md)
  Real IO landed as pure CkLang over a sanctioned widening of the closed
  syscall floor: **ten new pure 1:1 `PassThrough` leaves** (`read` + the
  socket family — socket/connect/sendto/recvfrom/bind/listen/getsockname/
  setsockopt/accept4), total Rust cost **22 lines, all enumeration** (10
  number rows in the one per-OS table + 10 F2 closed-set strings + 2 owner-
  decision comments) — zero new marshal variants, zero arms; every
  pointer-taking parameter is a one-word `Region`, so the generic rebase and
  the 6-arg trampoline arity hold for all ten. The **wayward** (owner
  coinage) landed as the bounded answer to undetermined-size data: K fixed
  rotating ways over one region, pure offset arithmetic in
  `Wayward.ck`, policy-free, with the owner's purity ruling (a
  wayward-holding actor is UNPURE; purity restored at the send boundary —
  fold into plan_actor at that phase). **All ten leaves runtime-proven** by
  three freestanding stones (`io_file_wayward`, `io_udp_echo`,
  `io_tcp_wayward` — file streaming, first socket, first TCP connection,
  stream-through-wayward composition), landed 2026-07-19 with the wheel_v3
  E0146 parenthesisation fix. Found en route: the record-by-value ABI hole
  (>2-word record passed by value compiles then segfaults — handoff debt
  #50) and the primitive-path `%`/`/` lowering gap (dies with operators B2).
  Next in this line, zero new floor: **HTTP** → [plan_http.md](plan_http.md)
  (the wire law + the typed-route endpoint model) standing on **route
  parsing** → [plan_route_parsing.md](plan_route_parsing.md) (the span-based
  matcher, `RouteParser.ck`).

Functional and superseded work, moved out of the active root but kept:

- [docs/old/plan_lowering_supervisor.md](docs/old/plan_lowering_supervisor.md) —
  Supervisor as a real actor + `Bootstrap.ck` source.
- [docs/old/plan_counter.md](docs/old/plan_counter.md) — actor-to-actor `send`
  (MA3c-3 → MA4); the send/serialize boundary consumes values_02 §4.
- [docs/old/plan_primes.md](docs/old/plan_primes.md) — the sieve ~20× faster.
- [docs/old/plan_snake.md](docs/old/plan_snake.md) — the North-Star corpus
  ladder (the MMO snake server).
- [docs/old/plan_crate_seams.md](docs/old/plan_crate_seams.md) — crate/module
  seam refactor.
- [docs/old/plan_floor_drift.md](docs/old/plan_floor_drift.md) — the
  floor-drift cascade (its locks live canonically in `docs/decisions/`).
- [docs/old/plan_values.md](docs/old/plan_values.md) — superseded by
  `plan_values_02.md`.
- `plan_show.md` — **retired**; the `Show` ladder is absorbed into
  `plan_traits.md` (slice 4). Show is an ordinary declared trait, not a slice of
  its own.
