# lowering.md — the Floor-core lowering tier (the missing pass)

**Status:** design note, unbuilt. Canonical for *how high-level CkLang lowers to
primitives*. Sits under the R-cascade (`docs/impl/runtime/README.md`), the FS
cascade (`stdlib.md`), and the corpus ladder (`snake.md`) — all three silently
depend on it. Discipline is the established one: **one new IR form + one lowering
+ one gating fixture per slice**, 4 gates green (fmt / clippy / cargo test / e2e),
ELF re-inspected.

---

## 1. The exact problem

The pipeline is advertised as CST → HIR → **Floor IR** → Cranelift IR → object,
where the docs say *"HIR = how it resolves; Floor IR = how it lowers."* In
reality **the Floor IR is a near-identity rename of the HIR** — its own module
docstring says so:

> "At F1 the Floor IR is deliberately near-identical to the HIR: the
> `lower_body` walk is an identity projection … The separate IR earns its keep in
> later slices, which add the desugarings the floor has no primitive for
> (defer-wrapping, match decision trees, closure capture, monomorphization) —
> **none of which exist yet.**"

Concretely, the lowest-level nodes `floor_ir.rs` has are still fully semantic:

| Floor IR node | Semantic weight it still carries |
|---|---|
| `Record { fields }` | not lowered to alloc + field stores |
| `FieldAccess { field_name: Symbol }` | projection **by name**, not by computed offset |
| `List { elements }` | not lowered to alloc + strided stores |
| `Index { receiver, index }` | not lowered to `base + i*stride` load |
| `Match { arms: [ArmPattern] }` | not a decision tree — still structural patterns |
| `ListMutate { method: ListMethod }` | a method **name** as an enum |
| `BinaryOp` (String `+`) | not lowered to alloc + copy |

**There is no primitive vocabulary at all** — no `Alloc`, `Load`, `Store`,
`Offset`, `Cmp`, `Branch`, `Jump`, `Call`, `CallIndirect`, `FuncAddr`, `TagOf`.

So where does the real lowering happen? **Scattered across the 14
`ck_lower/src/codegen/*.rs` modules** (`record`, `list`, `match_expr`, `concat`,
`binding`, `mock_state`, …), each bridging one high-level Floor node **straight to
Cranelift**. `concat.rs` documents it plainly: String `+` → `ck_rt_alloc` + two
`memcpy`s, composed *in codegen*. Field-name→offset, list stride, `match`→`brif`,
tag compares — all live in Rust codegen, not in a lowering pass.

### Why this is *the* gap

1. **Lambdas cannot lower — and the design stops at the surface.** `docs/syntax.md`
   §319 fully specifies lambda *syntax*; the parser builds a `LambdaExpr`. But
   there is **no HIR `Lambda` node, no Floor node, and no capture/representation
   design.** Closure conversion (`lambda → env-record of captures + a hoisted
   top-level fn + indirect call`) is a *desugaring into primitives* — and neither
   the pass nor the primitives (`Alloc`, `FuncAddr`, `CallIndirect`) exist. The
   design is missing precisely because the layer that would express it is missing.
2. **The FS7/FS8 "R2 wall."** `stdlib.md` §9.5: *"the floor-in-CkLang tail is not
   'just port and lower' — it sits behind an explicit R2 (+`with`/generics/`Panic`)
   predecessor block."* `Supervisor.ck` / `Arena.ck` / `Meta.ck` / `Mailbox.ck`
   use records, `match`, `with`, closures, generics — none of which lower through
   primitives, so the CkLang floor those slices must write **cannot compile**.
3. **It is `stdlib_is_the_interface` at IR scale.** The rule "the compiler must
   NEVER invent methods/signatures in Rust codegen (`concat.rs` `+` = anti-pattern)"
   is not one bad module — it is the current *architecture*. Every high-level
   construct is effectively invented in Rust codegen.

The design goal is *"writes modern, runs 1960s"* — every feature chosen because it
**lowers simply**. But there is currently **no layer where that lowering is
expressed**; it happens invisibly inside Cranelift emission, one special-case at
a time.

### What is NOT the problem (and what FS8 already did right)

