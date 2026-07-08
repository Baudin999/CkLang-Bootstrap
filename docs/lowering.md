# lowering.md — the Floor-core lowering tier (the missing pass)

**Status:** design note, unbuilt. Canonical for *how high-level CkLang lowers to
primitives*. Sits under the R-cascade (`docs/impl/runtime/README.md`), the FS
cascade (`stdlib.md`), and the corpus ladder (`plan_snake.md`) — all three silently
depend on it. Discipline is the established one: **one new IR form + one lowering
+ one gating fixture per slice**, 4 gates green (fmt / clippy / cargo test / e2e),
ELF re-inspected.

**Scope divider (which doc owns what).** This doc and `stdlib.md` are disjoint by
design, and neither may specify the other's concern:

- **`lowering.md` (this doc) owns *lowering, the Floor IR, and codegen*** — how
  high-level CkLang desugars to primitives, the Floor-core node set, the
  `ck_lower` / `ck_codegen` crate split, closure conversion. Any "recognize this
  shape in codegen → emit that" decision is *here*, never in `stdlib.md`.
- **`stdlib.md` owns *the lego blocks*** — the per-OS syscall table and the CkLang
  stdlib units (`Memory`, `Sys`, `Log`, `Arena`, `Supervisor`, `Mailbox`, `Wire`,
  …): what gets written in CkLang over syscalls, and when each is promoted. It
  states *what the blocks are*, never *how a user construct lowers onto them*.

When a lego block (e.g. `Arena.ck`) can't be written because a construct it uses
(`with`, generics, a payload variant, a closure) doesn't lower yet, that is an
LC-cascade dependency **here** — `stdlib.md` points at it, does not re-specify it.

---

## 1. The exact problem

> **Status update (LC2+LC3+LC4, 2026-07-02):** this section describes the
> problem **as it stood before LC2**. The scalar half is fixed (LC2:
> block-based body, primitive scalar tier, `match` decision trees in the pass,
> `match_expr.rs` deleted), the record half too (LC3:
> `FrameAlloc`/`Load`/`Store`/`Offset` primitives, record construction /
> projection / destructure / `with`-update desugared in the pass, `record.rs`
> deleted, the layout law in `ck_lower::layout`), and the list/String half too
> (LC4: `Alloc`/`StrValue` + byte-copy loops, lists / index-reads / String-`+`
> desugared in the pass, **`concat.rs` deleted**). What remains of the table
> is the **mock-region residue** (`ListMutate`, bare-root mock-initializer
> `List`, mock-region `Index`/`FieldAccess`, the mock-append `Record`, the
> untyped mock `BinaryOp`) plus the LC5 payload tier.

