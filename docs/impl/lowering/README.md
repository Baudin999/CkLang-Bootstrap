# Lowering

> **⚠ SUPERSEDED IN PART (post-FS8).** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The pipeline ends at Cranelift → object → linked ELF; the `ck_eval` tree-walker is retired. Read any "the floor library is `ck_rt`", "links against `ck_rt`", `ck_rt_*`-as-live-floor, or "tree-walking interpreter" below as the CkLang floor over raw syscalls / the Cranelift backend. Current model: [runtime.md](../../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../../bootstrap.md).

The `docs/impl/lowering/*` docs describe the **compile pipeline** — the stages that turn a typed HIR into an object file, ready to be linked against the [floor library](../runtime/README.md) and run in the [`ck` container](../runtime/F3-container-scaffold.md). This directory is the **lowering belongs to lowering** half of the user's 2026-05-28 architectural directive. The complementary half — what the floor exposes and how the binary runs — lives in [`../runtime/`](../runtime/README.md).

CkLang has no tree-walker. The compiled binary is the only engine. The HIR's semantics are the formal reference; the lowering is the engine that realizes them.

## The three-pass pipeline

```
typed HIR  →  Floor IR  →  Cranelift IR  →  object file
   ▲              ▲              ▲              ▲
   │              │              │              │
ck_resolve     ck_lower       cranelift     system linker
 (existing)    (this dir)    (vendored)
```

Each arrow is a separate pass with its own contract:

1. **HIR → Floor IR** — desugar everything the floor doesn't have a primitive for. `defer` is wrapped into explicit cleanup blocks at every exit path. Closures get explicit capture lists. `match` expands to a decision tree of tag-and-branch operations. Trait-bounded calls monomorphize to direct calls per concrete type. Range expressions stay as `Range` values (no special-cased loop lowering — uniform with [[project_synthesis_framing]]). The output is "almost floor level": every construct corresponds to one or two Cranelift IR nodes.
2. **Floor IR → Cranelift IR** — straightforward per-node lowering. Floor IR was designed so this pass has nothing clever to do: literals become `iconst`, arithmetic becomes one CPU op + an overflow check (per [trap-on-overflow](../../impl/type-system/type-representation.md#numeric-types-and-literals)), field access becomes an offset load, branches become labels-and-jumps, calls become `call`. The complexity that Cranelift exists to handle (register allocation, ABI, target-specific instruction selection) is handled by Cranelift itself.
3. **Cranelift IR → object file** — Cranelift's native emit. Multi-target falls out of Cranelift (x86_64, aarch64, riscv, s390x, wasm). The host system linker then statically links the object against the CkLang floor — stdlib units (`Supervisor.ck`, `Arena.ck`, …) lowered through this same pipeline, with only raw syscalls native — to produce the freestanding ELF the container runs. (Post-FS8: no `ck_rt` Rust library; Rust is only the compiler.)

## Why no tree-walker (2026-05-28 design correction)

The earlier plan had R1 land a tree-walker (`ck_eval`) and treat the lowering as a follow-on. The user pushed back twice; on the second pass the analysis was clear:

- **The hard things compilation usually defers don't exist here.** No GC (no write barriers, no safepoints, no root tracking). No general subtyping (no upcasts/downcasts in the IR). No HM (no inference erasure). No dynamic dispatch (closed existentials only; trait calls monomorphize). No dynamic memory layout ([bounded collections](../../types.md#collections-carry-a-maximum-size) → static sizes). No reflection. No exceptions weaving through every call (`defer` is desugared in Floor IR; `Panic::raise` uses the system unwinder).
- **What a tree-walker has to maintain at runtime, compiled code doesn't.** Boxed `enum Value` per operation; explicit local binding maps; manual frame stacks; per-frame defer lists; manual unwind walking. Every one of these is duplicating the floor's work at a higher level. The compiled binary has the CPU do it natively.
- **The "reference semantics" argument cuts the other way.** The HIR's semantics — not the engine that walks them — are the reference. R11's [as-if optimizer](../runtime/R10-as-if-optimizer.md) is checked against "the simplest lowering's meta stream," not against a separate interpreter. There is one engine; the optimizer rearranges its output.
- **Bootstrap throwaway tax.** A tree-walker that has to be retired once self-hosting lands is two engines' worth of work. A small backend that *is* the engine has one.

See also [[project_synthesis_framing]] (the lowering test closes most "should we add X?" questions) and the conversation log for the full reasoning.

## The two doc directories

- **`docs/impl/lowering/`** (this directory) — Floor IR design, the HIR → Floor IR pass, the Floor IR → Cranelift pass, target selection, the lowering-side of effect / actor / panic / defer machinery.
- **`docs/impl/runtime/`** — the floor library (`ck_rt`), the container scaffold, the meta-stream wire, actor semantics, supervision, mocked effects, the native leaf, the as-if optimizer. Anything that runs *after* the binary is built.

The split mirrors the user's directive: *"lowering belongs to lowering, running belongs to running."* When in doubt: if the slice produces an object file or transforms an IR, it lives here; if it spawns a process, registers an actor, or emits a `MetaEvent`, it lives in `runtime/`.

## The Floor IR

The intermediate the user requested ("almost floor level") is named **Floor IR** to keep it visually distinct from `HIR` (per [[user_dyslexia]]). It is a typed, owned tree like HIR, but with the language-level constructs that don't lower 1-to-1 already expanded:

| HIR construct | Floor IR form |
|---|---|
| `defer cleanup; ...; expr` | wrapped: `let result = expr; cleanup; result` at every exit path |
| `match e { ... }` | decision tree of tag-load + `cmp` + jump |
| Closure `(x: T) => body` capturing `y` | explicit `Closure { captures: [y], body: (x: T, captures) => ... }` |
| Trait-bounded call `x.show()` where `T: Show` | direct call to the monomorphized `Show_for_T::show(x)` |
| Generic `f::<Int>(...)` | direct call to the monomorphized `f_Int(...)` |
| `for x in range { body }` | Floor IR loop primitive over `range.iter()` — pump `it.next()`, bind each `Some(payload)` to `x`, exit on `None`. Range stays as a value; the loop primitive is a Floor IR construct (CkLang surface has only `for` per [syntax.md](../../syntax.md#loops)). |
| Variant construction `Some(42)` | record construction with the variant's tag set |

Constructs that *already* lower 1-to-1 (literals, arithmetic, comparisons, blocks, `let`, references, `if`, `return`, raw record / variant / field operations) pass through unchanged — Floor IR's representation mirrors HIR for those.

The pass is a single recursive walk over `Body` with a side-table for the lowering's results, mirroring the [`TypeckResults` pattern](../type-system/README.md) that type-check already uses.

## The slice cascade

The cascade is split across **lowering** (this dir) and **runtime** (`../runtime/`). The full table lives in [../runtime/README.md](../runtime/README.md#the-slice-cascade) so there's a single index; the rows that touch lowering point at this directory's spec files.

The two lowering-side foundation slices that ship from here:

| Order | Slice | Spec | What it lands |
|---|---|---|---|
| **F1** ✅ | Floor IR scaffold | [F1-floor-ir-scaffold.md](F1-floor-ir-scaffold.md) | **Landed** ([`00-lowering.md`](00-lowering.md)): the Floor IR types; a stub `HIR → Floor IR` pass; the pass walks a literal-returning function and produces a Floor IR `Body` with the same root |
| **F2** ✅ | Cranelift backend | [F2-cranelift-backend.md](F2-cranelift-backend.md) | **Landed** ([`01-cranelift-emit.md`](01-cranelift-emit.md)): Cranelift dependency (0.132.x, pinned to Rust 1.93); `Floor IR → Cranelift IR` for literal / `+`-`-`-`*` bodies; object emit; the driver static-links it against the `ck_rt` floor library; the resulting binary exits with the program's value |

Every later semantic slice (R2 bindings, R3 calls, R4 unhappy, R5 raise, …) extends both passes: each new HIR construct gets a Floor IR form and a Cranelift lowering. The pattern is established by F1–F2; each later slice is "one new node, one new lowering rule, one new gating fixture."

## How this integrates with `slices.md`

When a lowering slice lands: assign it a global number in [`../slices.md`](../slices.md), move its row to **Done** there, and point at the `F*`/`R*` spec file. The `F*` prefix is this directory's stable identifier; the `R*` prefix is `../runtime/`'s. Neither is a global slice number.