FS4 already introduced genuine **leaf primitives as CkLang stdlib functions** —
`Memory::load` / `store` / `handle_at` / `size_of` (single Cranelift ops) and
`Sys::write` / `mmap` (syscalls). That is the floor's ISA, and it is correct: the
floor is CkLang over syscalls (the FS-cascade goal). **The gap is not the leaves —
it is that nothing lowers *to* them.** Codegen jumps from a high-level Floor node
to Cranelift directly, occasionally calling a leaf. This doc adds the pass that
lowers high-level constructs down onto the FS4 leaves.

---

## 2. The target architecture

**Redefine the Floor IR to be a low, primitive tier ("Floor-core"), and make
HIR → Floor the desugaring pass.** No fourth IR: the current high-level Floor
nodes (`Record`, `List`, `Match{arms}`, `FieldAccess`, `Index`, `ListMutate`,
String-`+`) are **removed** and replaced by desugarings into primitives during
HIR → Floor. Codegen (Cranelift emit) then reads **only** Floor-core and becomes a
thin, mechanical translation — no per-feature module.

```
CST → HIR → Floor-core (primitives, desugared here) → Cranelift → object
                 ▲                                        ▲
        desugaring lives HERE                  mechanical emit ONLY
        (was scattered in codegen)             (~1:1 primitive → Cranelift op)
```

**Invariants carried over:** the PROJECTION INVARIANT (every Floor-core node keeps
the source span it desugared from — errors/panics/asserts still blame real
source), the per-node type side-table, and the immutable-after-lowering arena.

### The crate boundary (`ck_lower` vs `ck_codegen`)

Today `ck_lower` does two jobs — the HIR → Floor **pass** (`floor_ir.rs`,
`lower.rs`, `arena*`) *and* Cranelift **codegen** (the 14 `codegen/*.rs` modules).
That is the tangle: "lowering belongs to lowering, running belongs to running"
([[feedback_split_by_responsibility]]) is violated inside one crate. Split it:

- **`ck_lower`** — the pass only: the Floor-core IR + HIR → Floor desugaring +
  arena sizing. Deps stay `ck_span` / `ck_hir` / `ck_types`. **No Cranelift.**
  (The pass is *already* Cranelift-free — `lower.rs` imports none — so this is
  almost entirely a relocation of `codegen/`, not a rewrite.)
- **`ck_codegen`** (new crate) — Floor-core → Cranelift IR → object. Deps:
  `ck_lower` (reads `Body` + side-tables), `ck_span`, and the five `cranelift-*`
  registry crates (which leave `ck_lower` entirely). `ck_driver` then depends on
  both.

**Why the boundary is the enforcement, not just tidiness.** A separate crate
*cannot* reach into the lowering pass's internals or re-derive layout/offset/tag
semantics — it can only consume Floor-core's public nodes. So once a desugaring
moves into `ck_lower`, `ck_codegen` is *structurally incapable* of special-casing
it. The R1 architecture test (`EXPECTED_GRAPH`) gains
`("ck_codegen", &["ck_lower", "ck_span"])` and drops Cranelift from `ck_lower`'s
row; the LoC-cap ratchets (R3/R4) split across the two crates. The tangle becomes
a machine-verifiable contract — the CLAUDE.md quality-gate stance applied to the
IR itself. Draw this line **first** (LC0), while codegen is still fat: every
later LC slice is then a visible cross-crate move of weight `ck_codegen → ck_lower`,
and you watch `ck_codegen` shrink toward a thin emitter.

### The primitive set

Small, honest, and aligned with the FS4 leaves + Cranelift's own ops. Allocation
is **a `Call` into the CkLang floor** (`Arena::alloc`; interim `ck_rt_alloc`), not
a magic node — so `stdlib_is_the_interface` holds at the IR level too.