The pipeline is advertised as CST → HIR → **Floor IR** → Cranelift IR → object,
where the docs say *"HIR = how it resolves; Floor IR = how it lowers."* Before
LC2, **the Floor IR was a near-identity rename of the HIR** — its own module
docstring said so:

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
`ck_codegen/src/*.rs` modules** (until LC0 they sat inside `ck_lower` as
`codegen/*.rs`; the split relocated, not fixed, them) (`record`, `list`, `match_expr`, `concat`,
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
is **a `Call` into the CkLang floor** (`Arena::alloc` — REAL on every path since
FS8; the interim `ck_rt_alloc` died with the `ck_rt` crate), not a magic node —
so `stdlib_is_the_interface` holds at the IR level too.

**Data / memory**
- `Const(imm)` — an immediate scalar (folds today's `Lit` for scalars).
- `Load { addr, offset, ty }` — read one value at `addr + offset` (→ FS4 `Memory::load`).
- `Store { addr, offset, ty, value }` — write one value (→ FS4 `Memory::store`).
- `Offset { base, index, stride }` — `base + index*stride` (list element address).

**Compute**
- `ScalarOp { op, ty, a, b }` / `UnOp { op, x }` — arithmetic + comparison (already
  primitive; the `ScalarTy` tag drives int vs float, one node for both, B0).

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

## 4. The slice cascade (LC0–LC10)

Dependency-ordered. Each **retires codegen special-cases** into the lowering pass
and keeps every existing `*_run.rs` green (behavior-identical binaries). This
**replaces** the accrete-in-codegen trajectory (each new construct as a new
`codegen/*.rs` arm) with desugar-in-the-pass.

**Two preconditions gate the whole cascade — without them, writing LC would
*relocate* fakery, not remove it:**

- **LC1 (typed Floor IR).** LC2+ say "layout from the type side-table," but the
  run path *lowered* with `TypeckResults::default()` — **every** run/test/actor call
  site (`compile/mod.rs`, `fn_main.rs`, `test_compile.rs`, `mem.rs`, `user_fns.rs`,
  `mock.rs`) discarded the typecheck's results before lowering (that is why
  `arena_size::UntypedAllocation` exists). A desugaring with no types to read
  falls back to CST-span re-reading — i.e. the exact `MatchArmTags`/`VariantTags`
  sideways-map fakery, moved into the pass. LC1 threads real `TypeckResults` into
  `lower_body` so the later slices can **retire those driver maps for real**
  instead of adding a fourth. ✅ Landed 2026-07-02 — see the row.
- **`data`-constructor typing (front-end / `ck_types`, not this cascade).**
  ✅ **Resolved 2026-07-02** (`ck_types::variant_ctor`): a payload-bearing
  variant in **callee position** synthesizes its constructor
  `Fn(payload…) -> ParentUnion` from the declaration (payload types from the
  TY7 `PayloadTypeTable`; a generic parent's params pinned by the variant
  turbofish `Maybe::Some::<Int>(42)`, unpinned ⇒ E0706 — synthesis-only,
  arguments never pin) and rides the ordinary call checks (E0701/E0702; TY6
  §Out reconciled). Observable: `ckc run tests/corpus/match_payload` now gets
  **past the typecheck** and fails honestly at codegen
  (`unsupported Floor IR form` on the payload `match`) — the remaining blocker
  is LC5 itself, not E0704.

| Slice | Lands | Retires from codegen | Gate |
|---|---|---|---|
| **LC0 · crate split (`ck_codegen`)** ✅ **DONE** *(2026-07-02)* | move `codegen/` out of `ck_lower` into a new `ck_codegen` crate; `ck_lower` keeps the pass + `floor_ir` + `arena*` and loses Cranelift. Draw the line **before** any Floor-core change — pure relocation, no behavior change. Update `EXPECTED_GRAPH` (add `ck_codegen`, drop Cranelift from `ck_lower`) + the R3/R4 LoC caps. | — (relocation; the boundary now *forbids* new special-cases) | ✅ `src/rust/crates/ck_codegen` created: `codegen.rs` → `lib.rs` + the 14 `codegen/*.rs` modules + the F2 goldens (`tests/codegen.rs`) relocated verbatim (visibility/import fixes only); the five `cranelift-*` deps moved with them (`cargo tree -p ck_lower \| grep -i cranelift` → empty); `EXPECTED_GRAPH` gained `("ck_codegen", ["ck_hir","ck_lower","ck_span","ck_types"])` (the moved emitters read HIR ids + scalar `Ty`s directly today — the LC cascade shrinks that) and R3/R4 grew **per-crate ratchets** (`ck_lower` 424/76, `ck_codegen` 694/75); every `*_run.rs` + corpus green (1133 tests, 0 failed; fmt/clippy clean) |
| **LC1 · typed Floor IR on the run path** *(PRECONDITION)* ✅ **DONE** *(2026-07-02)* | threaded the real per-body `TypeckResults` into `ck_lower::lower_body{,_with}` at every run/test/actor/mem site (`compile/mod.rs` actor entry, `fn_main.rs` main + dispatched providers, `test_compile.rs` test bodies, `user_fns.rs` transitive callees, `mem.rs` sizing) — `typecheck_app_closure` returns the project-global `Tables`, new helpers `typecheck::{fn_body_types, slot_body_types}` re-check the exact HIR body each site lowers. New public `ck_types::check_slot_body` types the actor `spawn`-slot body (closes the TY2-actor-extension sliver; also wired into the A1 gate — slot return boundary still unasserted, no lifted slot signature). Enabling sliver: minimal synthesis-only `+` result (`String+String→String`, `Int+Int→Int`; all else `Unknown`, full operator typing = TY4 traits) + `ck_lower::arena` honesty fix (recorded fail-soft `Unknown` counts as untyped, never "known non-String"). **Remaining untyped sliver (honest):** mock op / seed / state-initializer bodies — the A1 pass does not check mock members (`compile/mock.rs` documents it); they still report `UntypedAllocation`. No desugaring — plumbing only, binaries behavior-identical. | the *reason* the driver sideways-maps exist. **None retired yet:** `MemTypes` must stay — an effect-op call (`Memory::load::<T>`) still types `Unknown` (effect-op signatures unlifted), so the side-table cannot answer the turbofish width; `MatchArmTags`/`VariantTags` are nominal interner facts (redundant only as LC2+/LC5 land). | ✅ greeter `--mem` → `calculated 16 bytes bounded [call_stack 16]` + unbounded `stack.call.1 String (bare String content)` — **no `UntypedAllocation`**, and calculated 16 ≥ measured 9; helloWorld unchanged (0 bytes, fully bounded); all `*_run.rs` + corpus green (1136 tests, 0 failed; fmt/clippy clean) |
| **LC2 · Floor-core scalar spine** ✅ **DONE** *(2026-07-02)* | the primitive node set (`Const(imm)` — Int parsed / Str escape-decoded **in the pass**, `IntOp`/`UnOp`, direct `Call`, the CFG: block-based `Body` = params + stmts + one terminator per block, `Branch`/`Jump`/`Return`/`Trap`). The scalar subset re-lowers through it: literals fold to `Const`, typed-scalar operators to `IntOp`, nested blocks flatten, and scalar `match` desugars **in the pass** to a `Branch`/`Jump` decision tree merging through a block param (guards keep fall-through; exhaustive-no-catch-all keeps the trap). The high-level `Match`/`Block` nodes are GONE; a payload `match` is now an honest **pass-level** `LowerError` (LC5). `MatchArmTags` moved into the pass (`ck_lower::MatchArmTags`, built by the driver from the HIR *before* lowering); codegen's CFG walk is mechanical (`emit_cfg_body`: block → Cranelift block, `Branch` → `brif`, `Jump` → `jump`, params → block params). Transitional survivors (retire LC3–LC5): `Record`/`FieldAccess`/`List`/`Index`/`ListMutate` and the String-`+`/untyped `BinaryOp` (the mock sliver still shape-dispatches). | **`match_expr.rs` DELETED** (→ decision tree in the pass); literal span-reading (`read_int`/`read_str_bytes`) retired from codegen; `MatchArmTags` threading deleted from every emit signature | ✅ all ~32 `*_run.rs` + corpus green; `let_int`/`match_bool`/`match_int`/`match_guard`/`match_variant`/`soft_asserts`/greeter/freestanding_* byte-identical; greeter `--mem` unchanged (16 B bounded, bare-String unbounded); `match_payload` now fails in the pass: "lowering failed: unsupported `match` … payload destructuring … (LC5)" (same span, better message); caps: ck_lower 424→560 (grew the desugaring), ck_codegen fn cap 75→66 (ratcheted down) |
| **LC3 · memory primitives + records + `with`** ✅ **DONE** *(2026-07-02)* | the memory primitive tier: `Load { addr, offset, repr }` / `Store { addr, offset, value }` / `Offset { base, index, stride }` (in the vocabulary now; first producer = LC4 lists) **plus the explicit allocation decision** — `FrameAlloc(size)`, the frame-local slot codegen maps 1:1 to a Cranelift stack slot (today's non-escaping record placement; the *arena* form stays an ordinary `Call` to `ck_rt_alloc`, emitted only where codegen already called it — the list/mock tier — so nothing moved into the arena, zero behavior change). Desugared **in the pass** (`lower/record_lower.rs`): `R { f: e }` → `FrameAlloc` bound to a base local + per-field `Store`s; `r.f` → `Load` at the field's offset; record destructure → per-binder `Load` `let`s (`LetBinding::Record` deleted from the IR); **`with`-update** `r with { f: e }` → fresh `FrameAlloc` + word-for-word frame copy + override `Store`s (copy-override — the base is provably untouched). **Layout law moved to `ck_lower::layout`** (`ValueRepr` / `RecordLayout` / `plan_record_fields`): value-shape first (byte-identical to the old `record.rs` `plan_fields` — the untyped mock sliver keeps working), LC1 types only enrich an undecidable local ref. New capability en passant: `let p = R{…}; p.x` / `p with {…}` — record-bound locals track their frame layout through the pass. The `with` **front-end already existed** (parser `WithExpr`, HIR `With`, TY6 `synth_with`) — no front-end half was needed. | **`record.rs` DELETED** (519 LoC; residual mechanical value/memory emit + the transitional list/mock store live in the new thin `value.rs`); the record half of `binding.rs` (destructure emit + `FieldBind`) deleted; layout/width computation retired from codegen everywhere (`mock_state`/`mock_layout`/`list`/`call` now import `ck_lower::layout` — never re-derive) | ✅ `with_update` corpus (snake Rung-1 stone): build → `with`-update past a `String` field → project back + prove non-mutation → **exit 42 freestanding** (8 992 B, `nm -u` empty, no NEEDED); `record_fields` / `variants` / `let_destructure`(`_wide`) / `lists` / greeter (run `stdlib_old` AND test) byte-behavior-identical; greeter `--mem` unchanged (16 B bounded, bare-String unbounded); caps ratcheted ck_codegen 677→652 / fn 73→72, ck_lower 609→549 / fn 73→71 |
| **LC4 · lists + index + String `+`** ✅ **DONE** *(2026-07-02)* | the LC4 primitive tier: `Alloc { size }` (the pass's explicit **arena** allocation — codegen emits it as the one `call ck_rt_alloc(size)` it always emitted, the §4-scheduled interim until FS5-Arena; the pass stamps the allocated value's checked type so `frame_alloc_footprint` counts it exactly as the old high-level nodes), `StrValue { ptr, len }` (the two-word String value from component words), `LetBinding::StrPair` (split a String into `ptr`/`len` scalars), `ValueRepr::Byte`. Desugared **in the pass**: `[a, b, c]` (`lower/list_lower.rs`) → `Alloc(count·stride)` bound to a buffer local + strided `Store`s (record elements store per-field in place; stride = the shared `layout` law); `xs[i]` → `Offset` + `Load`; `xs[0].field` → `Load` at the field's offset; a **String-typed** `+` (`lower/str_lower.rs`; trigger = the LC1 side-table, synthesis-only) → `StrPair` operand splits + `Alloc(len_l+len_r)` + **two CFG byte-copy loops** (`Offset`/`Load(Byte)`/`Store` with a `Branch`/`Jump` back-edge — the IR's first loops; the freestanding-compatible Floor-core copy, **not** a libc `memcpy` import) → `StrValue`. | **`concat.rs` DELETED** (282 LoC — the flagged anti-pattern is dead; `emit_arg` → `value.rs`, the three leaf imports → `leaf.rs`: `ck_rt_alloc`, `memcpy` now *only* the mock `.append` copy-grow, `memcmp` only the assert `String ==`); `list.rs` 429 → 352 (mock-region residue only: region index reads, region record-element projection, `.append`/`.clear`). **Narrowed residue rule** (`floor_ir.rs` docs): `List` survives only as a mock `state {}` initializer's **bare-root** body (the deterministic shape codegen's region init consumes whole), `Index`/`FieldAccess` only over mock-region receivers, `Record` only as a mock `.append` argument, untyped `BinaryOp` only in the unchecked mock sliver. **String `==` stays codegen-transitional deliberately** — it is synthesized inside the `Assert::equal` desugar (codegen's op-id-keyed assert tier), so it does not fall out of the pass naturally; it moves with the assert/test-floor work, not here. | ✅ `lists` (both index asserts + record-element projection pass), `string_eq` (intentional pass **and** fail directions, byte-compare intact), greeter run `Hi, world` + test `greet_uses_the_name ok`; greeter `--mem` **byte-identical** (16 B bounded [call_stack 16], bare-String unbounded, measured 9 — the concat `Alloc` carries the String type); every freestanding binary size unchanged to the byte (with_update 8 992, _main 4 848, _mem 5 072, _write 9 000, _log 9 040); caps: ck_codegen file 652→585 (entry emitters split from `lib.rs`), fn 72 held; ck_lower 549/71 held at measured worst |
| **LC5 · payload variants + payload `match`** *(= the old §9.6 "R2e", now owned here)* ✅ **DONE** *(2026-07-02)* | **Variants ARE records — the repr rule is per-UNION, from the decl:** an all-bare union keeps the immediate one-word tag (P2.3, bit-for-bit); a union with ANY payload variant is a **tagged record** — word 0 tag, then the payload slots, width = tag + max-of-cases (`arenas.md`) — for **every** variant of it (`Maybe::None` gets the frame too, unused slots). Desugared **in the pass** (`lower/payload_lower.rs`) as a **composition of LC3 primitives — no new Floor node, ZERO codegen changes**: construction `Maybe::Some(42)` (typed by the constructor-Fn synthesis) → `FrameAlloc(union size)` + `Store` tag + per-payload `Store`s, yielding the one-word frame base; payload `match` (`lower/match_lower.rs`) → arm test = tag `Load` at offset 0 + `IntOp::Eq` `Branch` (the LC2 tree shape), matched arm binds each subpattern binder with a `Load` at its slot; bare arms of mixed unions load the tag, bare-union arms keep the immediate compare; `when`/wildcard/binder arms compose unchanged. **Nominal threading:** `MatchArmTags` RETIRED into the richer `ck_lower::VariantFacts` (arm span→variant `TypeId`, variant→tag, mixed variant→`Option<VariantLayout>`), built by the driver (`compile/maps.rs::build_variant_facts`) from the interner `data_info` + TY7 `PayloadTypeTable`; actor/test/mock paths thread an empty table (pre-LC5 honest failures preserved). **Honest scope-outs** (real spanned `LowerError`s, never a guessed layout): layouts cover **monomorphic positional payloads of `Int` / `String` / all-bare-variant shape** — a generic parent (LC6), named-payload variant, or nested-payload-union payload marks the whole union inexpressible (`PayloadLayout`); a mixed-union **value may not cross a call boundary** (argument — also covers `Assert::equal`'s word compare), sit in a record field / list element (would alias the frame pointer), or be `==`-compared (`equals_struct` is a later stone) — `PayloadValue`; returning one from a user fn stays blocked at discovery (non-scalar return). **FS6/MetaEvent will need:** the arg/return ABI (copy-in/copy-out or arena placement) + `String` payload flow-through. | folds R2d/R2e into the pass, not a codegen arm — `ck_codegen` untouched (the boundary held: a tagged record needed no new emit) | ✅ `match_payload` (Rung-0 stone, trap.md deleted → `RUNTIME_TESTED`): construct + destructure → **exit 42 freestanding** (4 912 B, `nm -u` empty, no dynamic section); `match_variant` → 42 / `match_guard` → 43 / `variants` byte-behavior-identical (all-bare repr untouched); every other `*_run.rs` + corpus green; 4 new pass goldens (`tests/lowering_payload.rs`: tag-compare + slot-binder-load, tagged-frame ctor, no-facts honesty, inexpressible-layout honesty); caps all HELD (ck_lower 549/71, ck_codegen 585/72 — the desugaring landed in new under-cap files) |
| **LC6 · monomorphization (generics in lowered bodies)** ✅ **DONE** *(2026-07-02)* | **deterministic template stamping** (plan.md §5 — no unification, no metavariables, a generic decl is a CLOSED TEMPLATE): the driver enumerates each `(fn × concrete type-args)` tuple reachable from the entry off the typecheck's recorded manifest instantiations (`TypeckResults::generic_insts`, filled by `synth_generic_call` from the turbofish — THE pin), mints one stamped `FnId` per tuple (`ck_driver::compile::mono`, HIR-arena-order walk so same source → same stamps → same binary), and lowers the template's ONE HIR body per stamp with the type arguments substituted throughout signature + `TypeckResults` (`TypeckResults::substituted` — a pure `Var`-rewrite, no re-check). The pass retargets each call's callee `Ref` to its stamp through the span-keyed `ck_lower::GenericStamps` channel (driver-settles / pass-reads, exactly the `VariantFacts` discipline; `ck_lower ↛ ck_resolve` held, `ck_codegen` untouched — a stamp is an ordinary local fn). Same-instantiation self-calls reuse the stamp (dedup by `(fn, args)`); **cross-instantiation self-recursion is out** — direct = real error, indirect = per-template stamp cap (32), reported never truncated. **Front-end half (the owner's arguments-never-pin lock, plan.md §5, enacted here):** an UNPINNED generic call is a hard **E0706** per parameter — TY3's argument structural-match source REMOVED from `ck_types` (`generic_call.rs` / `instantiate.rs`), **E0707 retired** (one positional source cannot conflict), goldens flipped (`infer_from_args`+`conflicting_bindings` → `args_never_pin`; predicate/`variant_turbofish_pin` fixtures pin explicitly — TY4b discharge now rides `inner::<T>(x)`), the one corpus site fixed (`stdlib_old/Buffer.ck` `Memory::store::<T>`). Scalar-return frame widened for the gate: an **all-bare variant union** return is one tag word (mixed unions stay blocked at discovery — the LC5 ABI scope-out holds). **Honest scope-outs:** stamps are enumerated on the `fn main` run path (entry + discovered callees + `ckc test`-discovered callees); a generic call in an actor / test / mock **entry body** or a cross-module template is a real spanned discovery error, never a polymorphic emission. | — (new capability; plus the TY3 argument-pinning source retired from `ck_types`) | ✅ `generic_id` (new corpus stone, `RUNTIME_TESTED`): `fn pick<T>(x: T) -> T` stamped at **Int** AND a **bare-variant union** (`pick::<Int>(40)` + `match pick::<Suit>(Suit::Spades)` → 2) → **exit 42 freestanding** (5 024 B, no dynamic section, `nm -u` empty); two same-instantiation call sites share ONE stamp (one `ck_user_fn_*` symbol); every existing `*_run.rs` + corpus green, freestanding sizes byte-identical (4 848 / 5 072 / 9 000 / 9 040 / 8 992 / 4 912), greeter `--mem` byte-identical (16 B bounded, bare-String unbounded, measured 9); caps all HELD (ck_lower 549/71, ck_codegen 585/72 — the stamping landed in the driver, the retarget in an under-cap pass file) |
| **LC7 · indirect-call ABI** ✅ **DONE** *(2026-07-02)* | the indirect-call tier, mechanical end to end: `FuncAddr { func }` (Cranelift `func_addr` against an emitted user fn's declared `FuncId` — one pointer word; an unknown fn is an honest error, never a dangling address) + `CallIndirect { fn_ptr, sig, args }` (Cranelift `call_indirect` under the **`IndirectSig`-declared signature** — param/ret word shapes in the `ValueRepr` value law, expanded through codegen's one shared `repr_types` law; a pointer carries no signature at runtime, so the declaration IS the contract) + the **two-word closure value repr** `ValueRepr::Closure` = `(fn_ptr, env_ptr)` (two pointer words, `ck_lower::layout` — the shape LC8's conversion stores a converted lambda as). Emit arms live in the new thin `ck_codegen/src/indirect.rs` (value position = one declared result word; effect position discards); `floor_ir.rs` split its statement tier to `floor_ir/stmt.rs` to stay under the cap. **No user-facing feature; the first pass-side producer landed with FS7a (2026-07-02)** — `Supervisor::dispatch`'s special-form desugar (`lower/supervisor_lower.rs`, driver-armed `SupervisorFacts`; documented in `stdlib.md` §8 FS7a) emits exactly this pair, and LC8's closure conversion follows; the LC7 gate constructs the shape synthetically at the driver level with the public `BodyBuilder` (the F2-golden discipline, extended through the freestanding link into the container). **This is the FS7a behavior-dispatch mechanism:** `Supervisor.ck`'s call-compiled-behavior consumes exactly this pair — the gate's shape (`FrameAlloc` env + `Store` + `FuncAddr` + `CallIndirect(fn_ptr, [env_ptr, x])`) is that call, minus only the CkLang surface. | — (new primitives) | ✅ `ck_driver/tests/call_indirect_run.rs` (synthetic): hoisted `beh(env, x) -> Int { Load(env,0) + x }` called through `CallIndirect(FuncAddr(beh), [env_ptr, 32])` with `10` stored in the caller's env frame → **exit 42 freestanding in the container** (4 936 B, no NEEDED, `nm -u` empty, no libc/`ck_rt` symbols); every existing `*_run.rs` + corpus untouched and green; caps: `ck_lower` file cap ratcheted **DOWN 549 → 539** (the `floor_ir/stmt.rs` split), `ck_codegen` 585/72 + `ck_lower` fn 71 held |
| **LC8 · closure conversion (LAMBDAS)** | HIR `Lambda` node + free-var capture analysis (resolver); HIR → Floor closure conversion (§3): hoist body, `Alloc` env, build `(fn_ptr, env_ptr)`, call via LC7. Wires FS5.1's reserved closure-capture arena factor. | — (new capability) | new `closures` corpus: `let k = 10; let f = (n: Int) => n + k; f(32)` → **exit 42** |
| **LC9 · bounded iteration (`for`) + higher-order list ops** — *loop half PULLED FORWARD into MA1 (plan row 14a) and LANDING there: `while<N>` lowered at MA1.2a (2026-07-03) — LC2 blocks with a back-edge (head(i) param, per-iteration condition re-evaluation, the ENFORCED `i < N` guard whose exceeded path calls the live stdlib's `Bounds::exceeded`, a REAL `Panic::raise(IterationBound::Exceeded, …)`; ZERO new codegen; gates `while_bound` → 42 freestanding + `while_bound_exceeded` → observed 101 crash) plus the plan §4 arena-sizing ×N multiplier (the alloc-factor side-table; condition ×(N+1), nested multiply); `for` landed at MA1.2b (2026-07-03) — literal-endpoint ranges + list-LITERAL iterables (static counts, no runtime guard — bounded by construction; dynamic-length lists = honest `ForIterable` error, the list-length-materialization residue; gate `for_loop` → 42 freestanding). The higher-order list-ops half (`map`/`filter`/`len` as CkLang stdlib) remains THIS row's, behind LC8* | a bounded `for`/loop lowers to a CFG loop (LC2 `Branch`/`Jump` back-edge) over `len` with `Index`; `List::map`/`filter`/`len` become **CkLang stdlib** fns using `for` + `CallIndirect` on the passed closure. | — | `list_ops` corpus: `[1,2,3].filter(...).len()` and `.map(closure)` |
| **LC10 · non-local control — `raise` + `defer` + `trap`** ✅ **DONE** *(2026-07-02; semantics OWNER-LOCKED, `decisions-error-and-type-model.md` §0 — the handler keyword is **`trap`**, the language never shipped `catch`; an untrapped raise CRASHES the actor and that is a VALID outcome provided the supervisor observes it and the meta stream records why)* | **Mechanism chosen (the pass's private implementation choice — the §0 semantics are the contract): an error-return transform over one writable raise cell** (`ck_lower::raise_cell`: tag word + error-name/hint `(ptr,len)` pairs + the raise-site span + a 32-byte payload area; the one new Floor node is `RaiseSlot`, the cell's address). Chosen over a teardown/longjmp convention because it is expressible entirely in existing Floor-core primitives (`Load`/`Store`/`Branch`/`Return`) with no saved-context glue — fully honest with no unwind tables in the freestanding target. `Panic::raise(payload, hint)` stores the pending raise (tag last — the commit) and the raising fn exits through its registered `defer`s with a dummy return; every **sanctioned** call to a (transitively) may-raise fn — a statement, `let` initializer, or block tail; an operand position is an honest `LowerError::RaiseCallPosition` — is followed by a pass-emitted tag check that walks the enclosing scopes newest-first: `defer`s run, each `trap` tag-compares (wildcard matches all; the lexically closest trap wins), a match jumps into the handler (binder bound from the cell: a bare-variant word, or a record copied out under the driver-planned declaration-order frame; handler value merges at the end of the trap's lexical scope — no resumption), no match falls off the frame and the caller's check propagates. **`defer` runs on BOTH exits** (normal tail in reverse registration order + every propagation walk). Driver threads `RaiseFacts` (raise ops by name, the may-raise closure, per-type tag/name/shape) via `lower_body_full`; an inert table lowers bit-identically. **Boundary:** entry wrappers of may-raise programs check the cell at `Return` — freestanding `fn main` writes `error: hint` to stderr + exits 101 (the stderr write **still stands** — FS6 (2026-07-02) landed the CkLang `Meta.ck` emit path over `Sys::openat`/`Sys::write_bytes`, host-readable, but wiring the crash SINK to it is a later slice; until then stderr is the honest freestanding interim); libc `fn main` / actor behaviors upcall `ck_rt_main_crash` / `ck_rt_actor_crash`, and the supervisor emits the new `MetaEvent::ActorCrashed { actor, error, hint, site }` (wire tag 10, appended like 8/9) before `ActorDespawned { Crashed }`, exit 101. **Honest scope-outs** (spanned errors): the three-arg raise cause (FS6), payloads past the cell area / mixed-union payloads (the LC5 frame-pointer residue) / generic payloads, record-shaped union binders, may-raise calls in operand position; test/mock/mem paths keep their pre-LC10 unsupported failures. | the `catch`-handling `StmtKind::Unsupported` in the pass (`trap` + `defer` both lower; explicit `return` remains the one unsupported stmt) | ✅ `defer_runs` → **exit 42 freestanding** (reverse-order proof: `(1 + 20) * 2`); `raise_trap` → **exit 42 freestanding** (a raise past a `defer` — observed to run on the propagation path — into a `trap(e: BoomErr)` that converts it to a value); `raise_crash` → an actor whose behavior raises untrapped **exits 101** with the crash stream asserted (`ActorCrashed { error: "CrashErr::Boom", hint, site }` → `Despawned { Crashed }` → arena events — `raise_crash_run.rs`); all three in `RUNTIME_TESTED`; every prior `*_run.rs` + corpus green, greeter `--mem` unchanged |

After LC0–LC10, **`Rules.ck` lowers** (it is nothing but `map`/`filter` over
closures + `match` + `with`), codegen is a thin Floor-core → Cranelift emitter, and
the CkLang floor (`Arena.ck`, `Supervisor.ck`, `Meta.ck`, `Mailbox.ck`) can be
*written and lowered* — dissolving the FS7/FS8 R2 wall.

> **The bottom is CkLang only where LC ∧ FS8 meet — and at FS5-Arena
> (2026-07-02) they met, on the freestanding path.** LC's `Alloc` now lowers to
> `Call(Arena::alloc)` — the real, lowered CkLang `stdlib/Arena.ck` (a bump
> allocator over `Memory::os_acquire`/`handle_at`/`load`/`store`, OOM a REAL
> LC10 `raise`) — wherever the closure declares it: the pass's
> `lower/alloc_lower.rs` desugars each allocation to a `Load` of the arena
> cell's generic `ExprKind::CellBase { symbol, size }` node (the
> one-word current-arena cell, `ck_lower::arena_cell` — the single-actor
> interim the FS7a supervisor will own per-actor) + the ordinary user-fn call
> + the LC10 post-call raise check, and the freestanding entry wrapper calls
> `Arena::install()` first. **The seam is CLOSED on every path — FS8
> (2026-07-02) deleted the libc half wholesale:** the interim Rust
> `ck_rt_alloc` is gone with the `ck_rt` crate, an UNARMED allocation is an
> honest codegen error, and the arena meta events measure the CkLang arena
> everywhere (the last libc streams live on as the checked-in goldens the
> stream diffs assert against). "The program is CkLang down to the syscall"
> is now true of every binary.

---

## 5. Relationship to the other cascades

- **R-cascade (`docs/impl/runtime/README.md`).** LC2–LC9 *are* the honest form of
  R2/R2d/R3's "control flow + calls + lambdas" — but expressed as
  desugar-into-primitives instead of codegen arms. The old "R2e" (payload
  variants) is **LC5** here; R3's "lambdas (explicit captures in Floor IR)"
  one-liner is fulfilled by LC7+LC8.
- **FS-cascade (`stdlib.md`).** LC is the **unbudgeted predecessor of FS7/FS8**.
  FS4's leaves are LC's lowering target; LC is what lets the CkLang floor FS7/FS8
  must write actually compile. FS8's goal (floor is CkLang, delete `ck_rt`) is
  unchanged — LC removes the wall in front of it, and they meet at `Arena::alloc`.
  In particular **LC10 (`raise`/`defer`/teardown)** is the predecessor for
  `Arena.ck`'s OOM→`raise`, `Supervisor.ck`'s teardown, and FS9's
  mmap-`errno`→`Panic::raise` — which `stdlib.md` §9.4 defers to "FS9" without a
  lowering mechanism; that mechanism is LC10.
- **snake ladder (`plan_snake.md`).** LC sits **under Rung 1**. Rung-1 stones
  (`closures`, `list_ops`, `with_update`, `equals_struct`) are the LC8/LC9/LC3
  gates. Rung 2 (mailbox/scheduler in CkLang) is only writable once LC lands.

## 6. The one-line statement

The compiler has no lowering tier: high-level constructs are hand-emitted in Rust
codegen instead of desugared into a small primitive floor. Fix it by redefining
the Floor IR as a primitive **Floor-core**, moving every desugaring into
HIR → Floor, and lowering lambdas by closure conversion — after which codegen is
mechanical and the CkLang runtime floor can finally be written.
