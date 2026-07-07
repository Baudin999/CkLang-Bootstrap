# 01 — Cranelift emit: landed mechanics

> **⚠ SUPERSEDED IN PART (post-FS8).** Written in the `ck_rt` era. `ck_rt` (the Rust runtime library) was **deleted at FS8**: there is **zero Rust in the binary** — the floor is CkLang stdlib units (`Supervisor.ck`, `Meta.ck`, `Arena.ck`, …) lowered to a freestanding Alpine ELF, and **Rust is only the compiler**. The pipeline ends at Cranelift → object → linked ELF; the `ck_eval` tree-walker is retired. Read any "the floor library is `ck_rt`", "links against `ck_rt`", `ck_rt_*`-as-live-floor, or "tree-walking interpreter" below as the CkLang floor over raw syscalls / the Cranelift backend. Current model: [runtime.md](../../runtime.md) §"Bootstrap reality vs. destination" and [bootstrap.md](../../bootstrap.md).

What the **Floor IR → Cranelift IR → object → binary** backend actually is in the
Rust bootstrap, updated as each codegen slice lands. The design rationale lives in
[README.md](README.md) and [F2-cranelift-backend.md](F2-cranelift-backend.md);
this file records the shipped shape. The sibling [00-lowering.md](00-lowering.md)
records the `HIR → Floor IR` side (F1).

## F2 — Cranelift backend scaffold (landed)

F2 takes the Floor IR from F1 and produces a real, runnable native binary. The
chain is one coupled vertical — *Floor IR becomes a host binary* — split across
three crates by the 2026-05-28 "lowering belongs to lowering, running belongs to
running" directive.

### The Cranelift dependency (`ck_codegen`)

`ck_codegen` (the backend crate the LC0 split moved this pass into — F2 landed it
inside `ck_lower`) carries `cranelift-codegen`, `cranelift-frontend`, `cranelift-module`,
`cranelift-object`, and `cranelift-native`, all pinned to **`=0.132.0`**. The
Bytecode Alliance ships these together at one version. The pin is to the 0.132
line *deliberately*: 0.133+ raised its MSRV to Rust 1.94 (through
`cranelift-assembler-x64` / `wasmtime-internal-core`), but the workspace is pinned
to **1.93** in [`rust-toolchain.toml`](../../../src/rust/rust-toolchain.toml).
0.132.0 is the latest line that builds on 1.93. These are registry crates, so they
do **not** appear in the architecture test's `EXPECTED_GRAPH` (which tracks only
`path = ` workspace deps). `ck_codegen` keeps `#![forbid(unsafe_code)]` — Cranelift
needs no `unsafe` from us — and `ck_lower` (the pass) carries no Cranelift at all
(`cargo tree -p ck_lower` is the LC0 observable).

### The emit pass (`crates/ck_codegen/src/lib.rs`)

`emit_object(body: &floor_ir::Body, src: &str) -> Result<Vec<u8>, CodegenError>`
walks the Floor IR `Body` and returns native object bytes:

- It builds the host ISA via `cranelift_native::builder()` (no optimization —
  the F1 frame has nothing to optimize — and `is_pic = true` so the default `cc`
  link works), wraps it in a `cranelift-object` `ObjectModule`, and emits one
  function: the process **`main`** (C ABI, returns `i32`).
- `main`'s body is a single Cranelift block. A recursive `emit_value` walk lowers
  the body's root expression: an `Int` literal → `iconst.i64`; `BinOp::Add` /
  `Sub` / `Mul` over `Int` → `iadd` / `isub` / `imul`; prefix `-` → `ineg`; the
  root `Block` (no statements yet, just a trailing value) passes through to its
  tail. Anything else is a spanned `CodegenError::Unsupported`.
