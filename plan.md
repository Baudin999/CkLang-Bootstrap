# plan.md — the root plan: CkLang runs itself, Rust only compiles

This is the **root planning document**. It owns the goal and the **slice
sequence**, and it dispatches into the per-subject leaf plans (`plan_*.md`).
It is the *only* doc allowed to cite a `plan_*` leaf.

It is not a log. Current implementation state is not recorded here.

## The doc architecture (read once, hold always)

- **`plan.md` is the root.** It names the goal and the ordered slices, and links
  each slice to its leaf. Nothing else links to a leaf.
- **`plan_*.md` are leaves.** Each is the settled ruleset for one subject
  (`plan_values_02`, `plan_literals`, `plan_show`, `plan_actor`). A leaf is
  **never cited by any other doc** — not by `docs/*`, not by another leaf's
  prose except as a declared slice dependency. When the code disagrees with a
  leaf, the **code is wrong**.
- **ist vs soll.** The `plan_*` docs (this file + the leaves) are the
  **future — the target (soll)**. `docs/*` describe **what is currently
  implemented (ist)**. When a plan and a `docs/*` page conflict, the **plan
  wins**: it defines where the code is going. `docs/*` is updated to match only
  as the slice lands.

## The goal (read this twice)

**Rust is involved in exactly one thing: compilation.** Everything that *runs*
is CkLang. There is no Rust runtime, no libc, no `ck_rt` — not for `ckc run`,
**and not for `ckc test`** (a test binary is not a special binary; a divergent
test link path is a divergent path we refuse to carry).

```
what runs                        what compiles
─────────────────────────       ─────────────────────────────
CkLang program                   Rust: ckc (lex → parse → resolve →
CkLang stdlib                          typecheck → HIR → Floor-core →
CkLang runtime floor:                  Cranelift → static ELF)
  Memory, Arena, String,
  Meta, Supervisor, Test,        Cranelift: MECHANICAL emission only —
  Mailbox, Scheduler, Clock        ~1:1 Floor-core primitive → machine op
─────────────────────────       ─────────────────────────────
over the closed set of pure 1:1  The compiler stays dumb and generic;
`intrinsic.<op>` leaves: syscalls, the language expresses itself.
`Memory` ops, the scalar ISA
(+ the one sanctioned tick grain)
```

The floor is the **closed set of pure 1:1 machine emissions** — the raw
syscalls, the `Memory` machine-ops, and the scalar ISA — each named explicitly as
`intrinsic.<op>` and emitted verbatim, plus exactly one sanctioned non-1:1 grain
(the recurring tick — `setInterval`-style, owner-locked). An intrinsic **emits, it never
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

## The slices — the build sequence (soll)

The remaining language work, in order. Each slice is either a settled leaf or an
upcoming one described inline. Later slices depend on earlier ones.

1. **values_02** → [plan_values_02.md](plan_values_02.md)
   The value-type law: a literal self-types; one coercion with two surfaces
   (`let x: T = e` and the coercion turbofish `e::T`, distinct from the
   `e::<…>` specialization surface); the strict `fn` boundary (strict in, strict
   out — no implicit reshape); bounded PODs and the `2^k` bucket; and
   the boundary crossing — **no pointers**, every value is a `(position, length)`
   offset into the actor's fenced region, so a send is **one copy-and-rebase
   rule** with no codec-vs-copy split.

2. **function calls** — *upcoming slice, no leaf yet.*
   The `fn`-boundary / calling-convention half of values_02 made concrete: the
   Cranelift **multi-value ABI** that passes and returns a POD's ordered word
   sequence, strict-in / strict-out. Selection is on shape/width, never on a
   type name.

3. **intrinsics** → [plan_intrinsics.md](plan_intrinsics.md)
   The floor lock moved (owner decision, 2026-07-10): an intrinsic is a **pure
   1:1 machine emission**, named explicitly as `intrinsic.<op>` and confined to
   `Floor.ck`. Adds the **scalar ISA** (arithmetic, comparison, width coercion)
   as floor leaves; deletes the name-keyed registry; audits the current registry
   and condemns every compound "lowering-pass special form" (`Supervisor::
   dispatch`, `Test::*`, the `String`/`Bytes` word-selectors) to re-expression as
   CkLang in its owning slice.

4. **traits** → [plan_traits.md](plan_traits.md)
   The operator-trait tier: `Add` / `Sub` / `Mul` / `Div` / `Ord` / **`Equals`**
   (not `Eq`) / `Concat` (on `String` *and* `List`) / `Convert` / `Pow`. **One
   law:** `+` is `Add` for everything; Primitives are **pre-claimed** impls whose
   bodies call a `Floor.*` intrinsic (`plan_intrinsics.md`), not a second
   dispatch path. The direct-to-instruction vs via-trait line is a **body-origin**
   split, not a dispatch split. The compiler invents no method and adds no leaf.

5. **operators** → [plan_operators.md](plan_operators.md)
   Operators are **declared in CkLang** — `operator infix + { associativity,
   precedence, trait } (…) = trait.add(…)`, the labeled form — and the parser
   becomes a generic precedence-climbing engine fed by the declared set. This is
   the slice where the `binop_lower` `BinOp`-match arms die and `+` / `==` / `++`
   reach machine code only through a resolved trait impl. `&&` / `||` stay
   control-flow desugars — the one carve-out.

6. **prelude — the world value-types** → [plan_literals.md](plan_literals.md)
   The `Literal`-claim mechanism (a `newtype` claims its literal by composing a
   trait — all content in `Types.ck`, a generic engine in Rust) plus the world
   types themselves — `Money`, `Color`, `Geo`, `Length`, `Date`… **Open
   decisions to settle first:** bound `from_literal` to a foldable sublanguage —
   or lower it to a runtime call — but **do not build a general const-interpreter
   (CTFE)**; and **hand-claim the first few world-types before building the
   generic bounded-regex engine** (verify the engine earns itself at that count).

7. **show** → [plan_show.md](plan_show.md)
   `Show::show(x) -> String` as a declared trait, never a compiler formatter.
   Lands once the trait tier (slices 3–5) is in.

8. **actors** → [plan_actor.md](plan_actor.md)
   An actor is a `uniq` state region + named `fn` slots — the compiler stops
   knowing "actor" as a special shape (delete the keywords, the `SpawnExpr`, the
   fact-tables). Includes the **ring-fenced computed memory bound**: the actor's
   region sized by a compile-time bound, consuming values_02 §2's bounded types.

## Deferred / archived (in `docs/old/`)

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
