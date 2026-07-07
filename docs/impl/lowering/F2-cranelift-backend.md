# F2 — Cranelift backend scaffold

> **⚠ SUPERSEDED IN PART (post-FS8).** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The pipeline ends at Cranelift → object → linked ELF; the `ck_eval` tree-walker is retired. Read any "the floor library is `ck_rt`", "links against `ck_rt`", `ck_rt_*`-as-live-floor, or "tree-walking interpreter" below as the CkLang floor over raw syscalls / the Cranelift backend. Current model: [runtime.md](../../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../../bootstrap.md).

| | |
|---|---|
| **Phase** | Foundation — lowering pipeline |
| **Order** | 2 |
| **Status** | ✅ landed |
| **Depends on** | [F1 — Floor IR scaffold](F1-floor-ir-scaffold.md) |
| **Front-end prerequisite** | F1 produces Floor IR for literal-returning function bodies |
| **Landed-mechanics doc** | [`01-cranelift-emit.md`](01-cranelift-emit.md) |

The second lowering slice: take the Floor IR from F1 and produce a real binary via Cranelift. After F2, `ck` can compile a `.ck` file to a native executable; running it (F3's job) is the next slice. Part of the [lowering pipeline](README.md).

## Goal

1. **Cranelift dependency.** `ck_lower` adds the `cranelift-codegen`, `cranelift-frontend`, `cranelift-module`, `cranelift-object` crates. Pinned versions; the Bytecode Alliance ships these together.
2. **The Floor IR → Cranelift IR pass.** A second pass in `ck_lower` walks the Floor IR `Body` and emits Cranelift IR via `FunctionBuilder`. For F2 the frame is intentionally trivial: a literal-returning function maps to a `FunctionBuilder` that emits one `iconst` and one `return`. A `BinaryOp::Add` over two `Lit::Int` operands emits `iconst`, `iconst`, `iadd`, `return`. The overflow-trap discipline ([type-representation.md](../type-system/type-representation.md#numeric-types-and-literals)) is *not yet* wired here — F2 leaves overflow as silent CPU behavior; trap-on-overflow lands with the unhappy-path slice (R5 in the runtime cascade).
3. **Object file emit.** Cranelift's `ObjectModule` produces a `.o` file for the host target. F2 targets the host architecture only (x86_64-linux for development); multi-target support falls out of Cranelift but the `ckc` driver doesn't take a `--target` flag yet.
4. **The stub floor library.** `ck_rt` is built as a static library (`crate-type = ["staticlib"]` for this build). At F2 the library is essentially empty — it exposes `_start` (or `main`, depending on entry shape) that calls into the compiled function and returns its result as the process exit code. The library exists so the linker has something to link against; real floor content (supervisor, arenas, mailboxes, meta emit) arrives with F3/F4/R1.
5. **The linker invocation.** `ck` invokes the host system linker (`cc -nostartfiles` on Linux, or directly `ld`) with the `.o` from Cranelift and the `ck_rt` static lib to produce a binary at a temp path. The binary path is returned to the driver; F3 takes it from there.

## Gating fixture

`literal_binary.cktest` — `fn main() -> Int { 42 }` lowers, emits an object file, links against the stub floor, produces a binary; the test runs the binary *outside the container* (host process invocation) and asserts the exit code is `42`. This is the only fixture in the lowering cascade that doesn't go through the container — F2 doesn't depend on container infrastructure (which is F3) and stays runnable on its own.

A second fixture, `arith_binary.cktest`, exercises `fn main() -> Int { 2 + 3 + 4 }` lowering to `iconst` / `iadd` chains; the binary exits `9`.

Goldens under `tests/lowering/`, alongside F1's.

## Scope

- **In:** Cranelift dependency added to `ck_lower`; the Floor IR → Cranelift IR pass for the F1 frame (Lit, BinaryOp, UnaryOp arithmetic over `Int`); object emit; stub `ck_rt` static lib with a trivial entry point; linker invocation; binary path returned to the driver; the two gating fixtures.
- **Out:** the container scaffold — F3 owns running the binary; F2 runs it host-side as a sanity check, no more.
- **Out:** real floor content — supervisor, arenas, mailbox, meta emit all land in F4/R1+.
- **Out:** overflow trapping — silent wrap at F2, real trap lands with R5.
- **Out:** any cross-function call lowering, control flow, locals — those grow in R3+.

## Blocked on

Nothing on the design. Cranelift is a stable dependency. The lowering pass for the F1 frame is a one-to-one mapping with no design surface.

## Locked stance

- **Cranelift is the codegen target** (user lock, 2026-05-28). Multi-target (x86_64 / aarch64 / riscv / wasm) falls out of Cranelift; the `ckc` driver wires one target at a time, host-first.
- **The floor is CkLang, not Rust** (post-FS8 correction). F2 shipped a stub Rust `ck_rt` staticlib as a scaffold, but that library was **deleted at FS8**: the real floor is CkLang stdlib units (supervisor, arenas, meta emit) lowered through this same pipeline to the freestanding ELF, with **only raw syscalls native**. Rust is only the compiler; nothing Rust survives into the binary. The R1+ shape is *more* CkLang, not a growing Rust library.
- **No `--target` flag yet.** The driver hardcodes the host target. Cross-compilation is a follow-up once F4+ lands real meta-stream consumers (the host has to know how to deserialize what the target binary emits).
- **Object format follows the host.** ELF on Linux, Mach-O on macOS, COFF on Windows — Cranelift handles all three. The host system linker assembles the final binary; no custom linker.

## Resolved at landing

- **Entry point shape** — *the lowering emits a real `main`* (option two: defer to the platform C runtime). The Cranelift backend emits `main` (C ABI, returns `i32`); it computes the program's `Int` result and tail-calls the floor's `ck_rt_exit_code` export, which returns it as the process exit status. At F2 the emitted `main` imported `ck_rt_exit_code` from the stub `libck_rt.a`, but `main` lives on the compiled side. (Post-FS8: that Rust helper is gone — the exit-code path lowers from CkLang over raw syscalls like the rest of the floor; Rust is only the compiler.) This avoided a hard blocker for the alternative (ck_rt owning a `#[no_mangle] main`): the `lib` artifact is linked in-process by `ck_driver` / `ck_cktest`, whose test harnesses define their own `main`, so a floor-owned `main` symbol would collide at link time. The uniquely-named helper sidesteps the clash. As a bonus it keeps the FFI out of Rust entirely — the only `unsafe` is the export attribute on `ck_rt_exit_code` (see [`01-cranelift-emit.md`](01-cranelift-emit.md)). Later slices grow this helper from "translate the result" into "boot the supervisor, spawn `Main`, run to completion."
- **Cranelift version** — pinned to the **0.132.0** line, not 0.133+. The 0.133 release raised its MSRV to Rust 1.94 (via `cranelift-assembler-x64` / `wasmtime-internal-core`), but the workspace is pinned to **1.93** in [`rust-toolchain.toml`](../../../src/rust/rust-toolchain.toml). 0.132.0 is the latest line that builds on 1.93. Cranelift stays *the* codegen target; only the patch line tracks the toolchain pin. Revisit when the workspace moves to 1.94+.

## Still open (deferred)

- **Per-function caching.** A function's Cranelift output is deterministic from its Floor IR + the target. Worth a content-addressed cache so unchanged functions don't re-emit. Skipped for F2; revisit when build times start to matter.