- **No overflow trap** — silent CPU wrap at F2; the trap-on-overflow discipline
  ([type-representation.md](../type-system/type-representation.md#numeric-types-and-literals))
  lands with the unhappy-path slice (R5). No calls, control flow, locals, or
  strings — out of frame.

A literal's *value* is not stored on the `Lit` node (mirroring the HIR — see
[00-lowering.md](00-lowering.md)); it is recovered from the node's source span,
so `emit_object` takes the body's `src` text and slices `src[span]` to parse the
integer. The two fixtures build HIR whose spans index into a real source string.

### The entry shape — `ck_rt` `lib` + `staticlib` (`crates/ck_rt/`)

`ck_rt` gains `crate-type = ["lib", "staticlib"]`. The `lib` (rlib) is unchanged
— `ck_driver` / `ck_cktest` still use the floor in-process and the four ck_rt unit
tests still pass. The new `staticlib` (`libck_rt.a`) is what a compiled CkLang
binary links against.

The **Open "entry point shape"** question is resolved toward *the lowering emits a
real `main`* (defer to the platform C runtime). `ck_rt` does **not** own `main`;
it exports one uniquely-named C-ABI helper:

```rust
#[unsafe(no_mangle)]
pub extern "C" fn ck_rt_exit_code(value: i64) -> i32 { /* mask to 0..=255 */ }
```

The Cranelift-emitted `main` computes the program's `Int` result and tail-calls
this import; its return is the process exit status. So **the exit code is the
program's value** — the fixtures assert `42` and `9`.

Why a helper, not a floor-owned `main`: the `lib` artifact is linked in-process by
consumers whose test harnesses define their own `main`; a `#[no_mangle] main` in
the floor would collide at link time. The uniquely-named export sidesteps the
clash and still proves the static link. It also keeps the FFI out of Rust
entirely — there is no `unsafe { }` block, no extern call on the Rust side. The
**only** unsafe construct is the `#[unsafe(no_mangle)]` export *attribute*; it is
confined to `crates/ck_rt/src/entry.rs` with a justified `#![allow(unsafe_code)]`.
For that one allow to be legal, `ck_rt`'s manifest downgrades `unsafe_code` from
the workspace-wide `forbid` to `deny` (a `forbid` cannot be locally relaxed); the
clippy gates are otherwise mirrored unchanged, and every other unsafe construct in
the crate stays a hard error. Later slices grow `ck_rt_exit_code`'s body from
"translate the result" into "boot the root supervisor, spawn `Main`, run to
completion, return its status" — the entry stays put, only its body grows.

### The linker invocation (`crates/ck_driver/src/link.rs`)

`link::link_executable(object: &[u8], floor_lib: &Path) -> Result<PathBuf, LinkError>`
writes the object to a fresh temp directory and invokes the host system linker
(`cc`) to combine it with `libck_rt.a` into a runnable binary, returning its path:
`cc program.o libck_rt.a -o program -lm`. `cc` provides the platform startfiles
(`crt0` calls the emitted `main`) and resolves `ck_rt_exit_code` out of the static
archive. F3 takes the binary from here and runs it in the `ck` container; F2 runs
it host-side only. `ck_driver` gains a `ck_lower` dependency (registered in
`EXPECTED_GRAPH`, alphabetized in its dep list).

### Goldens (`crates/ck_codegen/tests/codegen.rs`)

Two `#[test]` fixtures execute the whole chain host-side (the only lowering
fixtures that run a binary; no container — that is F3):

- `literal_binary` — `fn main() -> Int { 42 }`: build typed HIR → `lower_body` →
  `emit_object` → `link_executable` → run the binary → assert exit code **42**.
- `arith_binary` — `fn main() -> Int { 2 + 3 + 4 }`: lowers to an `iconst`/`iadd`
  chain; the binary exits **9**.

The fixtures locate `libck_rt.a` near the test binary (and build `ck_rt` on demand
if `cargo test`'s scheduler has not emitted the staticlib yet). They use a
`ck_driver` **dev-dependency** for the linker glue — a dependency *cycle* that
Cargo permits because it passes through a dev-dependency, and which `EXPECTED_GRAPH`
(which tracks only `[dependencies]`) keeps out of the architectural graph.

### First stdout — String values + the intrinsic-call seam (landed)

The first time a CkLang program prints. A `-> Unit` `fn main` whose body calls a
floor intrinsic (`StdoutLog::info("hello, world")`) lowers end-to-end through the
real pipeline — no special-cased write, no hardcoded string. Three new pieces in
`ck_codegen`, reached by `emit_fn_main_object` (the Unit-main sibling of
`emit_object`: it calls `ck_rt_boot`, walks the body for effect, then returns
`ck_rt_exit_code(0)` — a `-> Unit` main has no value to use as the status).

- **String value lowering.** A `Lit::Str` node lowers to a private, read-only
  **anonymous data symbol** holding the literal's *unescaped* UTF-8 bytes
  (`declare_anonymous_data`, so several strings in one body never clash on a
  name). The bytes are recovered from the node's source span — trim the span's
  whitespace trivia (the same trim the type checker's `""`-emptiness split uses),
  strip the surrounding `"` delimiters, then decode the conservative floor escape
  table (`\\ \" \n \t \r \0`) one-for-one with the lexer's `consume_string_escape`.
  The expression's runtime value is the pair `(ptr, len)`: the symbol's address
  plus byte length, both pointer-width, matching the leaf's `*const u8` / `usize`.

- **Intrinsic-call → floor-symbol lowering (the call-lowering seam).** A `Call`
  whose callee resolves to `Resolution::Item(ItemRef::Fn(fn_id))` is lowered as a
  foreign call **iff** `fn_id` is a registered floor intrinsic. The intrinsic-ness
  comes from the callee fn's `= intrinsic` identity, *never* from string-matching
  the call site. Two halves bridge the `ck_lower`↔`ck_resolve` crate boundary
  (`ck_lower` cannot depend on `ck_resolve`): the driver builds an
  `IntrinsicTargets` table — resolved `FnId` → its `(module, op)` qualified name —
  by re-scanning the closure's `= intrinsic`-bodied `fn`s (the same scan the
  resolver's E0309 membership check uses); codegen then maps that `(module, op)`
  to the floor symbol via its own `intrinsic_target` map (`("StdoutLog", "info"
  …) → "ck_rt_write_stdout"`). The floor target name lives **only** in this
  codegen map, out of `.ck` source, swappable under self-hosting. The call's
  arguments lower to a flat value list (a `String` → two values, `(ptr, len)`),
  the imported symbol's signature is read off those values' Cranelift types, and
  the call is emitted — so `StdoutLog::info("…")` becomes
  `ck_rt_write_stdout(ptr, len)`, which writes the bytes to fd 1 in the container.

- **`fn main` entry, project closure.** `ck_driver::compile_project_object` now
  picks the entry by declaration kind: an `actor` still wins (the order-5a
  lifecycle path), else a `fn main` is resolved against the merged closure scope,
  lowered, and emitted via `emit_fn_main_object`. The whole-closure type-check is
  *not* run on this path (the injected stdlib carries trapped type-stage gaps, so
  type-checking it would not be clean); codegen reads only spans + resolutions, so
  the floor type side-table is empty here.

- **Provider visibility (`ck_resolve::link`).** A concrete-provider call needs the
  provider's op `fn` to be reachable. A `mod X provides E` module is its own
  header — the effect contract is the public surface — so the linker promotes its
  top-level `fn`s to public, matching docs/effects.md ("neither is hidden"). Non-
  provider impl-only modules keep N5 privacy (E0302).

### Bare-variant `data` types — tags (P2.3, landed)

`data` is sugar over records + or-unions, and variants stay namespaced
(`Color::Red`). A **bare** variant (no payload) takes the max of its cases, which
— with every case empty — collapses to a small integer **tag**
(`docs/impl/memory-model/arenas.md`): one `i64` word, no header, no GC. So a
variant value *is* its tag, and P2.3 is a **codegen-only** slice — no new Floor
IR node. The front-end already resolves a `T::Variant` path to
`Resolution::Ref(Resolution::Variant(type_id))` and `lower.rs` copies it
verbatim, so codegen only had to give that reference a value.

- **Discriminant scheme.** Each variant's tag is its **0-based index in the
  parent's declaration-order variant list** (`A = 0`, `B = 1`, …). This is a
  purely nominal fact of the interner's `data_info`, so — like `IntrinsicTargets`
  / `OpDispatch` — the driver settles it (`ck_lower` must not depend on
  `ck_resolve`) and hands codegen a `VariantTags` map (`TypeId → i64`), built off
  the new `Interner::variant_tags()` iterator (`ck_driver::compile::maps`).
  Codegen only reads the map.
- **Construction** `Color::Red` → the `iconst(tag)` of that variant's `TypeId`
  (`emit_arg` for an argument / record field, `emit_scalar_value` for an
  `Assert::equal` operand).
- **Equality** `==` between two variants → an integer compare of tags; the
  desugared `Assert::equal(a, b, hint)` (P2.1) emits `icmp eq` over the two
  scalar tags, so `Assert::equal(x, LogLevel::Info, …)` works.
- **As a record field** — a variant field embeds the one tag word
  (`FieldRepr::Variant`, one `i64`, identical layout to `Int`), so a `record
  Marker { color: Color, n: Int }` lays out with `n` one word past the tag, and
  the field projects back to its variant.
- **Deferred:** payload-carrying variants (the real max-of-cases layout with a
  payload), `match` / variant patterns, and the turbofish variant slot.

### Resolved / deferred

- **Resolved:** entry-point shape (compiled `main` + floor `ck_rt_exit_code`
  helper); Cranelift version pin (0.132.x for Rust 1.93); first source-driven
  stdout (String values + the `= intrinsic` call-lowering seam).
- **Deferred:** per-function content-addressed caching (revisit when build times
  matter); overflow trapping (R5); everything past the literal/arithmetic frame
  (bindings, calls, control flow — later R-slices, each "one new node, one new
  lowering rule, one new fixture").