**Data / memory**
- `Const(imm)` — an immediate scalar (folds today's `Lit` for scalars).
- `Load { addr, offset, ty }` — read one value at `addr + offset` (→ FS4 `Memory::load`).
- `Store { addr, offset, ty, value }` — write one value (→ FS4 `Memory::store`).
- `Offset { base, index, stride }` — `base + index*stride` (list element address).

**Compute**
- `IntOp { op, a, b }` / `UnOp { op, x }` — arithmetic + comparison (already primitive).

**Control (a small CFG)**
- `Branch { cond, then_blk, else_blk }`, `Jump { blk, args }`, block params — the
  target `match` decision trees and `for` loops lower into (→ Cranelift blocks + `brif`).

**Calls**
- `Call { func: FnId, args }` — direct call to a known fn (user / provider / floor leaf).
- `FuncAddr { func: FnId }` — materialize a function pointer.
- `CallIndirect { fn_ptr, sig, args }` — call through a pointer (the closure primitive).
- `Syscall { nr, args }` — the FS raw-syscall leaf (or a `Call` to `ck_syscall`).

Everything else desugars into these: a record is `Alloc`+`Store`s; a field read is
a `Load`; a list is `Alloc`+strided `Store`s; an index is `Offset`+`Load`; a
`match` is a `Branch`/`Jump` tree over tag/`Const` compares; String `+` is
`Alloc`+copy; a lambda is closure-converted (below).

---

## 3. Closure conversion (the lambda lowering)

A lambda `(x: T) => body` that captures free variables `{a, b}` lowers to:

1. **Hoist** the body to a fresh top-level fn `λ_k(env: *Env, x: T) -> R`, where
   references to `a`/`b` become `Load`s from `env` at their capture offsets.
2. **At the lambda site:** `Alloc` an `Env` record `{ a, b }` (arena-allocated —
   this is the closure-capture arena factor FS5.1 already reserved), `Store` each
   capture, and produce the **closure value = a two-word `(fn_ptr, env_ptr)`**
   where `fn_ptr = FuncAddr(λ_k)`.
3. **At a call site** `f(args)`: `CallIndirect(Load fn_ptr, [Load env_ptr, ...args])`.

**Capture semantics:** captures are **by value and `imm`** — consistent with the
no-shared-mutable / send-is-serialize model ([[project_send_is_serialize]],
[[project_memory_model]]). A closure is a plain two-word value: it may be stored,
passed, and (being `imm`) sent. The `Env` lives in the actor arena and is reclaimed
wholesale with it. This is the design that `docs/syntax.md` §319 (surface) and
`R3-calls-recursion.md` ("explicit captures in Floor IR") gesture at but never
specify — it belongs here.

The resolver gains an **HIR `Lambda` node** carrying the computed free-var capture
list (the resolver already tracks scopes, so free-var analysis is a walk); HIR →
Floor performs the conversion above.

---

## 4. The slice cascade (LC0–LC7)

Dependency-ordered. Each **retires codegen special-cases** into the lowering pass
and keeps every existing `*_run.rs` green (behavior-identical binaries). This
**replaces** the accrete-in-codegen trajectory (each new construct as a new
`codegen/*.rs` arm) with desugar-in-the-pass.

| Slice | Lands | Retires from codegen | Gate |
|---|---|---|---|
| **LC0 · crate split (`ck_codegen`)** | move `codegen/` out of `ck_lower` into a new `ck_codegen` crate; `ck_lower` keeps the pass + `floor_ir` + `arena*` and loses Cranelift. Draw the line **before** any Floor-core change — pure relocation, no behavior change. Update `EXPECTED_GRAPH` (add `ck_codegen`, drop Cranelift from `ck_lower`) + the R3/R4 LoC caps. | — (relocation; the boundary now *forbids* new special-cases) | **every** `*_run.rs` + `corpus`/`conformance` green; `cargo tree` shows no `cranelift-*` under `ck_lower` |
| **LC1 · Floor-core scalar spine** | the primitive node set (`Const`, `IntOp`/`UnOp`, direct `Call`, the CFG: `Branch`/`Jump`/block-params). Re-lower the **scalar subset** through it: `let`, int arithmetic, scalar `match` (→ decision tree), string-literal `(ptr,len)`, user-fn call. | `match_expr.rs` → decision tree in the pass | `let_int`, `match_bool`, `match_int`, `user_fn_call`, `soft_asserts` stay green |
| **LC2 · memory primitives + records** | `Load`/`Store`/`Offset`; `Alloc` = `Call(arena_alloc, size)`. Desugar `Record` → `Alloc` + per-field `Store`; `FieldAccess` → `Load` at offset; record destructure (`let P {x,y}=..`) → `Load`s. Layout (offset/width) computed in the pass from the type side-table. | `record.rs`, the record half of `binding.rs` | `record_fields`, `variants`, `let_destructure`, `let_destructure_wide` |
| **LC3 · lists + index + String `+`** | `List` → `Alloc(count*stride)` + strided `Store`; `Index` → `Offset`+`Load`; String `+` → `Alloc(l+r)` + two copies over `Memory` (or a `Call` to a CkLang `String::concat`). | `list.rs`, **`concat.rs` (the flagged anti-pattern dies)** | `lists`, `string_eq`, `greeter` (`Hi, world`) |
| **LC4 · payload variants + payload `match`** | payload-variant layout (`tag` + payload frame) via LC2 memory ops; `match` payload destructure → `Load`s of the matched variant's payload (the R2d work, now expressed in primitives). | folds R2d into the pass, not a new codegen arm | `match_variant`, `match_guard` |
| **LC5 · indirect-call ABI** | `FuncAddr` + `CallIndirect` primitives + the closure two-word value repr. No user feature — synthetic gate only. | — | a hoisted fn called via `CallIndirect` returns the expected value |
| **LC6 · closure conversion (LAMBDAS)** | HIR `Lambda` node + free-var capture analysis (resolver); HIR → Floor closure conversion (§3): hoist body, `Alloc` env, build `(fn_ptr, env_ptr)`, call via LC5. Wires FS5.1's reserved closure-capture arena factor. | — (new capability) | new `closures` corpus: `let k = 10; let f = (n: Int) => n + k; f(32)` → **exit 42** |
| **LC7 · bounded iteration (`for`) + higher-order list ops** | a bounded `for`/loop lowers to a CFG loop (LC1 `Branch`/`Jump` back-edge) over `len` with `Index`; `List::map`/`filter`/`len` become **CkLang stdlib** fns using `for` + `CallIndirect` on the passed closure. | — | `list_ops` corpus: `[1,2,3].filter(...).len()` and `.map(closure)` |

After LC0–LC7, **`Rules.ck` lowers** (it is nothing but `map`/`filter` over
closures + `match` + `with`), codegen is a thin Floor-core → Cranelift emitter, and
the CkLang floor (`Arena.ck`, `Supervisor.ck`, `Meta.ck`, `Mailbox.ck`) can be
*written and lowered* — dissolving the FS7/FS8 R2 wall.

> `with`-update (`p with { … }`) desugars in LC2's regime (copy the record frame,
> `Store` the overridden fields) — schedule it as an LC2 rider or a thin LC2.5;
> it needs no new primitive.

