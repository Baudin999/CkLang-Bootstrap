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
over exactly the raw OS          The compiler stays dumb and generic;
syscalls + `Memory` machine-ops   the language expresses itself.
(+ the one sanctioned cycle grain)
```

The floor is the raw syscalls and the `Memory` machine-ops, plus exactly one
sanctioned non-syscall grain (the scheduler cycle's back-edge, owner-locked).
Nothing else is ever an intrinsic. When something is missing, the answer is
**write CkLang**, never grow the compiler.

## The slices — the build sequence (soll)

The remaining language work, in order. Each slice is either a settled leaf or an
upcoming one described inline. Later slices depend on earlier ones.

1. **values_02** → [plan_values_02.md](plan_values_02.md)
   The value-type law: a literal self-types; one coercion with two surfaces
   (`let x: T = e` and `e::<T>`); the strict `fn` boundary (strict in, strict
   out — no implicit reshape); bounded PODs and the `16^k` (`2^k`?) bucket; and
   the boundary crossing — **no pointers**, every value is a `(position, length)`
   offset into the actor's fenced region, so a send is **one copy-and-rebase
   rule** with no codec-vs-copy split.

2. **function calls** — *upcoming slice, no leaf yet.*
   The `fn`-boundary / calling-convention half of values_02 made concrete: the
   Cranelift **multi-value ABI** that passes and returns a POD's ordered word
   sequence, strict-in / strict-out. Selection is on shape/width, never on a
   type name.

3. **traits** — *upcoming slice, no leaf yet.*
   The operator-trait tier the value law leans on: `Add` / `Ord` / `Equals`
   (the real behavior trait is **`Equals`**, not `Eq`), plus `Convert`, `++`,
   and `pow`. This draws the crisp line between the **direct-to-instruction**
   tier (the closed `Primitive` set, `plan_values_02` §4b) and the
   **via-declared-trait** tier (user / POD `newtype`s). The compiler invents no
   method and adds no leaf.

4. **prelude — the world value-types** → [plan_literals.md](plan_literals.md)
   The `Literal`-claim mechanism (a `newtype` claims its literal by composing a
   trait — all content in `Preamble`, a generic engine in Rust) plus the world
   types themselves — `Money`, `Color`, `Geo`, `Length`, `Date`… **Open
   decisions to settle first:** bound `from_literal` to a foldable sublanguage —
   or lower it to a runtime call — but **do not build a general const-interpreter
   (CTFE)**; and **hand-claim the first few world-types before building the
   generic bounded-regex engine** (verify the engine earns itself at that count).

5. **show** → [plan_show.md](plan_show.md)
   `Show::show(x) -> String` as a declared trait, never a compiler formatter.
   Lands once the trait tier (slice 3) is in.

6. **actors** → [plan_actor.md](plan_actor.md)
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
