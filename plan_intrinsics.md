# plan_intrinsics.md — the floor is the closed set of pure 1:1 machine emissions

This settles what an **intrinsic** is, now that the floor lock has moved
(owner decision, 2026-07-10): the floor is no longer "the syscalls plus the
`Memory` ops"; it is **the closed set of pure 1:1 machine-instruction
emissions**, named explicitly as `intrinsic.<opcode>`. Scalar arithmetic joins
it; the compiler's per-op codegen arms leave. The compiler emits an opcode; it
never *translates* one.

It is not a log. It is the set of rules the code must obey, stated once.

## 0. The one principle — an intrinsic emits, it does not translate

An intrinsic is a function whose body is a **single machine instruction, sent
verbatim**. There is no lowering decision, no branch, no fix-up, no name-match —
the compiler reads `intrinsic.iadd` and emits `iadd`. That is the whole of what
the compiler knows about the floor: `intrinsic.<opcode> → emit <opcode>`, one
generic passthrough, no per-op and no per-type arm.

This is the floor-drift lock (`CLAUDE.md`) given a **mechanical test** it never
had before. The old rule ("only the syscalls and `Memory` ops") was a list you
had to memorize and argue about. The new rule is a question you can answer by
looking:

> **Is this exactly one instruction, sent with zero translation?**
> Yes → it may be an intrinsic. No → it is CkLang, composed over the 1:1 leaves.

Anything that needs two instructions, a conditional, a cell it desugars to, or a
compiler that knows *which* op from context is **not** an intrinsic. It is
written in `.ck` over the true leaves.

## 1. The explicit form — `intrinsic.<opcode>`, and only in `Floor.ck`

Today an intrinsic is implicit: a body is `= intrinsic`, and a Rust registry
(`ck_resolve::intrinsics::is_registered_intrinsic`) maps the function's
`(module, name)` to a lowering target the *source never names*. That indirection
is the smuggling channel — the source says `Sys::write`, the compiler decides
what that becomes. The new form makes the instruction **visible in the source**:

```ck
mod Floor

fn iadd(a: i64, b: i64) -> i64 = intrinsic.iadd(a, b)
fn fadd(a: f64, b: f64) -> f64 = intrinsic.fadd(a, b)
fn handle_at(base: Region, off: usize) -> Handle = intrinsic.iadd(base.offset, off)
fn load<T>(at: Handle) -> T = intrinsic.load(at)
```

Two hard rules make this un-cheatable:

1. **`intrinsic.<opcode>` may appear only in `Floor.ck`.** No other `.ck` file,
   no user code, ever writes `intrinsic.*`. Everything else reaches the floor by
   calling `Floor.iadd`, `Floor.load`, `Floor.write`. This is a mandatory
   arch-test (§5).
2. **The opcode is named in the body, not inferred from the function name.**
   `Floor.gettime` may wrap `intrinsic.clock_gettime`; the CkLang name and the
   machine opcode are decoupled, and the compiler holds no `name → opcode` table.
   The registry-by-name (`is_registered_intrinsic`) is **deleted**: membership is
   now "the body is `intrinsic.<opcode>` and the file is `Floor.ck`," a syntactic
   fact, not a hard-coded list.

The Rust footprint for "how does `+` work" drops to **nothing**: the compiler no
longer maps `BinOp::Add → ScalarBinOp::Add → iadd`; it emits the `iadd` the
source wrote.

## 2. The floor's contents — the closed 1:1 set

Every entry is one instruction, zero translation. **The canonical enumeration is
`Floor.ck` itself** — each `fn` there whose body is `intrinsic.<opcode>`. This
section summarizes the families; when it and `Floor.ck` disagree, `Floor.ck` wins.

- **Memory machine-ops** (Cranelift-level): `load`, `store`, `handle_at`. (Folded
  into `Floor.ck` from the old `Memory.ck`, `intrinsics.rs:47`.) The `Region`-building
  wrappers `os_acquire` / `os_release` are **NOT leaves** — pairing an address with a
  size is >1 op, so they are CkLang in `Alloc.ck` (the region library over the floor),
  not floor primitives. `size_of` is **not** a leaf either — a type width is a compile-
  time `iconst`, not a runtime emission (`Floor.ck` header); the compiler folds it, it
  is never named as an opcode.
- **The scalar ISA — NEW, moved off the compiler's codegen arms.** The *full* set,
  as enumerated in `Floor.ck`: integer arithmetic `iadd` / `isub` / `imul` /
  `ineg`, divide & remainder `sdiv` / `udiv` / `srem` / `urem`; comparisons
  `ieq` / `ine` and the signed/unsigned ordering split
  `slt` / `sle` / `sgt` / `sge` / `ult` / `ule` / `ugt` / `uge`; bitwise
  `band` / `bor` / `bxor` / `bnot` and shifts `ishl` / `sshr` / `ushr`; the float
  family `fadd` / `fsub` / `fmul` / `fdiv` / `fneg` and ordered comparisons
  `feq` / `fne` / `flt` / `fle` / `fgt` / `fge`; and the width coercions
  `ireduce` / `sextend` / `uextend` (the `plan_values_02` §1.4 machinery, now a
  named leaf, not a `ScalarConvert` the compiler synthesizes). This relocates the
  set the `ScalarBinOp` enum (`ck_lower/src/floor_ir/scalar.rs:77`) enumerates
  today — `{Add, Sub, Mul, Div, Eq, Ne, Lt, Gt, Le, Ge}` — from a Floor-IR node the
  compiler *chooses* to an `intrinsic.<opcode>` the source *names*, and **completes
  it**: the enum omits the negate / remainder / bitwise / shift / float families the
  leaves must carry.
