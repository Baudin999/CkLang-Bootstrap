# Runtime and lowering

How a CkLang program becomes a binary, and what that binary does.

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

---

## SOLL

### The pipeline

```
CST (ck_syntax)        "what we wrote"   — editor view, span-keyed side tables
  │  ck_resolve::lower
owned HIR (ck_hir)     "how it will run" — typed, owned; the SEMANTIC REFERENCE
  │
Floor IR (floor_ir)    desugared; every lowering decision is made HERE
  │
Cranelift IR → object → linked static binary
  │
runs in the `ck` container, emitting the meta stream
```

### The crate boundary is the enforcement mechanism

`ck_lower` is the pass only and carries no Cranelift dependency; `ck_codegen`
takes Floor-core to Cranelift IR to an object. Once a desugaring moves into
`ck_lower`, `ck_codegen` is **structurally incapable** of special-casing it.
— `docs/lowering.md:140-159`

Desugaring lives only at the HIR → Floor step. Floor-core → Cranelift is
mechanical, roughly 1:1, with no per-feature module.

> the compiler must NEVER invent methods or signatures in Rust codegen
> — `docs/lowering.md:93`

The named anti-pattern was a String `+` composed in codegen out of an allocation
and two `memcpy`s.

### The Floor-core primitive set

`Const` · `Load{addr, offset, ty}` · `Store` · `Offset{base, index, stride}` ·
`ScalarOp`/`UnOp` · `Branch`/`Jump` with block params · `Call{func, args}` ·
`FuncAddr` · `CallIndirect` · `Syscall{nr, args}`.

Everything else — records, field reads, lists, indexing, `match`, string
concatenation — desugars into these. — `docs/lowering.md:164-191`

The one startup reservation of a unit's region is a `Call` into the CkLang
floor, not a magic node. It is also the **only** thing `Alloc.ck` is for once
the sizes plan lands (owner ruling, 2026-08-13): every value below it gets a
compiler-computed `(offset, size)`, with no runtime cursor and nothing acquired
while the program runs.

> **IST — bootstrap scaffolding, never design.** The lowering paths that still
> emit `Arena::alloc` calls are the cursor-era mechanism, registered as
> **DET-1**. **Retirement:** TEMPORARIES PLACEMENT — the front of the global
> queue per #49, whose endpoint is `Arena::alloc` with no caller and `Arena.ck`
> deleted whole; the condemned table never grows. See [sizes.md](sizes.md) and
> [plan_determinism.md](../plan_determinism.md).

Every Floor-core node keeps the source span it desugared from, so errors,
panics and asserts still blame real source. — `docs/lowering.md:129-131`

### One semantics, plural lowerings

Lock B4: an actor may be lowered several ways; correctness is a meta-stream
diff, not a chosen implementation. Lock B5: the runtime is two-substrate —
program plus observable meta stream, written to a file over a bind mount.
— `docs/decisions/decisions-backend-locks.md:26-27`

### The `Ring` and the `Wayward`

Both are fixed blocks over one region, cycled and never freed. A `Ring` raises
when full (`RingFull::NoFreeBlock`); a `Wayward` over-writes the oldest way. The
`Wayward` is slot-grain, not byte-grain, and policy-free — it tracks no EOF and
no fullness. Its operations are `current`, `rotate` (compare-and-wrap, never
`%`) and `lookback`. — `Wayward.ck` (source is the record)

A five-word `Wayward` record does not cross a `fn` boundary as one value (a
recorded debt whose old `#50` tag is dangling — it is **not** `questions.md`
#50, the raise cell), so each operation takes a `Region` plus scalar geometry —
at most two words.

**A merge param binds the value's WORDS (owner ruling 2026-08-10):** a block
param is a binding, so it takes exactly the word list a `let` takes — the
register list, not the flattened call ABI: one word for a scalar or a record's
frame base, the `(ptr, len)` pair for a `String`. One law,
`ck_codegen::binding::value_words`, shared by both slot-binding positions:
`Jump` materializes each argument through it and records the per-argument
split; `bind_block_params` reads the split back. Cells: `if_string_result`,
`match_string_arm_result`.

### The entry point

A program's entry is a bare `fn main`; the actor entry is `Bootstrap.ck`'s
`fn main`. Everything else about the old boot sequence was superseded.

### The container

A program runs in the `ck` container, which is where the meta stream is
collected. The shared `ck-test` container serves the gates.

### `let mut` is a register

A scalar `let mut` local lowers as a **register value**, never a memory slot
(owner ruling, 2026-07-18). Actor `state` fields keep the store law.
— `plan.md:363-394`

---

## IST

### Gates

| what | gate |
|---|---|
| the executor and calls end to end | `ck_driver/tests/execution.rs`, `user_fn_call_run.rs` |
| indirect calls (the LC7 `FuncAddr`/`CallIndirect` tier, synthetic) | `ck_driver/tests/call_indirect_run.rs` |
| indirect calls (the `Floor::call_indirect` leaf, on a real program path) | `ck_driver/tests/test_cmd_run.rs` |
| closures | `ck_driver/tests/closure_run.rs` |
| cross-module region read/write | `ck_driver/tests/alloc_rw_cross_module_run.rs` |
| stdout from a freestanding binary | `ck_driver/tests/stdout_run.rs` |
| the object is byte-reproducible | `ck_driver/tests/reproducible_emit.rs` |
| the resident compiler agrees with the batch one | `ck_driver/tests/resident_equivalence.rs`, `serve_equivalence.rs` |
| the corpus runs | `ck_driver/tests/corpus_run.rs`, `runtime_registry/` |
| the module graph is acyclic and matches the manifest | `architecture/main.rs::r1_manifests_match_expected_graph`, `r2_expected_graph_is_acyclic` |

### Cells

The whole of `tests/capability/` is an index of what the back half does: which
value shape lowers in which position. A cell's declared line names the stage the
pipeline stopped at — `typecheck:` (codes), `lower:` (a `ck_lower::LowerError`
variant), `codegen:` (a `ck_codegen::CodegenError` variant), or `runs:` (an exit
code). Failures are matched on the **variant**, never on rendered prose.

---

## Open (owner)

- Whether the higher-order list-ops half of the lowering cascade (`map`,
  `filter`, `len` as CkLang over `for` + `CallIndirect`) is complete. Probe.
- `List` composes `Collection`/`Equals`/`Ord`/`Show`/`Concat` while the
  `list_fn_*` cells are the actual record of which operations reach the binary.
  Read the cells.
- Zero-copy send is deferred (lock B14). The one unbounded edge the locks
  admitted is the scheduler park cycle (lock B10) — and the scheduler kernel it
  referred to has since been deleted, so whether the edge still exists is worth
  a probe. It is not an admitted exception either way: an unbounded edge that
  is still alive is a registered violation under `CLAUDE.md` §1, to be bounded
  or deleted.