---

## 5. Relationship to the other cascades

- **R-cascade (`docs/impl/runtime/README.md`).** LC1–LC7 *are* the honest form of
  R2/R2d/R3's "control flow + calls + lambdas" — but expressed as
  desugar-into-primitives instead of codegen arms. R3's "lambdas (explicit
  captures in Floor IR)" one-liner is fulfilled by LC5+LC6.
- **FS-cascade (`stdlib.md`).** LC is the **unbudgeted predecessor of FS7/FS8**.
  FS4's leaves are LC's lowering target; LC is what lets the CkLang floor FS7/FS8
  must write actually compile. FS8's goal (floor is CkLang, delete `ck_rt`) is
  unchanged — LC removes the wall in front of it.
- **snake ladder (`snake.md`).** LC sits **under Rung 1**. Rung-1 stones
  (`closures`, `list_ops`, `with_update`, `equals_struct`) are the LC6/LC7/LC2
  gates. Rung 2 (mailbox/scheduler in CkLang) is only writable once LC lands.

## 6. The one-line statement

The compiler has no lowering tier: high-level constructs are hand-emitted in Rust
codegen instead of desugared into a small primitive floor. Fix it by redefining
the Floor IR as a primitive **Floor-core**, moving every desugaring into
HIR → Floor, and lowering lambdas by closure conversion — after which codegen is
mechanical and the CkLang runtime floor can finally be written.