- **Syscall leaves**: `mmap`, `munmap`, `write_bytes`, `openat`, `close`,
  `clock_gettime`, `nanosleep` — **widened 2026-07-19 (owner decision, the IO
  intrusion)** by `read_bytes` and the socket family (`socket`, `connect`,
  `sendto`, `recvfrom`, `bind`, `listen`, `getsockname`, `setsockopt`,
  `accept4`), each a pure 1:1 `PassThrough` row. (Folded into `Floor.ck` from
  the old `Sys.ck`, `intrinsics.rs:57`; the per-OS syscall number stays in
  `ck_codegen::resolution::syscall_spec`, the one place a `write` becomes a `1`.)
  `mmap`/`munmap` are the raw 1:1 leaves; the `Region`-building `os_acquire` /
  `os_release` over them live in `Alloc.ck`, not here.
  A syscall's pointer arg is a `Region` offset, rebased base+offset by one generic
  ABI law; the `String`-typed `write` / `openat` conveniences are **CkLang over these
  byte-level leaves**, not leaves themselves (`Floor.ck`).

## 2a. The one sanctioned non-1:1 grain

`Floor.tick` is the **recurring tick** — `setInterval(handler, ms)` /
`Timer.Start`, owner-locked. It does **not** run a loop: it registers `handler` to
fire every `interval`, indefinitely, and returns a `TickHandle` for `defer`
teardown. That "indefinitely" is the single unboundedness the surface
deliberately cannot spell — every CkLang loop carries a declared bound
(`while<N>`, `rec<N>`); anything that must run forever is a handler on a tick, not
a loop.

`handler` is inlined at the registration site, not a stored function pointer, so
the no-fn-pointer lock holds; `Clock::tick(...)` is the surface over it. It is
*not* a 1:1 emission and never will be; it is the **one** blessed exception,
named as such in both `Floor.ck` and the arch-test allow-list. No second grain is
ever added.

## 3. The audit — the compound entries the criterion condemns

The registry today (`intrinsics.rs:44–90`) is **three flavors under one keyword**
(its own header, lines 5–9): a Cranelift-op intrinsic, a syscall leaf, and *a
lowering-pass special form*. The third flavor is exactly what the new criterion
forbids — it is the compiler translating, not emitting. Each such entry is
**condemned here and re-expressed as CkLang in its owning slice** — not deleted
by this slice, but marked, allow-listed with a written owning-slice pointer, and
removed when that slice lands (the ratchet):

| condemned entry | today it desugars to | re-expressed as CkLang in |
|---|---|---|
| `Supervisor::dispatch` / `adopt` / `evict` / `raise_word` | `CallIndirect` / arena-cell store / raise-cell load | **actors** slice (`plan_actor.md`) |
| `Test::arm` / `head` / `entries` / `disarm` | stores/loads to the two-word test cell | **actors** slice (the test floor is not special) |
| `Bytes::of_str` / `str_len` / `to_string`, `String::bytes` | String ABI-word selection | **prelude / String** slice (`plan_values_02` §5, `plan_literals`) |
| `Buffer::freeze`, `StringBuf::freeze` / `encode_utf8` | capability transitions / UTF-8 encode | **prelude / String** slice |

None of these are 1:1 machine emissions; every one is a `match` on a stdlib name
inside `ck_lower`. The end state of the registry is **only** the §2 leaves plus
the §2a grain. Until a condemned entry's owning slice lands, it stays in the
allow-list **with a one-line justification naming that slice** — an
allow-list entry with a reason is visible debt (`CLAUDE.md` operating rule 4),
an entry without one is forbidden.

## 4. What this slice does (and does not) change

- **Adds** the scalar ISA (§2) as `intrinsic.<opcode>` leaves in `Floor.ck`, and
  the explicit `intrinsic.*` surface (§1).
- **Deletes** `is_registered_intrinsic` (`intrinsics.rs`) as a hard-coded
  name list; membership becomes the syntactic "body is `intrinsic.<opcode>`,
  file is `Floor.ck`" fact, checked by the arch-test.
- **Does not yet** delete the `binop_lower` codegen arms that route `+`/`==`/…
  to `ScalarBinOp`. Those die in the **operators** slice (`plan_operators.md`),
  when `+` desugars to `Add::add` and reaches `Floor.iadd` through a trait impl.
  This slice only makes the *destination* (`Floor.iadd`) exist; the operators
  slice redirects `+` onto it and removes the old path atomically.
- **Does not** touch the condemned §3 entries beyond allow-listing them; each
  leaves in its owning slice.

## 5. The arch-tests (mandatory, error-level)

Both live in `ck_driver/tests/architecture/main.rs` and **fail the build** (not
warn) — per the quality stance, an anti-divergence check is an error or it is
nothing.

1. **`intrinsic.*` is confined to `Floor.ck`.** A grep of every `.ck` corpus
   file for `intrinsic.` that hits any file but `Floor.ck` is a hard failure.
   This is the "no way to cheat" made mechanical: no user code, no stdlib file
   other than the floor, can name a machine op.
2. **The registry is closed and 1:1.** Every `intrinsic.<opcode>` in `Floor.ck`
   is either one of the §2 leaves or the §2a grain; anything else is a failure
   unless it appears in the condemned-entry allow-list **with its owning-slice
   justification**. The allow-list ratchets: each slice that re-expresses its
   entry deletes the entry in the same commit (`CLAUDE.md` operating rule 3).
