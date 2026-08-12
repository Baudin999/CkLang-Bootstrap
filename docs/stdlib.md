# stdlib.md — a fully operational, self-hosting standard library

**Status:** design locked → slice plan (owner-dictated 2026-07-01). §1–§5 record
*what we want*; §6 records the decisions that unblock it (all now closed); §7–§8
are the pinned Milestone 1 and the FS1–FS8 build cascade. What remains is
execution.

**Two decisions locked 2026-07-01 (owner):**
- **Linux-only, by design.** The runtime target is Alpine in Docker; we do not
  build native Windows/macOS apps. The per-OS-table framing stays (it's a clean
  seam), but only the Linux x86-64 table is in scope. The Windows/macOS
  non-generality is therefore moot, not a blocker.
- **Syscalls via a tiny trampoline object (option (b)), not raw-byte emission or
  a Cranelift backend hook.** A single hand-written assembly object — `_start` +
  a generic `ck_syscall(nr, a1..a6)` — is the *entire* native floor (a **crt,
  not a libc**: no malloc/printf/locale/allocator; the compiler reads `-errno`
  off the return). Cranelift emits ordinary `call ck_syscall`; the per-OS table
  holds only the syscall *number*. This is provably the floor: the only things
  that can't be a normal Cranelift-emitted function are the `syscall` instruction
  and `_start`'s entry ABI — both tiny and fixed. Rationale in §6.1.

Related: [[project_stdlib_is_the_interface]] (the principle), `current-state.md`
(treeshake → KB — this is its endgame), `docs/impl/stdlib-floor-gaps.md` (the
`= intrinsic` body form), `current-state.md` (what the floor is today).

---

## 1. The goal

A **fully operational standard library**, and a compiled binary that depends on
**neither Rust `std` nor libc**. The program, its stdlib, and the corpus we
compile are the whole thing. The only thing "below" CkLang is the CPU and the
kernel.

Concretely, three requirements:

1. **No third-party runtime in the binary.** No static glibc, no `libc.so`, no
   Rust `std`. Today's `cc -static + libck_rt.a` (which drags in static glibc +
   Rust std — the fixed ~2.1 MB floor) is replaced by a freestanding static ELF
   the compiler emits itself.
2. **The compiler injects syscalls directly.** A CkLang intrinsic like `now()`
   is *not* routed through a C function (`clock_gettime@libc`). The compiler
   emits the raw `syscall` instruction sequence inline, marshalling arguments
   into the kernel's syscall registers. The syscall is part of *our* codegen,
   not a linked dependency.
3. **Per-OS syscall lookup.** For each intrinsic, the compiler consults a
   **per-OS table** — a map `CkLang intrinsic name → OS syscall (number +
   argument marshalling)`. We start with **Linux x86-64** (the owner's machine);
   other targets get their own table later.

The payoff: Cranelift lowers *everything* (stdlib logic as CkLang, the leaf
crossings as inline syscalls), nothing external is linked, and the binary is
**tiny** — KB, not MB. This is `current-state.md`'s "treeshake to KB" goal, reached not by
pruning a linked stdlib but by never linking one.

---

## 2. The layered model

```
CkLang program + corpus
        │  (ordinary calls, lowered by Cranelift)
CkLang stdlib            String, List, Arena, Clock, Log, StdoutLog, RouteParser, Wayward, …
        │                — real CkLang, lowered normally
Alloc::                  os_acquire/os_release/slice/handle/read/write/arena_over/alloc/reset
        │                — real CkLang over the floor (the region/arena library, NOT a leaf itself)
Floor:: intrinsic leaves load/store/handle_at/size_of, the full scalar ISA
                         (iadd/isub/… icmp*/band/bor/… ireduce/sextend/uextend,
                         fadd/… fcmp*/fcvt_from_sint), and the syscalls
                         (mmap/munmap, write, openat/close, clock_gettime/
                         nanosleep, socket/bind/connect/listen/accept4/…)
        │  compiler lookup: per-OS intrinsic → syscall / machine-op
        ▼
Cranelift emits          • single machine instructions  (load / store / iadd / …)
                         • raw syscall sequences         (mov regs; syscall)
        ▼
freestanding static ELF  own _start, no crt0, no libc, no std  → KB binary
```

Two kinds of leaf, and nothing else is native (the "thin floor" from the
2026-07-01 discussion, since widened from `Memory`/`Sys` into the single
`Floor` module — `tests/corpus/stdlib/Floor.ck` is the enumerable source of
truth; `grep intrinsic` over it is the live roster, never this prose):

- **Machine-instruction leaves** — `Floor::load<T>` / `store<T>` /
  `handle_at` / `size_of<T>`, plus the full scalar ISA the operator table
  dispatches onto (integer `iadd`/`isub`/`imul`/`ineg`/`sdiv`/`udiv`/`srem`/
  `urem`, the `icmp_*` compares, `band`/`bor`/`bxor`/`bnot`/`ishl`/`sshr`/
  `ushr`, the width leaves `ireduce`/`sextend`/`uextend`, and the float
  mirror `fadd`/…/`fcmp_*`/`fcvt_from_sint`). These *are* single Cranelift IR
  ops; the compiler emits the instruction. No syscall, no CkLang body (there
  is nothing more primitive to build them from). **Widths** (the FS4
  turbofish→width map): `::<Int>`/`::<i64>` = the 8-byte word; **`::<u8>` =
  the byte (MA1.4)** — `load::<u8>` is a `uload8` (zero-extended into the
  word), `store::<u8>` an `istore8` (truncates to the low byte, neighbors
  untouched), `size_of::<u8>` = 1, `handle_at` the same raw byte-offset add
  every width uses; a `u8`-position value literal carries the coercion
  (`42::u8`, letter-led — §1b — no numeric widening).
- **Syscall leaves** — the crossings whose result/effect comes from the kernel:
  memory from the OS (`mmap`), byte output (`write`), file/socket descriptors
  (`openat`/`close`/`socket`/`bind`/`connect`/`listen`/`accept4`/…), time
  (`clock_gettime`/`nanosleep`), process teardown (`exit_group`). These
  resolve through the per-OS table to a raw `syscall`.

Everything above those leaves — the region/arena model (`Alloc::*`, over
`Floor::mmap`/`munmap`/`handle_at`/`load`/`store`), `memcpy`, `memcmp`,
`String::concat`, `==`, `List::append`, the `StdoutLog` level formatting, the
supervisor/test/meta logic — is **CkLang**, lowered normally. (See the
`current-state.md` audit for the current debt list above the line.)

### The floor ISA — the PINNED `= intrinsic` set

**`tests/corpus/stdlib/Floor.ck` / `Floor.ckh` are the live roster — read them, not this table.** The set is the closed body of pure 1:1 emissions plus the one `Floor::tick` grain; it grew from the MA-era 20 through the time pair, then widened by the selectors/operators and IO slices into the full scalar ISA and the network syscalls. The kernel-cycle row counted here at MA3c-2b was **deleted** at `4f918d37` and is not coming back. A count restated in prose is a second store that rots — the arch-test `intrinsic.*`-confined-to-`Floor.ck` walk (`ck_driver/tests/architecture/floor.rs`) is what actually holds the set closed.

Plan row 14a's closing acceptance: after the `Meta.ck` special-form rewrite,
the ONLY names the compiler desugars below CkLang are the live stdlib's
registered `= intrinsic` leaves — enumerable by `grep intrinsic` over
`tests/corpus/stdlib/`, mirrored by the compiler's closed registry
(`ck_resolve::intrinsics`, E0309), and **pinned as an error-level gate**
(`ck_driver/tests/floor_isa.rs` — a new leaf fails the build until added
deliberately). **Naming note:** the original `Memory`/`Sys` split collapsed
into the single `Floor` module (`mod Floor` — one closed floor, `Floor.ck`'s
own header docs); every row below that once read `Memory::`/`Sys::` is now
`Floor::`. The set, by tier (the full enumerated scalar ISA — every
arithmetic/compare/bitwise/convert leaf per the `where`-clause-split
signed/unsigned/float rule in `Floor.ck` — is elided here to one row each; the
file itself is the source of truth, never this table's row count):

| unit | leaf | tier | lowering |
|---|---|---|---|
| Floor | `load<T>` / `store<T>` | machine op | one typed load/store per width (`Int`/`i64` word; `u8` = `uload8`/`istore8`, MA1.4) |
| Floor | `handle_at` | machine op | `iadd` (raw byte offset) |
| Floor | `size_of<T>` | machine op | compile-time `iconst` of the width |
| Floor | the integer ISA (`iadd`/`isub`/`imul`/`ineg`/`sdiv`/`udiv`/`srem`/`urem`, `icmp_*`, `band`/`bor`/`bxor`/`bnot`/`ishl`/`sshr`/`ushr`, `ireduce`/`sextend`/`uextend`) | machine op | one Cranelift op each, dispatched by the operator table onto the signed/unsigned/width-matched leaf (plan_operators; the A3/A4 primitive-op tier) |
| Floor | the float ISA (`fadd`/`fsub`/`fmul`/`fdiv`/`fneg`, `fcmp_*`, `fcvt_from_sint`) | machine op | the float mirror of the integer set, same dispatch rule |
| Floor | `mmap` / `munmap` (wrapped by `Alloc::os_acquire`/`os_release`) | syscall | `mmap`(9) anon-private-rw / `munmap`(11) |
| Floor | `write` / `write_bytes` | syscall | `write`(1) |
| Floor | `openat` | syscall | `openat`(257), path `ptr` only |
| Floor | `close` | syscall | `close`(3) |
| Floor | `read_bytes` | syscall | `read`(0) |
| Floor | `socket`/`bind`/`connect`/`listen`/`accept4`/`getsockname`/`setsockopt`/`sendto`/`recvfrom` | syscall | the Udp/Tcp/Net socket syscalls, pass-through marshalling (the `Net`/`Udp`/`Tcp` stdlib units) |
| Floor | `clock_gettime` | syscall | `clock_gettime`(228), pass-through — the `timespec` out-param is a CkLang-built scratch region read back with `Floor::load` (MA3b; `Time::now` is the pure-CkLang wrapper; feeds the meta timestamps + the tick queue) |
| Floor | `nanosleep` | syscall | `nanosleep`(35), pass-through — the `timespec` is CkLang-built; the scheduler's park, nothing spins (MA3b; an early `-EINTR` is ignored, the FS2 `write` result-discard precedent) |
| Supervisor | `dispatch` | pass form | LC7 `CallIndirect` on the behavior handle + post-call raise check |
| Supervisor | `adopt` / `evict` | pass form (cell) | stores to the current-arena cell `ck_arena_cell` |
| Supervisor | `raise_word` | pass form | `Load(RaiseSlot, const offset)` — the raise-cell read |
| Test | `arm` / `head` / `entries` / `disarm` | pass form (cell) | stores/loads of the two-word `ck_test_cell` |
| Scheduler | `cycle` | pass form | the KERNEL CYCLE (MA3c-2b) — a Floor-IR loop head with NO bound guard around one `Call(Scheduler::step)` + the post-call raise check; the ONE sanctioned unbounded back-edge (bounded-everything: indefiniteness lives only in the kernel's park, which `step` — pure CkLang — owns) |
| Bytes | `of_str` / `str_len` / `as_str` | ABI-word selection | NO instruction — `of_str`/`str_len` select the String argument's `(ptr, len)` words 0 / 1, `as_str` is their inverse constructor (the `size_of` tier; MA1.5); all three are the CONDEMNED selector family (plan.md slice 1) — retired once the surface can spell the String value-type law directly, not a compiler special case |

**Two tiers, one table — only the pure 1:1 emissions (and `Floor::tick`) are
true floor.** This table is the closed set of names the compiler desugars below
the CkLang surface, but only two kinds of row are *irreducible floor* — things
CkLang genuinely cannot express: the **pure 1:1 `intrinsic.<op>` tier** (the raw
syscalls, the `Memory` machine-ops and the scalar ISA, each emitted verbatim)
and **`Floor::tick`**, the one sanctioned non-1:1 grain. There is **no kernel
cycle and no loop-head**: `Scheduler.ck` and its `cycle` row were deleted at
`4f918d37` and the 2026-07-10 floor ruling made that permanent
([decisions-scheduler-model.md](decisions/decisions-scheduler-model.md)); the
recurrence is the OS timer behind `Floor::tick`, registered per actor. The
**`pass form` rows** for
`Supervisor::{dispatch, adopt, evict, raise_word}` and
`Test::{arm, head, entries, disarm}` are **interim desugarings, NOT native
floor**: each lowers to an ordinary CkLang-expressible op (`CallIndirect` /
arena- or raise-cell load-store) and migrates off the intrinsic list once the
surface can spell it (LC7/LC8) and the Supervisor is reshaped as an actor
([bootstrap.md](bootstrap.md) §§2, 7 — **STILL NEEDS TO BE BUILT**).
The `machine op` (Memory) and `ABI-word selection` (Bytes) rows are compile-time
width / word selection, not syscalls. The rule holds: **the only irreducible
floor is the pure 1:1 emission, plus `Floor::tick`; Rust is only the compiler,
and there is zero Rust in the binary.**

Registry-reserved names with **no live source yet** (registered ahead so the
op names stay floor-owned; each needs real wiring before use):
`Buffer::freeze`, `StringBuf::{freeze, encode_utf8}`, `Bytes::to_string`,
`String::bytes`.

The retired-form ledger: `Meta::append_str` / `Meta::str_len` were FS-test
pass special forms (the LC4 byte-copy / `StrPair` split); **MA1.5b rewrote
them as real CkLang over `Bytes.ck`** and removed them from the registry —
the row-14a goal ("after this row the only pass special forms left are the
irreducible floor ISA") is the state. **A1 (D1, floor-drift cascade,
2026-07-08):** the dead `StdoutLog::{trace..fatal}` and `Time::now` membership
rows were deleted from `ck_resolve::intrinsics` — their live `.ck` sources are
ordinary CkLang (`StdoutLog.ck`'s `fn info(msg) { Sys::write(1, msg) }`,
`Time.ck`'s `now` over `Sys::clock_gettime`), never `= intrinsic`, so the rows
were pure registry cruft. No `.ck` source, no `floor_isa.rs` pin (it never
listed them), and no golden changed.

---

## 3. The per-OS syscall table (the compiler lookup)

A hash table **per target OS**: `intrinsic name → SyscallSpec`. The intrinsic
names are OS-independent (the stdlib is written once); the *table* is
per-target. Selecting a compile target selects the table.

`SyscallSpec` = the kernel entry number + how CkLang arguments marshal into the
kernel's calling convention.

### Linux x86-64 (the first table)

Syscall ABI: number in `rax`; args in `rdi, rsi, rdx, r10, r8, r9`; execute
`syscall`; result in `rax` (a value, or `-errno` on error); `rcx` and `r11` are
clobbered by the instruction. (Note: `r10` for the 4th arg — *not* `rcx` as in
the SysV C convention — so the marshalling is syscall-specific, not the C ABI.)

Initial leaf set (grown considerably since — the network syscalls below joined
for `Net`/`Udp`/`Tcp`; `tests/corpus/stdlib/Floor.ck` is the live roster). The
original `Sys`/`Memory` module split has since collapsed into the single
`Floor` module (every row below is `Floor::`, not `Sys::`/`Memory::`):

| CkLang intrinsic | Linux x86-64 syscall | nr |
|---|---|---|
| `Floor::write_bytes(fd, buf, len)` | `write` | 1 |
| `Floor::read_bytes(fd, buf, len)` | `read` | 0 |
| `Floor::close(fd)` | `close` | 3 |
| `Floor::mmap(bytes)` (wrapped by `Alloc::os_acquire`) → base address | `mmap` | 9 |
| `Floor::munmap(base, bytes)` (wrapped by `Alloc::os_release`) | `munmap` | 11 |
| `Floor::openat(dirfd, path, flags, mode)` | `openat` | 257 |
| `Floor::socket`/`bind`/`connect`/`listen`/`accept4`/`getsockname`/`setsockopt`/`sendto`/`recvfrom` | the matching socket syscall | (per call; see `Net`/`Udp`/`Tcp`) |
| `Floor::clock_gettime(clock_id, out)` → `-errno`/0 (MA3b — `Time::now` reads the CkLang-built `timespec` back and composes ns) | `clock_gettime` | 228 |
| `Floor::nanosleep(req, rem)` → `-errno`/0 (MA3b — the park; `rem` passed 0/NULL, `-EINTR` ignored) | `nanosleep` | 35 |

There is no `exit`/`exit_group` leaf: a freestanding `fn main`'s **return
value** IS the process exit code, forwarded by the linked `_start`/`ck_entry`
convention (`ck_codegen::freestanding`) — process teardown is a calling
convention, not a syscall CkLang calls.

`StdoutLog` then becomes real CkLang: `match` the `LogLevel` → prefix,
`String::concat` prefix + msg + `"\n"`, then **one** `Floor::write_bytes(1, ptr, len)`.
`Log::info` finally does CkLang work instead of collapsing six ops onto one
libc-shaped write.

### Other targets (later, and with caveats — see §6)

Each new OS is a new table. The intrinsic names don't change; `Floor::write_bytes` maps
to whatever that kernel uses. **This model is clean on Linux and the BSDs
(stable syscall ABI, direct `syscall` instruction). It does *not* generalize to
Windows or macOS** — see the constraints in §6.

---

## 4. What changes in the compiler

> **STATUS (post-FS8): this cascade has landed.** `ck_rt` is deleted, there is
> one link mode (freestanding static ELF), and the floor is CkLang over raw
> syscalls with **zero Rust in the binary — Rust is only the compiler.** The
> present-tense "Today: `ck_rt` …" framing in §§4–8 describes the **pre-FS8
> starting point** and is kept as the cascade's design record, not current
> state. For the current model see [runtime.md](runtime.md) §"Bootstrap
> reality vs. destination" and [bootstrap.md](bootstrap.md).

Today (see `current-state.md`): intrinsics resolve to `ck_rt_*` symbols
(`ck_codegen/src/resolution.rs`), the driver links `cc -static +
libck_rt.a`, and `ck_rt` (Rust) provides alloc / stdout / arena / meta over Rust
`std`. This vision replaces that stack:

1. **Intrinsic registry → per-OS syscall table.** The intrinsic → `ck_rt_symbol`
   map is replaced (for syscall leaves) by intrinsic → `SyscallSpec`. Codegen
   emits the register marshalling + `syscall`, not a `call`.
2. **Raw-syscall emission via the trampoline.** Cranelift has no `syscall` IR op
   and no inline asm, so codegen never emits the instruction itself: it emits an
   ordinary `call ck_syscall(nr, a1..a6)` to the hand-asm trampoline object
   (decided in §6.1). The `syscall` instruction lives only in that one reviewed
   `.s` function.
3. **Own `_start`, no crt0.** Without libc there is no C runtime to call `main`.
   The compiler emits the ELF entry `_start`: read `argc`/`argv` off the stack,
   run the program, call `Sys::exit`. Link `-nostdlib -static` (or emit the ELF
   directly).
4. **Memory from `mmap`, not malloc.** `Memory::os_acquire` = `mmap`; the arena
   bump (already sketched in `Arena.ck`) sits on top of it in CkLang. The host
   `std::alloc` fallback and `ck_rt_alloc` retire.
5. **`ck_rt` shrinks toward nothing.** The floor's Rust logic (supervisor, test
   lifecycle, assert, meta wire framing) becomes CkLang over the syscall leaves;
   `ck_rt` is left holding only whatever genuinely cannot be expressed yet.
6. **Cranelift's *own* libcalls — control the ISA, don't just map names.**
   There are two lowering passes: ours (CkLang → Floor IR → Cranelift IR, where
   we lower every intrinsic to exactly the call we want) and **Cranelift's**
   (Cranelift IR → machine code, which we don't write). For a small, enumerable
   set of ordinary IR ops, Cranelift's pass emits a `call` to a runtime helper on
   its own — there is no intrinsic call site to intercept, so the per-OS name map
   (item 1) can't catch them. On x86-64 the set is: float `ceil`/`floor`/`trunc`/
   `nearest`/`fma` (only if the ISA isn't told it has SSE4.1 — `roundsd` needs
   it), and 128-bit integer `div`/`mod` → `__udivti3` etc. (only if we emit
   `i128`). **Primary mitigation:** set the target ISA feature flags
   (`has_sse41`, …) so Cranelift inlines these instead of calling out — every
   real x86-64 CPU and the Alpine container has SSE4.1 — and don't emit
   libcall-triggering ops we can't back. We emit our own byte-copies over
   `Memory` load/store, so Cranelift's `memcpy`/`memset`/`memmove`/`memcmp`
   helpers are not expected to fire at all. **Backstop:** the FS1 link gate
   asserts *no undefined symbols* (`nm -u` empty), so any helper that slips
   through unlinked fails the build loudly rather than at runtime; the
   `libcall_names` closure can then either point the offender at a floor-provided
   symbol or the op is lowered by hand.

---

## 5. Why this is the right endgame

- **The binary is honest.** Today `Log::info` is "convoluted Rust wearing a
  CkLang hat." After this, the CkLang program *is* what runs, down to one
  `write` syscall the compiler emitted. Coheres with
  [[project_synthesis_framing]] — *the CkLang runs it, not Rust*.
- **Size.** Dropping static glibc + Rust std is the ~2.1 MB; a freestanding ELF
  of a small program is KB. `§0.H` realized.
- **Auditability.** The trust surface becomes: the CkLang stdlib you can read +
  a short, per-OS list of syscalls the compiler emits. No opaque libc.
- **Determinism / observability.** With the compiler owning the crossings, the
  meta stream can observe every syscall at the exact boundary — good for the
  oracle and record/replay.

---

## 6. Decisions (formerly open questions — all now closed)

Everything that once had to be settled before slicing is settled. Each item
keeps its original number so the §7–§8 back-references (`§6.1` … `§6.7`) still
resolve; the two load-bearing decisions (1 trampoline, 5 Linux-only) keep their
full rationale, the mechanical ones state the decision and point at the §8 slice
where it lands.

1. **How does Cranelift emit a raw syscall? — DECIDED: option (b), a tiny
   trampoline object.** Cranelift has no `syscall` op and no inline asm. The
   three routes were: (a) emit instruction bytes directly in codegen (`mov`s +
   `0f 05`) — rejected as dangerous machine-code emission sprinkled per call
   site; (b) a hand-assembled trampoline object we link — chosen; (c) a custom
   Cranelift backend hook — rejected as coupling us to Cranelift internals.
   **Chosen shape:** one `.s` object providing `_start` and a single generic
   `ck_syscall(nr, a1..a6)` (SysV args → syscall regs `rax/rdi/rsi/rdx/r10/r8/r9`,
   `syscall`, `ret`; ~9 instructions). Cranelift emits an ordinary `call
   ck_syscall`; the danger of raw bytes is confined to one reviewed/tested asm
   function; zero Cranelift coupling (it only sees an external `call`). This
   object *replaces* `libck_rt.a` as the linked floor — it is a **crt, not a
   libc**. Settled: **one generic 6-arg `ck_syscall`** (not per-arity — `mmap`
   needs 6 args regardless), assembled with GNU `as` via `cc -c`. One asm detail
   for the author: `ck_syscall(nr, a1..a6)` is *seven* SysV params but SysV has
   only six integer arg-registers, so `a6` arrives on the stack — the stub loads
   it (`mov r9, [rsp+8]`) rather than shuffling a register. This bites exactly one
   caller: the 6-arg `mmap` (`os_acquire`, FS4); `write`(3)/`clock_gettime`(2)/
   `exit_group`(1) are register-only and trivially small.
2. **`_start` and teardown — DECIDED.** A hand-written entry stub in the
   trampoline object (not Cranelift-emitted): standard Linux x86-64 entry
   (`xor %rbp,%rbp`; `argc`/`argv` off `%rsp`; call the emitted entry; then
   `exit_group`). Lands in **FS1** (§8).
3. **Syscall error convention — DECIDED at first use.** Linux returns `-errno`
   in `rax` (values in `-4095..-1` are errors). The returned-`or`-error vs
   `Panic::raise` choice is made at the first syscall that can fail meaningfully
   — `mmap` in **FS4b** (§8); `write`/`exit` before it ignore the result.
4. **Initial syscall set — DECIDED, grows per slice.** FS1 `exit_group`(231);
   FS2 `write`(1); FS4b `mmap`(9)/`munmap`(11); FS6 `openat`(257); MA1.0
   `close`(3) (and `clock_gettime`(228) when `Clock` lands).
   `brk`/`rt_sigaction`/`futex` are deferred to the scheduler, out of this
   cascade's scope.
5. **Multi-OS — CLOSED: Linux-only, by design.** The runtime target is Alpine in
   Docker; we do not build native Windows/macOS apps, so the Windows (no stable
   syscall ABI — needs `ntdll`/`kernel32` DLLs) and macOS (unstable syscalls —
   Apple wants `libSystem`) non-generality is moot. The per-OS-table framing is
   kept only because it's a clean seam, but the sole in-scope table is Linux
   x86-64. If a non-Linux target is ever wanted, it becomes its own decision.
6. **Relationship to `ck_rt` — DECIDED: staged retirement.** Two link modes
   during the transition — the `fn main` path goes freestanding first, the actor
   path keeps `ck_rt` + libc while Phase FS-3 ports the floor to CkLang — then
   the freestanding link becomes universal and the Rust `ck_rt` is deleted at
   **FS8** (§8). Not a big-bang rewrite.
7. **Cross-compilation — DECIDED (scoped out).** `ckc` defaults to
   `linux-x86_64`; a `--target` flag is out of scope this session.

---

## 7. Milestone 1 — the freestanding spine (PINNED: bare `fn main`)

Owner-pinned 2026-07-01. The smallest vertical that proves the whole
no-libc/no-std mechanism:

```
mod main
fn main() -> Unit {}
```

compiles to a **freestanding static ELF** — no libc, no Rust `std`, no `ck_rt` —
whose `_start` (from the trampoline object) calls the emitted entry, which
returns immediately, and `_start` exits via a compiler-emitted `exit_group`
syscall. No stdout, no meta, no allocation: pure `_start` → return → exit. It
forces the trampoline (§6.1), `_start` (§6.2), `-nostdlib -static` linking (§4),
and one syscall — nothing else. Everything (stdout, mmap/arena, clock, the
actor/meta path) layers on after, per §8.

---

## 8. The build cascade (the `/orchestrate` plan)

**Session goal:** a binary with **no Rust `std` and no libc** that runs the
**`helloWorld` corpus** (the actor). Staged so each slice is one
link/codegen/stdlib change with a runtime `#[test]` gate, mirroring the
runtime R-cascade discipline.

**Staging decision (closes §6.6): two link modes during the transition.** The
`fn main` path goes freestanding first (FS-1/FS-2); the **actor path keeps
today's `ck_rt` + libc link** until FS-3 ports the floor to CkLang, then the
freestanding link becomes universal and the Rust `ck_rt` floor is retired. A
binary is all-or-nothing on libc, so we cannot half-convert one binary — we
convert one *entry path* at a time.

**Stdlib staging (`stdlib_old/` holding pen).** A half-ported stdlib unit must
not reach the freestanding pipeline — it would fail to lower. So the stdlib is
physically split (`tests/corpus/stdlib_old/README.md`):

- `tests/corpus/stdlib/` = the **live freestanding stdlib**, resolved by the
  `fn main` vehicle and (from FS8) the actor path. It starts near-empty and a
  unit enters **only when its freestanding rewrite compiles + lowers**, gated by
  a per-file `#[test]`. Every FS slice's **Promotes** column names what moves in.
- `tests/corpus/stdlib_old/` = the current `ck_rt`-backed units. The old link
  mode (the ~20 green corpus apps + the actor path) resolves stdlib from here via
  `$CK_STDLIB` / `--stdlib` so they stay green through the transition.
- Promotion **moves** a unit (deletes it from `stdlib_old`); the two dirs never
  hold the same live unit. FS8 empties `stdlib_old` and deletes it.

The whole cascade starts at a **small no-op binary** (bare `fn main`, §7) and
ends at the **`helloWorld` corpus actor** running freestanding (FS8).

### Phase FS-1 — the freestanding spine (`fn main`)

| Slice | Lands | Done when |
|---|---|---|
| **FS0 · stdlib staging seam** ✅ **DONE** | created `tests/corpus/stdlib_old/`; **moved** every current `ck_rt`-backed unit + `trap.md` there (`project.ck` kept in `stdlib/`, copied to `stdlib_old/`); `tests/corpus/stdlib/` is now near-empty (only `project.ck`); the old link mode's **default stdlib path** repointed `tests/corpus/stdlib` → `tests/corpus/stdlib_old` (driver `default_stdlib`, `deploy.sh`, the corpus + `_run.rs` harnesses; `$CK_STDLIB` / `--stdlib` still override); enabled the target ISA feature flag `has_sse41` on the Cranelift ISA builder (`ck_lower::codegen::host_isa`) per §4.6 | the ~20 existing corpus apps + `ckc test` **stay green** resolving stdlib from `stdlib_old`; `stdlib/` is empty; no regression in the current gates |
| **FS1 · trampoline + freestanding link** ✅ **DONE** | shipped `crt/ck_start.s` (hand-asm: `_start` + generic 6-arg `ck_syscall`; `_start` = `xor %rbp; call ck_entry; mov %rax,%rdi; mov $231,%rax; syscall`; `ck_syscall` shifts SysV→syscall regs, 4th arg `%r10`, 7th param `a6` from `8(%rsp)`; `.note.GNU-stack` non-exec). `ck_driver/build.rs` assembles it (`cc -c`) into the profile target dir beside `libck_rt.a`; `link::find_crt` locates it like `find_floor_lib`; `deploy.sh` installs it to `~/.local/libexec`. The **`fn main` vehicle** (empty body) emits a new `ck_entry` (`ck_lower::codegen::freestanding::emit_fn_main_object_freestanding`, non-PIC ISA, exported `ck_entry() -> i64` returning 0, **no** `ck_rt`/boot/exit symbol) and links `cc -nostdlib -static -no-pie <obj> ck_start.o` (`link::link_executable_freestanding_at`). Staged per-body via `compile::LinkMode` (`Freestanding` for an empty `fn main`, `LibcFloor` for effectful bodies + actors + tests — unchanged until FS8). **`-no-pie` decision:** a default-PIE static `-nostdlib` binary has a different entry ABI and will not start; `-no-pie` + non-PIC object gives the simplest working static ELF (verified in the container). Reporter now prints `binary size: <N> bytes` for `ckc run`/`ckc test`. | ✅ `tests/corpus/freestanding_main` (`mod Main / fn main() -> Unit {}`) → static ELF: **empty `NEEDED`**, **`nm -u` empty**, **no `ck_rt`/`printf`/`malloc`/`__libc` symbols**, **4848 bytes** (vs the ~2.1 MB libc floor), **exits 0** in Alpine. Gate `ck_driver/tests/freestanding_main_run.rs` (`empty_fn_main_links_freestanding_and_exits_zero`) asserts all five; registered in `corpus.rs::RUNTIME_TESTED`. |

### Phase FS-2 — stdout via a real CkLang `Log` provider

| Slice | Lands | Promotes into `stdlib/` | Done when |
|---|---|---|---|
| **FS2 · `Sys::write` syscall intrinsic** ✅ **DONE** | added the **per-OS syscall table** `syscall_spec(module, op) -> Option<SyscallSpec>` beside `intrinsic_target` (`ck_lower::codegen::resolution`; `SyscallSpec { nr }`, `("Sys","write") → 1`, keyed by the registered `(module,op)` name — the OTHER leaf kind from `ck_rt` symbols); registered `Sys::write` in the `ck_resolve` intrinsics registry (E0309). Extended `emit_fn_main_object_freestanding` (+ a new `fn_main_is_freestanding` routing predicate) to handle a body of **syscall-leaf calls with literal args**: the `String` literal's bytes are a **rodata** data object (`declare_anonymous_data` read-only, reusing `strings::emit_string`), its address + compile-time `iconst` length are `(ptr,len)`, and `ck_syscall` is an **imported** function so the emitted `call ck_syscall(1 /*write nr*/, fd, ptr, len)` resolves from `ck_start.o`. Driver routes such a `fn main` to `LinkMode::Freestanding` (`ck_lower ↛ ck_resolve` held — `IntrinsicTargets` threaded down; syscall number stays in `ck_lower`). Param named `buf` not `data` (the latter is the `data` type-decl keyword). | **Promotes: `Sys.ck` + `Sys.ckh`** (header+impl pair like `Memory`, so the non-provider intrinsic `fn` is public across modules; `fn write(fd: Int, buf: String) -> Unit`) | ✅ `tests/corpus/freestanding_write` (`fn main() -> Unit { Sys::write(1, "ck writes\n") }`) → static ELF that prints exactly `ck writes\n` to stdout, **exit 0**, **empty NEEDED** (no dynamic section), **`nm -u` empty**, **no `ck_rt`/`printf`/`malloc`/`__libc` symbols**, **9000 bytes**. Gate `ck_driver/tests/freestanding_write_run.rs`; registered in `corpus.rs::RUNTIME_TESTED`; reconciled against the **live** `stdlib/` (`corpus.rs::LIVE_STDLIB_APPS`). |
| **FS3 · CkLang `StdoutLog` provider** ✅ **DONE** | rewrote `StdoutLog.ck`'s six `= intrinsic` ops into **real CkLang** (`fn info(msg) { Sys::write(1, msg) }`, the raw message — the formatted `[INFO] ` prefix needs `String::concat`, out of scope). **Shared-emit refactor:** the syscall-leaf emit moved from the freestanding-only module into the shared intrinsic-call site (`ck_lower::codegen::call::emit_intrinsic_call` now checks `syscall_spec` before `intrinsic_target` and emits `call ck_syscall(nr, …)` — one path whether reached from `ck_entry`, a user fn, or an actor). `emit_fn_main_object_freestanding` now REUSES `user_fn::emit_user_fns` + `emit_effect` (thin fork: only the `ck_entry` wrapper + `-nostdlib` link are freestanding-specific). The driver lowers each dispatched **CkLang** provider fn cross-module as a user fn (`compile/fn_main.rs::lower_dispatched_providers`; providers still `= intrinsic` are filtered — the libc path is unchanged). **`LinkMode` predicate** made durable: `fn_main_is_freestanding(body, user_fns, dispatch, intrinsics)` = *freestanding iff every reachable intrinsic leaf is a syscall leaf, none a `ck_rt` symbol* (walks the entry + every provider/user body). | **Promotes: `Log.ck` + `Log.ckh` + `StdoutLog.ck`** into the **live** `stdlib/`. **`String.ck`/`Bytes.ck` stayed in `stdlib_old`** — the freestanding `Log::info(literal)` path needs neither (`String` is a builtin; FS2 proved it resolves with no `String.ck`), and both carry `ck_rt`-backed `= intrinsic` bodies that would not lower freestanding. The doc's `String.ck`/`Bytes.ck` promotion is thus aspirational for FS3. **NOTE (moves-vs-copies exception):** `Log`/`StdoutLog` live in BOTH dirs during the two-link-mode transition — `stdlib_old` keeps the `= intrinsic` `StdoutLog` (+ `Log`) the ~20 libc apps + `ckc test` need (the libc link has no `ck_syscall`), while `stdlib/` holds the CkLang forms. The corpus reconcile treats the live `stdlib` as its own self-closure (no `stdlib_old` injection) to avoid the E0602/E0501 collision. `stdlib_old` empties at FS8. | ✅ `tests/corpus/freestanding_log` (`fn main() -> Unit effect Log { Log::info("Hello, world") }`) → static ELF that prints exactly `Hello, world`, **exit 0**, **empty NEEDED**, **`nm -u` empty**, **no `ck_rt`/`printf`/`malloc`/`__libc` symbols**, **9040 bytes** (symbols: `ck_entry`, `ck_syscall` from `ck_start.o`, `ck_user_fn_2` = `StdoutLog::info`). Gate `ck_driver/tests/freestanding_log_run.rs`; in `corpus.rs::RUNTIME_TESTED` + `LIVE_STDLIB_APPS`. |

> Note: FS2/FS3 handle **static string literals only** — a literal's `(ptr,len)`
> is known at compile time and needs no allocation. Runtime `String`
> *construction* needs the arena (FS5); the *formatted* `StdoutLog` (level prefix
> `[INFO] ` + `msg` + `"\n"`) also needs `String::concat`, which is P2_5 gap **I**
> (operators → declared traits). FS3 writes the raw message; the formatted
> provider rides the operators arc, not this cascade.

### Phase FS-3 — the floor in CkLang, up to the `helloWorld` corpus

Ports `ck_rt`'s Rust logic to CkLang over syscalls so the **actor** path goes
freestanding. `Memory` (FS4) and the supervisor (FS7) are each split so no slice
carries more than one responsibility.

| Slice | Lands | Promotes into `stdlib/` | Done when |
|---|---|---|---|
| **FS4 · Memory floor** ✅ **DONE** *(MERGED FS4a+FS4b, owner 2026-07-01)* | machine-op leaves `load`/`store`/`handle_at`/`size_of` (single Cranelift IR ops per §2 — `load`/`store`/`iadd`/`iconst` — the THIRD leaf kind in the shared `ck_lower::codegen::call`, beside `intrinsic_target` and `syscall_spec`) **+** `Memory::os_acquire`/`os_release` → `mmap`(9)/`munmap`(11) via `ck_syscall`. **Turbofish→width map:** the driver reads each `Memory::{load,store,handle_at,size_of}::<T>` call's turbofish off the CST (new `ck_types::read_call_turbofish_type`), lifts `T`, and threads a `MemTypes` map (keyed by callee **span** — an `ExprId` is per-body, this spans `main`+its user fns) down to codegen like `VariantTags` (`ck_lower ↛ ck_resolve` held; `load<T>` reads `T`'s Cranelift type, `size_of<T>` its width via `record.rs::value_width`). **mmap/munmap marshalling:** `os_acquire(bytes)` = `ck_syscall(9, addr=0, len=bytes, prot=3, flags=0x22, fd=-1, off=0)` (anon private rw — the constants are per-OS-table facts, not `.ck`); `os_release(region, bytes)` = `ck_syscall(11, region, bytes)` pass-through. **One `ck_syscall` arity:** every syscall leaf now declares the trampoline with the fixed 7 params (`nr`+6), zero-padding unused slots (Cranelift needs one signature per symbol; the kernel ignores extra slots) — FS2's `write` re-lowers under this unchanged. **`-> Int` entry:** `emit_fn_main_object_freestanding` emits an `-> Int` main's body as a value and returns it (the crt `_start` forwards it to `exit_group`); needed **value-returning user fns** (`roundtrip -> Int`) — `UserFn` gained a `ret` type, `emit_user_call_value`, and `abi_types` maps a floor newtype handle (`Region`/`Handle`, a nominal/`Unknown`) to one pointer word. **Errno (§6.3):** SUCCESS path fully implemented; `mmap`'s raw `i64` result is returned as-is — a `-errno` (in `-4095..-1`) is an invalid address, and the rich OOM upcall (`Panic::raise`/R11) is an explicitly-**deferred FS9 gap** (detecting `-errno` + a nonzero exit needs an `if`/branch = R2), not faked. **Round-trip without `let`:** the region is an **S1 fn parameter** (`roundtrip(r: Region)`), so both `handle_at(r,0)` recomputations resolve to the SAME address. `munmap` is exercised by a leading `os_release(os_acquire(64), 64)` statement (a faulting munmap would abort before the tail → exit ≠ 42); a fuller release-after-observe needs R2. | `Memory.ck` (+ `.ckh`, with `os_release` added) — promoted into `stdlib/` **and kept (identical) in `stdlib_old`** because `Buffer`/`StringBuf`/`Arena` there still consume `Memory::*` (a dual presence like Log/StdoutLog, not a clean single-consumer move) | ✅ `tests/corpus/freestanding_mem` (`fn main() -> Int`) → static ELF: **exit 42** (== the stored value), **empty NEEDED**, **`nm -u` empty**, **no `ck_rt`/libc symbols**, **5072 bytes**; verified `movq $0x2a,(%rdi)` (store) + `mov (%rdi),%rax` (load) + one `syscall` (in the trampoline only). Gate `ck_driver/tests/freestanding_mem_run.rs`; in `corpus.rs::RUNTIME_TESTED` + `LIVE_STDLIB_APPS` |
| **FS5.0 · compile-time arena-size calculation** *(owner add 2026-07-01, pays the M1 debt — ✅ LANDED 2026-07-01, composition core + function-frame sizing; recursion/mailbox/closure sizing + top-level per-actor assembly split to FS5.1)* | the compiler statically CALCULATES an actor's arena size from its reachable **bounded** types per `docs/impl/memory-model/arenas.md` (`per_actor = state region + concurrent_entries×call_stack + mailbox`; record = Σ fields, variant = max cases + tag, bounded `List<T,N>` = N×stride, scalars fixed). Honesty rule: an **unbounded** type (bare `String`, `List<T>` sans `N`) is reported **unbounded**, never a fake number. **Correctness is the point — exhaustive unit tests** (every type kind, sum/max composition, nesting, bounds, unbounded flagging, edge cases). Output: a per-actor size map the driver consumes. No new runtime behavior; gate = the unit tests. | (compiler analysis, no stdlib unit) | **Landed.** Calc lives in **`ck_types::arena_size`** (`crates/ck_types/src/arena_size/`). API: `type_size(&Ty, &impl TypeLayout) -> TypeSize { bounded_bytes, unbounded: Vec<UnboundedComponent{path, ty, reason}> }` (the composition core); `frame_size(&[Ty], …)` = Σ locals (a fn frame); `arena_size(state_fields, call_chain, …) -> ArenaSize { state_bytes, call_stack: CallStack{frame_bytes, recursion_depth=1}, mailbox: Mailbox{max_messages=0, message_size=0}, unbounded }` — recursion_depth / mailbox are **named factors** FS5.1 fills. Driver-consumable adapter `InternerLayout` reads `Interner` + `FieldTypeTable` + `PayloadTypeTable` (ck_lower stays independent — driver threads the number down if codegen ever needs it). **Bounded/unbounded split**: bare `String` = 16-byte handle **bounded** + `StringContent` unbounded; `List<T>` sans `N` = 8-byte handle + `ListWithoutBound`; `Ty::Unknown`/`Var`/`Fn`/`Error`/named-payload-variant/recursive-type all reported unbounded, never guessed. Widths reconciled with `ck_lower::codegen::record::value_width` (Int=8, String handle=16, tag=8, list handle=8; calc *adds* the `N×stride` out-of-line buffer). **77 exhaustive unit tests.** Reconcile invariant: calculated `bounded_bytes ≥` runtime `ArenaHighWater` for a fully-bounded actor (greeter uses bare `String` → reports unbounded, not a clean target until `String<N>`). **FS5.1** (follow-up) owns declared recursion-depth, `send`/`Mailbox<Msg,N>`, closure/free-var capture, the deepest-chain call-graph traversal, and the per-actor assembly wiring. |
| **FS5.1 · arena assembly** *(split from FS5.0, owner 2026-07-01 — ✅ LANDED 2026-07-01)* | the per-actor "arena = entire size of everything" assembly on top of FS5.0's core: **body-allocation analysis** (each fn's arena footprint = Σ of the values it allocates — records, list buffers, String concats — "each method, when it allocates a variable, we keep space for it"), the **deepest reachable call-chain** traversal (non-recursive; recursion_depth stays 1 — recursion is FS5.2), **mailbox** (`max_messages × message_size`) and **free-var/closure capture** sizing (front-end has no `send`/lambdas yet → **synthetic-input** tests + documented not-wired gap, never faked), and the top-level `per_actor = state + concurrent_entries×call_stack + mailbox` wired to real corpus actors (a driver query FS5's `--mem` consumes). Recursion SKIPPED here (owner) → FS5.2. | (compiler analysis, no stdlib unit) | **Landed.** **Body-allocation analysis** = **`ck_lower::arena::frame_alloc_footprint(&Body, &impl TypeLayout) -> TypeSize`** (ck_lower owns the Floor IR walk, depends on ck_types): counts exactly the codegen allocation sites — `Record` (static-frame record, `codegen::record`), `List` (arena buffer, `codegen::list`), and a `String`-typed `+` concat (`ck_rt_alloc`, `codegen::concat`); a literal / param-ref / scalar `Int` `+` / projection / index-read / bare call is **not** an allocation. Size = the node's `type_of` size; on the run path (empty `TypeckResults`) an allocation with no computed type is reported **unbounded** (new `UnboundedReason::UntypedAllocation`) — conservative, never guessed. **Deepest chain** = pure `ck_types::deepest_chain(&CallGraph, entry) -> TypeSize`: max-path Σ of `bounded_bytes` (a stack holds one active chain), unbounded collected graph-wide (any reachable unbounded ⇒ actor unbounded), DAG-only (a cycle → `Recursive`, never a loop). **Mailbox** (`Mailbox::bytes`) + **capture** (`ck_types::capture_size`) = synthetic plumbing only (no `send`/lambdas in the front-end) — clearly-labelled SYNTHETIC tests + documented not-wired gap. **Per-actor query** = `ck_driver::compile::actor_arena_size(app_root, stdlib_root) -> ArenaSize` (mirrors the actor-emit path; discovers the entry actor + transitive user fns via `collect_user_fns`/`user_callees`, sizes each frame, `assemble_arena(state, stack, mailbox)`; state=0 no corpus `with`-state, mailbox=0, recursion_depth=1). **Real-actor results:** helloWorld = fully-bounded **0 bytes** (its only string is a `.rodata` literal, not an arena allocation); greeter = bounded 0 **+ unbounded** (its `greet` body's `"Hi, " + name` concat, `UntypedAllocation` on the run path), path-tagged `stack.…`. **Tests: 116 combined arena tests** — 97 in `ck_types::arena_size` (77 FS5.0 + 20 FS5.1: mailbox/capture synthetic, deepest-chain incl. the max-path-vs-sum distinguisher + cycle + diamond, `assemble_arena`), 16 in `ck_lower::arena` (record/list/concat/none, typed-vs-untyped, Int-add-is-not-alloc, literal-is-not-alloc), 3 driver real-actor queries. Files split (R3): `arena_size/{mod,assembly}.rs` + `tests/{mod,interner,assembly}.rs`; `ck_lower/src/arena.rs` + `arena/tests.rs`; `ck_driver/src/compile/mem.rs` + `tests/arena_query_run.rs`. Additive to FS5.0 (made `TypeSize::combine` pub, added `TypeSize::unbounded_component`, `UntypedAllocation`). Gaps: recursion → FS5.2; typed run-path sizing → when the actor path threads real `TypeckResults`. |
| **FS5.2 · `fn rec<N>` recursion** *(owner 2026-07-01: "extremely important but needs special care" — ✅ LANDED 2026-07-01)* | the owner-decided `fn rec<N> name(...)` recursion-depth marker end to end — **parser** (rec<N> between `fn` and name), **resolver/typecheck** (call-graph cycle analysis: every cycle must contain a rec-declared fn, else a clear compile error), and **arena sizing** (rec<N> reserves **N+1 frames**; fills FS5.0's `recursion_depth` + FS5.1's `call_stack` term = frame × (N+1)). Runtime overflow → `Panic::raise(StackOverflow)` (deferred to FS9 if Panic isn't freestanding yet — documented, not faked). Special care + great tests (parser, cycle-detection direct/mutual/transitive, exact-byte depth×frame: `fib rec<10>` ⇒ 11 frames). | (language feature; no stdlib unit) | **Landed.** **Parser:** hard keyword `rec` (`ck_lex`) + a `RecBound` CST node (`rec < IntLit >`) parsed in a new slot between `fn` and the name (`ck_parser::fn_decl`), read back by `ck_syntax::FnDecl::recursion_depth` / `rec_keyword_span`; malformed markers → E0120/E0121/E0122. **Cycle analysis:** pure Tarjan-SCC `ck_types::analyze_recursion` (name-free, exactly unit-tested) → every recursive cycle must declare a bound (**E0901**), a `rec<N>` on a non-recursive fn is **E0902** (no-warnings → hard error); wired per-module in `ck_driver::compile::recursion` off name-resolution (the full surface incl. `match`, so a self-call inside a match arm is seen without R2), enforced in `compile_project_object`. Cross-module cycles are already impossible (module cycle ⇒ E0601), so the check is intra-module. **Arena sizing:** `CallNode.recursion_depth` + `ck_types::deepest_chain_rec` (SCC-condensation longest path; a recursive SCC reserves `(Σ member frames) × (max N + 1)`, max rule documented for differing bounds). **Tests: 10 parser, 14 cycle-analysis (`ck_types::recursion`), 10 arena-rec-sizing exact-byte (`deepest_chain_rec`), 6 driver end-to-end** (fib bound-declared → clean + sizes to 8×11=88 exact; unbounded self/mutual/transitive → E0901; bounded mutual → clean; spurious → E0902). **Frame model** (documented design point): recursion multiplies the *activation record* = the fn's parameter slots (the run-path honest lower bound; body-local types aren't computed without `TypeckResults`), distinct from FS5.1's arena-allocation footprint. Runtime overflow trap = FS9; **recursion EXECUTION gated at MA1.3 (2026-07-03)** — `tests/corpus/fib_runs` runs `rec<10> fib(10)` → exit 55 freestanding (`fib_runs_run.rs`); it was a gate, not a feature. | `fn rec<10> fib(...)` parses, type-checks (cycle bound-checked), sizes to 11 frames, and (since MA1.3) EXECUTES; a recursive cycle with no bound is a compile error |
| **FS5 · `stdlib::Arena`** *(the `Arena.ck` half ✅ **FS5-Arena** landed 2026-07-02 — HALVED HONESTLY: freestanding flipped, libc `ck_rt_alloc` retirement → FS8; the `--mem` print-flag half ✅ **FS5-mem** landed 2026-07-02)* | the bump arena (`Arena.ck`) over `Memory`; retire `ck_rt_alloc`. **+ `--mem` report flag** (owner add): `ckc run`/`ckc test` print each actor's FS5.0/5.1-calculated arena size beside the runtime-measured `ArenaHighWater`. | **`Arena.ck` PROMOTED into the live `stdlib/`** — real lowered CkLang, not the `stdlib_old` sketch: generic-free bootstrap shape (`install()` = `os_acquire(65536)` + two header stores [word 0 cursor, word 1 capacity]; `alloc(arena, bytes)` = header loads + bound-check `match` → `bump` or a REAL `Panic::raise(OutOfMemory::Exhausted, …)`; `bump` = cursor store + `handle_at`). `Alloc.ck` never promotes — the compiler's `Alloc` primitive IS the call site. | allocation via the CkLang arena works freestanding; runtime `String` construction now possible; `--mem` prints per-actor calculated size vs measured high-water | **✅ FS5-Arena landed (the honest HALF: freestanding flipped, libc scheduled → FS8).** Seam wiring: the driver locates `Arena::{alloc, install}` in the closure (`compile/arena.rs`; absent from `stdlib_old`, so every libc path lowers bit-identically) and arms `ck_lower::ArenaFacts`; the pass (`lower/alloc_lower.rs`) desugars every arena allocation into `Load(ArenaSlot)` (the one writable pointer word `ck_arena_cell` — the `ck_mock_state_*`/`ck_raise_cell` precedent, the SINGLE-ACTOR INTERIM the FS7a supervisor will own per-actor) + an ordinary `Call(Arena::alloc)` + the LC10 post-call raise check; `Arena.ck` lowers cross-module through the generalized FS3 provider fixpoint (per-module raise facts; per-module `Memory` turbofish widths merged into the span-keyed FS4 map); the freestanding `ck_entry` calls `Arena::install()` and stores the region base into the cell before the body runs — **only when the program actually allocates**, so every non-allocating freestanding binary stays BYTE-IDENTICAL (4 848 / 9 000 / 9 040 / 5 072 / 8 992 / 4 912 / 5 024). `ck_rt_alloc` is OFF the freestanding path (gates assert no `ck_rt` symbol) **but alive on the libc paths on purpose** — their `ArenaHighWater`/`ArenaReclaimed` events measure ck_rt's Rust arena, and flipping early would falsify the meta stream; that half dies wholesale at FS8. Bounded-everything bootstrap: ONE fixed 65536-byte region, raise-on-exhaust (growth/chaining = a later slice). Gates: `freestanding_concat` (**the headline — first runtime String construction freestanding**: `"Hi, " + "ck"` → prints `Hi, ck`, exit 0, **9 584 B**, empty NEEDED, `nm -u` empty, `ck_arena_cell` present, no `ck_rt`/libc symbols) + `arena_oom` (12 runtime String doublings exhaust the region → `Arena.ck`'s raise propagates untrapped to the entry boundary → stderr `OutOfMemory::Exhausted: <hint>`, **exit 101**, empty stdout — the raise BROKE the stack), both `RUNTIME_TESTED` with `*_run.rs` gates; every prior `*_run.rs` + corpus green, greeter run/test/`--mem` byte-identical. **✅ FS5-mem landed (print only, NOT reconcile-gated).** `--mem` on `ckc run`/`ckc test` (parsed in `ck_driver::lib`, threaded to the run/test orchestration) prints, to **stderr** via `progress::arena_report`, the entry actor's **calculated** per-actor arena (the existing `compile::actor_arena_size` query — no re-implementation of sizing) beside the **measured** `ArenaHighWater` read off this run's meta stream (`run::measured_high_water[_in]`). Honest by construction: an unbounded calculated size is printed AS unbounded (every component's region-tagged path + reason), never a fabricated number; the report explicitly states it is print-only and is **NOT** gated on `calculated ≥ measured` (unmeetable on real corpus apps today — §9.4/§9.5). Real output — helloWorld: `arena (calculated): 0 bytes bounded … (fully bounded)` + `arena (measured high-water): 0 bytes`; greeter: `arena (calculated): 0 bytes bounded` + `unbounded (1): … stack.call.1.concat String (UntypedAllocation)` + `arena (measured high-water): 9 bytes`. Gate `ck_driver/tests/mem_report_run.rs` (`ckc run greeter --mem` end-to-end, asserts presence + honesty, never `calculated ≥ measured`) + 4 `progress` unit tests over the pure renderer. A single-file `ckc run` prints a clear "no actor to size" note. |
| **FS6 · meta emit over syscalls** ✅ *(2026-07-02)* | `Sys::openat`(257) + `Sys::write_bytes`(1 over a raw `Region`) added to the per-OS table + `ck_resolve` intrinsics registry; the length-prefixed `MetaEvent` framing that was `ck_rt::wire::frame` in Rust is now **lowered CkLang** (`Meta.ck`): `Meta::crashed(actor_id)` `openat`s the run's `meta.stream` (relative path against the container CWD — a new `docker exec -w`, since freestanding has no `getenv`), frames one `ActorCrashed` record (wire tag 10) into an `mmap`'d region with **`Memory::store::<Int>` word writes in strictly-increasing offset order** (the honest word-store encoding — no narrow-store primitive needed; each store's low bytes are the field, its zero high bytes overwritten by the next; `MAP_ANONYMOUS` zero-fill covers the skipped-zero fields), then one `Sys::write_bytes`. **Driver:** the `fn main` path now lowers **cross-module direct callees** (`Meta::crashed`) through the same fixpoint the dispatched providers ride, and marks a target `done` only after a successful lowering so a bodiless `.ckh` header decl no longer shadows its `.ck` impl body. **Timestamp `0`** (unstamped — the host reader already treats `0` as "no clock", so it is UNCHANGED; no `clock_gettime` marshalling this slice). | **Promotes: `Meta.ck` + `Meta.ckh`** (+ the `Sys::openat`/`Sys::write_bytes` additions) into the live `stdlib/`. **API-shape note (LC5 residue):** the surface is a **per-event emit fn** (`fn crashed(actor_id: Int)`), NOT one `emit(event: MetaEvent)` — the `MetaEvent` union IS the wire format (tag byte + field encoding), not the CkLang signature; the union ABI is a later (multi-actor) slice. | ✅ `tests/corpus/freestanding_crash_meta` (`fn main { Meta::crashed(7) }`) → a **9 040-byte** freestanding static ELF (empty NEEDED, `nm -u` empty, no `ck_rt`/libc symbols) that emits an `ActorCrashed` record the host decodes with the UNCHANGED reader (`ck_driver::meta` / `ck_rt::wire::read_record`): actor `7`, site `{start:1, end:2}`, bit-compatible. Gate `ck_driver/tests/freestanding_crash_meta_run.rs`; `RUNTIME_TESTED` + `LIVE_STDLIB_APPS`. **Residue (honest, deferred):** `error`/`hint` strings ship EMPTY (a runtime String→region byte copy the surface cannot yet spell); the emit is ONE `Meta::crashed` call in a normal `fn main`, NOT yet wired into the LC10 crash SINK (`ck_codegen::raise` still writes stderr — its interim note stands; FS6 supplies the `Meta.ck` path a later slice wires it to). |
| **FS7a · single-actor lifecycle** ✅ **DONE** *(2026-07-02 — program-substrate half only; lifecycle/arena META EVENTS → FS7b)* | spawn → run → despawn + arena install/reclaim (the program-substrate half of `ck_rt_run_actor`) in CkLang. **`Supervisor.ck`** (live `stdlib/`): `fn run(behavior: Int)` = `Arena::install()` → `adopt(arena)` (write the current-arena cell) → `defer Memory::os_release(arena, capacity)` + `defer evict()` (teardown on BOTH exits, LC10 — the crash path reclaims too; capacity read back from the region's own header word 1, never a duplicated size constant) → `dispatch(behavior)`. **Behavior-passing design, stated honestly:** a fn-typed surface value is LC8's, so `behavior` is an OPAQUE `Int` handle — the compiler passes the hoisted spawn body's `FuncAddr`, and the three `= intrinsic` fns are pass-desugared special forms (`ck_lower::lower::supervisor_lower`, the documented `Alloc`→`Call(Arena::alloc)` precedent; driver-armed `SupervisorFacts`, the `ArenaFacts` twin): `dispatch(b)` → LC7 `CallIndirect(b, () -> Unit)` **+ the sanctioned post-call raise check** (a behavior may raise — a crash still runs the defers and reports at the entry boundary, exit 101), `adopt(r)`/`evict()` → a `Store` on `ck_arena_cell`. **Zero codegen change** — the desugared IR is exactly what LC7/FS5 already emit (one `emit_arg` arm added: a `FuncAddr` argument is one word). **Entry/link:** `compile/supervisor.rs` — an `actor` app whose closure ships the live `Supervisor.ck` (+`Arena.ck`) hoists its spawn body as an ordinary emitted user fn under a driver-minted `FnId` and emits a synthetic `ck_entry` Floor body `Supervisor::run(FuncAddr(behavior))` through `emit_fn_main_object_freestanding` (entry-prologue install GONE on this path — `run()` owns the whole arena lifecycle) → `LinkMode::Freestanding`. **The opt-in is the stdlib**: `stdlib_old` (the default) has no `Supervisor`, so the libc actor path + its full event stream are bit-identical; the `fn_main_is_freestanding` predicate still falls back (an `Assert::*` in a spawn body keeps libc). **`Arena.ckh` added** (was promised by Arena.ck's header comment, never existed): `install`/`alloc` public across modules — `Supervisor::run`'s `Arena::install()` call was E0302-private without it; `bump` stays private. | `Supervisor.ck` **+ `Arena.ckh`** | ✅ `tests/corpus/freestanding_actor` (a trivial `actor Main` whose spawn RUNTIME-concats + `Sys::write`s — the allocation proves install/adopt preceded the behavior) → static ELF: prints `actor ran`, **exit 0**, **empty NEEDED**, **`nm -u` empty**, **no `ck_rt`/libc symbols** (`ck_rt_run_actor` OFF this path), `ck_arena_cell` present, **9 592 B**; disassembly carries `mmap`(9) AND `munmap`(11) immediates, and the munmap is on `run()`'s straight-line path between the dispatch that printed and the return that exited 0 — install AND wholesale reclaim both executed. Gate `ck_driver/tests/freestanding_actor_run.rs` (+ a second test pinning the CRASH interim: `raise_crash --stdlib stdlib` → stderr `CrashErr::Boom: <hint>`, exit 101, empty stdout, defers run — NO meta events until FS7b; the 6-event LIBC crash stream stays gated by `raise_crash_run.rs`, repointed at `stdlib_old` since the live-stdlib actor path is now freestanding) + 3 `ck_lower` desugar goldens (`lowering_supervisor.rs`); in `RUNTIME_TESTED` + `LIVE_STDLIB_APPS`. Bonus observed: `helloWorld --stdlib stdlib` now runs freestanding (9 360 B). |
| **FS7b · lifecycle meta events** ✅ *(2026-07-02)* | the meta-substrate half: the freestanding actor's lifecycle + arena events, emitted by the lowered CkLang `Supervisor.ck` through `Meta.ck` — **shape-identical to the libc actor's stream** (the plural-lowerings meta-stream diff, gated). **`Meta.ck` grew the per-event emit fns** (the FS6 word-store framing, each self-contained): `spawned_root()` / `spawned(actor, parent)` (tag 0; `kind` ships EMPTY — declared residue, no String→region copy yet), `despawned(actor, reason)` (tag 1; wire reason codes inlined), `arena_high_water(actor, bytes)` (tag 8; the bytes word is the wire's one u64 — one exact word store), `arena_reclaimed(actor)` (tag 9), and `crashed_at(actor, file, start, end)` (tag 10 with a REAL site span; `crashed(actor)` now delegates to it with FS6's synthetic `{0,1,2}`). **fd design (chosen, documented):** per-emit `openat` with `O_APPEND` — per-emit opens compose into one ordered stream; the deferred `ck_meta_fd_cell` stays deferred (it needs a second writable cell + new special forms; the single-actor run has ≤7 events). Each emit releases its scratch region (`os_release`); the per-emit fd is a documented bounded leak (no `close` leaf yet; closed at MA1.0, 2026-07-03 — `Sys::close`(3)). **`Supervisor.ck` emits them:** `run()` = spawn pair → install/adopt → `defer teardown(arena, capacity)` → dispatch; `teardown` reads the **high water off the region's own header** (cursor − 16 — the bump arena never frees, so the teardown cursor IS the measured peak), emits the exit's despawn pair, the high-water, then evict + wholesale release + the reclaim event — the libc floor's exact order on BOTH exits (LC10: the propagation walk runs the teardown on the crash path too). **Crash-vs-normal + the real site ride ONE new special form**: `Supervisor::raise_word(offset)` (`= intrinsic`, E0309-registered) desugars to `Load(RaiseSlot, offset)` — a compile-time-constant, word-aligned, in-layout offset only (else an honest `SupervisorShape` error): offset 0 = the pending tag (0 = clean exit), 40/48/56 = the raise site's file/start/end, so the freestanding `ActorCrashed` carries the REAL raise span. Zero codegen change (the raise-cell `Load` is LC10's). **Actor ids** stay the libc pair (root 0, child 1), inlined constants the multi-actor phase parameterizes. **The FS7a scope edge closed:** the actor path's spawn-body/provider cross-module direct callees now compose through the same `cross_module_callees` the `fn main` path got in FS6 (`Supervisor::run` → `Meta::*` rides the fixpoint's transitive queue). | (extends `Supervisor.ck` + `Meta.ck`/`Meta.ckh`) | ✅ `freestanding_actor` emits the full 5-event stream, host-decoded by the UNCHANGED reader and asserted **field by field** (root spawn → child spawn parented to 0 → `Despawned{Normal}` → `ArenaHighWater{bytes>0}` — the behavior's concat measured off the header — → `ArenaReclaimed`), **shape-diffed equal to libc `helloWorld`'s event-type sequence**; the crash twin (`raise_crash --stdlib stdlib`) emits the 6-event libc crash ordering (`ActorCrashed` with the REAL raise-site span + empty error/hint residue → `Despawned{Crashed}` → the two arena events) while keeping stderr + exit 101. Gate `ck_driver/tests/freestanding_actor_events_run.rs` (3 tests) + 2 new `ck_lower` `raise_word` goldens; all prior gates green (libc paths byte-identical — `stdlib_old` has no `Supervisor`/`Meta` fns to arm). Residue (honest): `kind`/`error`/`hint` strings EMPTY, timestamps 0 (unstamped), per-emit fd not closed (closed at MA1.0, 2026-07-03); `Memory::load/store::<u8>` NOT added — a byte width alone cannot copy a String (no loop construct freestanding), so the copy stays one honest later slice. |
| **FS-test · the test floor in CkLang** ✅ **DONE** *(2026-07-02; owner add, `plan.md` row 12: `ckc test` must NOT rely on `ck_rt` — a divergent test link path is refused)* | **The test floor is real lowered CkLang in the live `stdlib/`.** `Test.ck`: `run_one(actor_id, name, behavior)` — one supervised sequential run per `test fn` (fresh `Arena::install` adopted via `Supervisor::adopt` — the FS7a special forms COMPOSED via the new `Supervisor.ckh`, not duplicated — `Meta::test_started` with the REAL name, `Supervisor::dispatch`, verdict off the per-test failed flag, evict + wholesale release; NO lifecycle/arena events — the libc `ck_rt_run_test`'s exact stream); per-test state = two `os_acquire`d regions armed into the two-word `ck_test_cell` by four new `= intrinsic` cell forms (`arm`/`head`/`entries`/`disarm`, pass-desugared — E0309-registered, no codegen target). `Assert.ck`: `soft_check(passed: Int, text, hint, site 3×Int)` — the codegen assert tier's retargeted sink (the tier still evaluates predicates + materializes source text/site; ONLY the observation call swaps off `ck_rt_assert_check`, the `Alloc`→`Arena::alloc` precedent — module fns deliberately NOT named `check`/`equal`, which would shadow the ambient ops in path narrowing): emits `AssertEvaluated` (real predicate + hint), and on failure sets the flag + appends one wire-encoded `FailedAssert` entry, then RETURNS (soft). `Meta.ck` grew `test_started`/`test_passed`/`assert_evaluated` + the TWO string forms `str_len`/`append_str` (`= intrinsic`, pass-desugared to the LC4 `StrPair` split / CFG byte-copy loop — the String→region copy the FS6/FS7b residue declared missing NOW EXISTS). Driver: `compile_tests_object` returns its link mode; the freestanding attempt (`compile/testfloor.rs`) arms `TestFacts` + the FS5/FS7a facts, hoists each test body as a behavior fn, synthesizes the `Test::run_one`-per-test entry (summed failure flags = suite exit), and emits via `ck_codegen::emit_tests_object_freestanding` (non-PIC, mock regions + op fns shared exactly as libc's). **Mocks freestanding:** the codegen-tier mock allocations (region init, list buffers, `.append` copy-grow, a residual `Alloc`) retarget to `Arena::alloc` over `ck_arena_cell` when armed, and `memcpy`/`memcmp` swap for CFG byte loops — the E3–E5 global-handle machinery stays codegen-owned (compiled INTO the binary). | **Promotes: `Test.ck` + `Test.ckh` + `Assert.ck` (+ `Supervisor.ckh`)** into the **live** `stdlib/` | ✅ Gate `freestanding_test_run.rs`: `ckc test soft_asserts --stdlib stdlib` → **10 136 B** freestanding ELF (empty NEEDED, `nm -u` empty, no `ck_rt`/`memcpy`/`memcmp`/libc symbols), suite exit 1 (failing direction preserved), stream EVENT-IDENTICAL to the libc run **including the failed-assert list** (`TestFailed { failed: [1 == 2 — one should not equal two] }`; normalized only on the site `FileId` — a closure-composition artifact — timestamps 0 per the FS6 law); **the greeter**: `ckc test greeter --stdlib stdlib` → `greet_uses_the_name ... ok`, exit 0, **14 944 B** freestanding, the `Log` mock's state region + `List<LogLine>` append working over `Arena.ck`, `String ==` via the byte loop, stream event-identical. Every libc test gate green unchanged. |
| **FS8 · flip ALL entry paths + run the corpus** ✅ **SESSION STOP REACHED** *(2026-07-02)* | **every** entry path — `fn main` (project AND single-file, incl. the `-> Int` literal entry), actor, **and `ckc test`** — links `-nostdlib + ck_start.o`, ONE link mode (`LinkMode`, `find_floor_lib`, and the `cc -static + libck_rt.a` link fn deleted); **the Rust `ck_rt` crate is DELETED** (workspace member + ~2 300 LoC) with `libck_rt.a` (build + deploy.sh) and **`tests/corpus/stdlib_old/`** (23 files); the default stdlib is `tests/corpus/stdlib` everywhere (`default_stdlib`, deploy.sh launcher). Host-side wire DECODING relocated to the new tiny **`ck_wire`** crate (event model + codec; the write half kept as the executable wire spec its round-trip tests pin) — plan.md §1's "Rust compiles" includes reading observability. The libc twins live on as **checked-in goldens** (`ck_driver/tests/goldens/{helloworld_run,soft_asserts_test,greeter_test}_libc.meta` — raw wire bytes of the last real libc runs, captured pre-deletion in the same tree): the plural-lowerings meta-stream diff stays a REAL assertion. Codegen's libc tier died wholesale: `emit_object`/`emit_fn_main_object`/`emit_actor_object`/`emit_tests_object`, the `ck_rt_boot`/`ck_rt_exit_code`/`ck_rt_run_actor`/`ck_rt_run_test`/`ck_rt_assert_check`/`ck_rt_alloc`/`ck_rt_write_stdout`/`ck_rt_main_crash`/`ck_rt_actor_crash` symbols, libc `memcpy`/`memcmp`, `CrashSink::{LibcMain,ActorBehavior}`, `ReturnMode::UnitExit`, and the link-mode predicate (`fn_main_is_freestanding`) — an unlowerable leaf is now an honest codegen error, never a link-mode fallback. An actor with no `spawn` slot runs an EMPTY behavior through `Supervisor.ck` (the trivial lifecycle is supervisor-owned; `noop`/`assertions` upgraded from the deleted in-memory model to REAL container runs). `--mem` sizing now lowers ARMED and counts `Call(Arena::alloc)` by stamped type (`frame_alloc_footprint_with`) — greeter reports `calculated 16 B bounded + unbounded (bare String content)` vs `measured 9 B`, MORE honest than the pre-FS8 `0 B + UntypedAllocation` | (all units now in `stdlib/`) | ✅ **SESSION STOP MET** (gates `fs8_default_run.rs` + `freestanding_test_run.rs`, all on the DEFAULT path): `ckc run tests/corpus/helloWorld` → **10 000 B** freestanding static ELF (empty NEEDED, `nm -u` empty, no libc/std/`ck_rt` symbols), prints `hello, world`, full 5-event actor + arena stream golden-shape-diffed; **`ckc test tests/corpus/greeter` passes freestanding** (`greet_uses_the_name ok`, **14 944 B**) with the golden-identical event stream, and `ckc run` greeter prints `Hi, world` (**10 312 B**); every gate re-run green against the freestanding binaries (`cargo test --workspace` all green; `cargo tree` ck_rt-free); helloWorld's + greeter's `trap.md`s retired into `RUNTIME_TESTED` |
| **MA1.5 · `Bytes.ck`** *(plan row 14a item (4); Bytes.ck half ✅ 2026-07-03)* | byte operations in PURE CkLang over the row's own primitives — `copy(src, dst, at, len)` = a `while<65536>` (MA1.2's ENFORCED bound; the ceiling is one region's capacity — a longer copy RAISES `IterationBound::Exceeded`, never spins) over a memory-held cursor (no `let mut`; a scratch region acquired/released per call — the honest two-syscall bootstrap cost), one `Memory::{load,store}::<U8>` per pass (MA1.4's width). Plus the TWO String ABI-word selection leaves — `of_str(s) -> Region` (word 0, the content base) / `str_len(s) -> Int` (word 1) — registered `= intrinsic` in the closed floor registry, the `size_of` tier (pure word selection, no instruction; codegen arm = `emit_machine_op`): surface CkLang walks a String's bytes with NO hidden pass special form. The `Meta.ck` special-form rewrite consumes exactly this surface (MA1.5b). | **Promotes: `Bytes.ck` + `Bytes.ckh`** into the live `stdlib/` | ✅ `tests/corpus/bytes_roundtrip` → **exit 42 freestanding** (region-to-region with the stop-at-`len` proof, String-to-region at runtime length through `of_str`/`str_len`); gate `bytes_roundtrip_run.rs`, `RUNTIME_TESTED` |
| **MA3a · `Mailbox.ck`** *(plan row 14c's first checkpoint; ✅ 2026-07-03)* | the bounded FIFO ring in PURE CkLang over the Memory floor — `install(capacity, slot_width)` = one `os_acquire` + five header words (0: capacity, 8: slot width, 16: head, 24: tail, 32: count — head/tail/count stored 0 explicitly), slots at byte 40+ RECYCLED by head/tail advance with wraparound (plan §4's mailbox-memory shape: the ring NEVER bump-allocates per message); `enqueue` = bound-check `match` → the tail-slot store (`put` + the shared `advance` wraparound) or a REAL `Panic::raise(MailboxFull::NoFreeSlot, …)` at the send site (decisions-scheduler-model.md's LOCKED decision: full = raise, NEVER backpressure); `dequeue` = emptiness `match` → the head-slot load (`take`) or `Panic::raise(MailboxEmpty::NothingQueued, …)` (misuse by design — MA3b's drain probes `len` first; parking an empty actor is the scheduler's job); `len` = the count word. NO loop in the unit, NO new `= intrinsic` leaf (the floor ISA stays the pinned 20, `floor_isa.rs` untouched); generic-free bootstrap (the Arena.ck shape): capacity/slot width are install-time header words, payloads one `Int` word (byte payloads ride MA4's codec), the type-level `Mailbox<Msg, N>` surface a later slice; module-local `trait Error` copy counted in plan §4's ledger. **Driver half landed with it: the LC10 closure-global may-raise set** (`ClosureAnalysis::may_raise` via `raise::closure_may_raise`, unioned into every per-module `RaiseFacts`) — a cross-module call to a raising fn now gets its post-call cell check, so the crash twin's raise BREAKS the caller's stack instead of only reporting at the entry boundary (zero codegen change; every prior gate/golden green). | **Promotes: `Mailbox.ck` + `Mailbox.ckh`** into the live `stdlib/` | ✅ `tests/corpus/mailbox_ring` → **exit 42 freestanding** (9 904 B: FIFO + double wraparound + live count, an exact-value proof chain LIFO/corruption cannot satisfy); the crash twin `tests/corpus/mailbox_full` → capacity+1 raises (stderr `MailboxFull::NoFreeSlot: <hint>`, **exit 101**, EMPTY stdout); gate `mailbox_run.rs`, both `RUNTIME_TESTED` |
| **MA3b · `Clock.ck` + `Time.ck` + the time pair** *(plan row 14c's second checkpoint; ✅ 2026-07-03)* | the floor ISA's ONE sanctioned growth, **20 → 22**: `Sys::clock_gettime`(228) + `Sys::nanosleep`(35), both pass-through marshalling — the kernel `timespec` in/out structs are built and read back in PURE CkLang (`Memory` word ops over a scratch region), so no new marshal shape and no pass special form; `floor_isa.rs` re-pinned at 22. `Time.ck`: `now()` = ns since the epoch (CLOCK_REALTIME; **nanoseconds are THE unit everywhere** — the wire envelope is locked ns, and integer `/` does not lower, so there is exactly one unit), `sleep(ns)` = the park (sub-second bootstrap domain — over it RAISES `SleepBound::SubSecondOnly`; `-EINTR` ignored, the FS2 precedent). `Clock.ck`: the timer queue as pure CkLang data — fixed 8-entry table, `install`/`register` (returns the entry index — the `defer Clock::deregister(clock, t)` handle, the recorded tick-lifecycle law)/`deregister`/`next_due`/`check_due` (due ticks enqueue ORDINARY messages via `Mailbox::enqueue`, at-most-once per pass, REGISTRATION order = the deterministic tie-break). **Real meta timestamps**: every `Meta.ck` emit + `Test.ck`'s verdict stamps `Time::now()` at wire offset 4 (the strictly-increasing store law kept; the verdict-time spill re-stamped) — the FS6 timestamp-0 residue CLOSED; the golden diffs drop the envelope by construction, new raw-wire asserts pin nonzero + non-decreasing. Compiler half: the driver width-map's by-name floor-type fallback (`Region` → one word) un-blocks `store::<Region>` outside `Memory`'s module (bare cross-module type names lift `Unknown` until the qualified-type-path slice). | **Promotes: `Clock.ck` + `Clock.ckh` + `Time.ck` + `Time.ckh`** into the live `stdlib/`; widens `Sys.ck`/`Sys.ckh` | ✅ `tests/corpus/clock_tick` — the tick stone: 30 ms tick × 4 → **exit 4 freestanding** (16 448 B), the `defer` deregister demonstrated, **wall-clock ≥ 120 ms around the container exec** (the parked-not-spun proxy); gate `clock_tick_run.rs`, `RUNTIME_TESTED`; the timestamp gates (`freestanding_actor_events_run.rs` / `freestanding_test_run.rs`) extended, all prior goldens green |

> **Deferred (not sliced here):** the **panic/teardown path** — `Panic::raise` →
> stack termination → `exit_group` with a nonzero code. `helloWorld` never
> panics, so it rides a later slice (FS9), but the supervisor's failure handling
> is a known gap, not a covered case.

> The decisions that unblock this cascade are recorded in §6 (each keyed to the
> FS slice where it lands); they are not repeated here.

---

## 9. Session ledger — 2026-07-01 (progress, findings, shortcuts, next)

An honest close-out of the `/orchestrate stdlib.md` session. Read this first when
resuming.

### 9.1 The bug we found (and fixed) — arena calc silent under-count

An **adversarial review** of the FS5.0+5.1+5.2 arena calculation found ONE real
correctness hole (clean bills on 8 other axes). It is the exact "bad calculation
that bites later" class, so it is called out here even though it is now closed.

- **What:** `ck_types::arena_size::walk_nominal`'s `else → walk_record` fallback
  returned a **fabricated `bounded(0)`** for any nominal that is neither a list,
  a variant, nor a field-bearing record — i.e. real stdlib **newtypes**
  (`Region`, `Handle`, `Bytes`, `Span`), `type` aliases, `data` parents. A
  `newtype` field/param silently sized to **0** instead of its 8-byte handle: a
  silent under-count, a violation of the honesty rule, inconsistent with codegen's
  newtype ABI, breaking `bounded_bytes() ≥ ArenaHighWater`.
- **Why it slipped 116 tests + per-slice verification:** a **coverage gap** — no
  test or fixture ever sized a bare newtype (all used `Int`/`String`/records/
  variants). Green suite, blind path. Latent (no current program hit it) but live
  via `frame_size` in `compile/recursion.rs`. **The adversarial pass is what
  caught it** — routine gates did not.
- **Fixed (commit `e83ceff`):** `TypeLayout` gained an `is_record` discriminator
  (backed by a new `Interner::record_types` set; `register_record_fields` marks
  even fieldless records); the fallback now reports **`Unbounded(Opaque)`**, never
  a fake 0, while a declared empty record still returns 0. 5 new tests, verified
  fail-pre-fix / pass-post-fix.
- **Lesson for the cascade:** every future sizing path needs an explicit
  opaque/unrecognized-input test, not just happy-path type kinds.

### 9.2 Status — what landed this session (14 commits on `master`)

The **freestanding `fn main` path** is real end-to-end (no libc, no Rust std, no
`ck_rt`); the **actor path is still libc** by design until FS8 (two-link-mode).

| # | Slice | Observable |
|---|---|---|
| FS0 | stdlib staging seam | live `stdlib/` vs `stdlib_old/`; default → old; `has_sse41` |
| FS1 | trampoline + freestanding link | empty `fn main` → **4848-byte** no-libc ELF, exit 0; `binary size:` reporter |
| FS2 | `Sys::write` syscall | freestanding stdout via `call ck_syscall(1,…)` |
| FS3 | CkLang `StdoutLog` | `Log::info("Hello, world")` freestanding, **9040 B** |
| FS4 | Memory floor *(merged FS4a+b)* | mmap→store→load→munmap, exit **42**, **5072 B** |
| INFRA | shared Alpine test container | suite ~15s → **~9s** (18:3 reuse) |
| FS5.0 | arena-size calc core | `ck_types::arena_size`, 77 exact-byte tests |
| FS5.1 | arena assembly | body-alloc + deepest-chain + per-actor query, **116 tests** total |
| FS5.2 | `fn rec<N>` recursion | parse + cycle-check (E0901/E0902) + `fib rec<10>` = **88 B = 8×11** |
| fix | opaque-nominal under-count | review Finding 1 closed (`e83ceff`) |

### 9.3 Updated slicing & judgement (deviations from the original §8 plan)

- **FS4a+b MERGED → FS4.** FS4a ("machine-op leaves, no mmap") could NOT be gated
  alone: the only `Region` producer is `os_acquire` (mmap), and a store-then-load
  round-trip must hold one address. A static/`.bss` region would be off-model
  (shared mutable global). So they became one slice; the round-trip rides an S1 fn
  parameter (no `let`).
- **FS5 SPLIT → FS5.0 / FS5.1 / FS5.2** (+ the `--mem` flag stays on FS5). The
  arena work (owner: ≥100 tests, "rock solid") was too large for one slice:
  composition core (5.0) → per-actor assembly (5.1) → recursion (5.2).
- **INFRA slice inserted** (owner request) — shared test container for speed.
- **`fn rec<N>` recursion spelling decided** (owner) — `rec<N>` reserves N+1
  frames; recorded in `docs/impl/memory-model/arenas.md` + `[[project_recursion_bounds]]`.
- Every slice: 4 gates green + the orchestrator independently re-inspected the real
  ELF (`nm`/`readelf`) — no self-report trusted.

### 9.4 Shortcuts / deferrals ledger (honest, unsugarcoated)

None of these are hidden — each is a scoped deferral, recorded so it is not
mistaken for done:

- **errno on `mmap` failure → FS9.** Success path only; a `-errno` isn't detected
  (needs an `if`-branch = R2) and the rich `Panic::raise(OutOfMemory)`/R11 upcall
  isn't freestanding yet.
- **Recursion runtime trap → FS9.** `Panic::raise(StackOverflow)` on bound-exceed
  is unbuilt; FS5.2 is compile-time (parse + check + size) only.
- **Recursive-fn EXECUTION → R2.** `fib` parses/checks/sizes but cannot RUN
  (needs `match`/arithmetic run-path lowering).
- **Arena query is UNTYPED on the run path.** The run path lowers with empty
  `TypeckResults`, so real allocations report `UntypedAllocation` — `--mem` can
  print, but the `calculated ≥ measured` reconcile is unmeetable on real apps
  until typed run-path lowering **and** `String<N>` land.
- **Mailbox + closure-capture arena factors are SYNTHETIC-only** (no `send`/
  lambdas in the front-end) — plumbed + synthetic-tested, not wired from real
  programs.
- **`String`/`List` size as unbounded** until `String<N>`/`List<T,N>` static-N
  land; today's corpus (greeter/helloWorld) is therefore not a clean arena
  validation target.
- **`Memory`/`Log`/`StdoutLog` live in BOTH `stdlib/` and `stdlib_old/`** (dual
  form) during the two-link-mode transition; FS8 deletes the `stdlib_old` copies.
- **Value-returning user fns = single-scalar-word R3-sliver** (FS4) — `String`/
  multi-word returns out of frame.
- **`u64` is not a lifted primitive yet** (`ck_types::lift`), so `fib(n: u64)`
  sizes unbounded; the FS5.2 demo uses `Int`.
- **Sub-word primitive padding/alignment** (Finding 5) — codegen emits no sub-word
  fields yet, so the calc's contiguous-sum is not live but is a known ratchet
  point. **Empty `List<T,0>`** (Finding 4) over-reports by ~1 byte vs codegen's
  `.max(1)` — degenerate, not live. Both documented, not fixed.

### 9.5 ⚠️ Tomorrow's starting point — the R2 wall (validated FS5–FS8)

A read-only validation of the remaining slices found the cascade **silently
assumes an R2 control-flow layer the executor does not have**: the Floor IR has
**no `if`/`match`/`for` node**, and codegen rejects `let` as `Unsupported`. Every
unit FS5-Arena→FS8 must port (`Arena.ck`, `Meta.ck`, `Supervisor.ck`) is written
in `let`/`match`/`with`/generics/`Panic` — none of which lower. "Port the Rust
floor to CkLang" will NOT just lower (the FS4a trap at 5× scale).

Per-slice readiness:

- **FS5 → split.** `--mem` **print** is the ONLY pickup-ready piece
  (`actor_arena_size` + `ArenaHighWater` both exist) — ship it as an honest print,
  do NOT gate it on the reconcile invariant (see §9.4). `Arena.ck` half is
  **BLOCKED-ON-R2** (+ `with`, generics, `Panic`). *(✅ unblocked by the LC
  cascade and landed 2026-07-02 — see the §8 FS5 row; the shipped `Arena.ck` is
  generic-free, so LC6 was not on its path after all.)*
- **FS6 / FS7a / FS7b / FS8 → BLOCKED** on R2 + FS5-Arena, plus: payload-carrying
  `data` variants (for `MetaEvent`), `openat`(257) (trivial add), a **new
  mechanism to call the compiled `spawn` behavior from CkLang** (FS7a — unbudgeted),
  and the actor path currently hard-codes `LinkMode::LibcFloor` (FS8 has no
  freestanding actor path yet).

**Recommended order for the next session:**
1. **FS5-mem** (print-only, ready — honest labels, no reconcile gate).
2. **R2a** — `let` + local slots + int arithmetic in run-path bodies (`StmtKind::Let`
   is an IR node already, just rejected in codegen). ✅ **R2a landed 2026-07-02.**
   Both block walkers (`emit_effect` / `emit_block_value`) thread a **mutable**
   local-slot map; `let x = <expr>;` binds a scalar `Int` (one `i64`) or a `String`
   (two-word `(ptr, len)`), dependent lets read earlier locals, and integer
   arithmetic is locals-aware (`emit_scalar_value` recurses through the shared
   `apply_int_binop`, both in the new `ck_lower::codegen::binding` module). Compound
   patterns stay a real `Unsupported`. Gates: `tests/corpus/let_int` (exit 42) +
   `tests/corpus/let_log` (a bound `String` printed via `Log`), both freestanding.
3. **R2b** — a branch IR node (`match`) + Cranelift blocks/`brif` (the single
   biggest gap; gates `Arena.ck`'s tail `match` and the wire framing).
   ✅ **R2b landed 2026-07-02 (the branch primitive; destructuring → R2c).**
   CkLang has no `if`: branching is value-position `match` only. A `match` over a
   scalar (`Bool`/`Int`) scrutinee with Literal/Wildcard/Binder arms lowers to a real
   `ExprKind::Match` Floor IR node → Cranelift blocks + `brif` + a merge-block param
   (the match's value), in the new `ck_lower::codegen::match_expr` (dispatched from
   `emit_block_value`, which holds the mutable local map a binder arm needs); the
   comparison operators `<`/`>`/`<=`/`>=`/`!=` joined R2a's set in `apply_int_binop`
   so a `Bool` scrutinee `a > b` is producible. **The `Arena.ck` `true`/`false` tail
   is now expressible.** Exhaustiveness stays the front-end's TY7/E0719 guarantee; a
   no-catch-all exhaustive match traps its impossible fallthrough. Gates:
   `tests/corpus/match_bool` (`match a > b { true -> 1  false -> 42 }`, exit 42) +
   `tests/corpus/match_int` (int-literal arms + `_`, exit 42), both freestanding.
   Out of frame → **R2c:** `when` guards, payload destructuring, variant/list/
   type-assert/String-literal patterns (each stays a real `Unsupported`).
   ✅ **R2c-fe landed 2026-07-02 (destructuring is a language primitive —
   front-end half).** The HIR `StmtKind::Let` now carries the full `Pattern` (the
   same one `match` arms and params bind, lowered through the shared
   `lower_pattern`), not a single extracted `LocalId`. A destructuring `let`
   type-checks: record + list destructures bind their sub-locals' types from the
   value's type (`let Point { x, y } = p` ⇒ `x, y: Int`; `let [a, ..rest] = xs`
   over `List<Int, 8>` ⇒ `a: Int`, `rest: List<Int, 7>`), reusing the TY7
   match-binder machinery. A `let` pattern must be **irrefutable** (`[pattern]`
   alone exhaustive over the value's type); a refutable `let` — a multi-variant
   `data`-union pattern or a wrong-arity fixed list pattern — is the new hard
   error **E0731** (no warnings; belongs in a `match`).
   ✅ **R2c-fe list-irrefutability soundness fix 2026-07-02 (only `[..rest]`
   irrefutable; bounded lists are dynamic-length).** The R2c-fe rule "fixed-arity
   `[a, b]` is irrefutable when arity == the value's size bound" was **unsound**:
   `List<T, N>` carries `N` as a **maximum**, so a value's length is dynamic
   (`0..=N`). Corrected rule (reusing `match_list::list_cover`, the single source of
   list coverage): a list `let` is irrefutable **iff** its cover is `Open(0)` — a
   pure `[..rest]`. `[a, b]` (`Exact(k)`, any bound) and `[a, ..rest]` (`Open(k>0)`,
   misses `[]`) are now **E0731**. Goldens reconciled: `let_destructure_list_binds`
   → clean pure-`[..rest]`; `let_destructure_exact_arity` → E0731; new
   `let_refutable_list_prefix` (`[a, ..rest]` → E0731); unit tests in
   `let_pattern.rs` rewritten to the sound cases.
   Codegen half:
   ✅ **R2c-cg landed 2026-07-02 (runtime record destructure + `[..rest]`; the
   destructure primitive R2d reuses).** An irrefutable destructuring `let` now
   RUNS. A **record destructure** `let Point { x, y } = Point { x: 20, y: 22 };`
   materializes the inline-record RHS's frame once (P2.2 static layout, no new
   allocation) and projects each field into its pun binder at the field's offset —
   the reusable `record::project_field` primitive (extracted from
   `emit_field_values`; **R2d reuses it** for a matched variant's payload); offsets
   correct past a wide `String` field (`let_destructure_wide`). The pure
   **`[..rest]`** aliases the whole list value's word. Floor IR `StmtKind::Let`
   carries a `LetBinding` (`Simple`/`Record(Vec<FieldBind>)`/`RestList`); the
   field-name→local reduction reads a driver-threaded per-`LocalId` binder-name
   slice (the resolver's `LocalData.name` — `ck_lower` has no interner). Gates:
   `tests/corpus/let_destructure` + `let_destructure_wide` (freestanding `-> Int`
   main, exit 42) via `ck_driver/tests/let_destructure_run.rs`, + 4 `ck_lower`
   lowering unit tests. Out of frame: `match`-arm payload destructure + `when`
   (R2d); nested/renaming/list-element field patterns (`Unsupported`); reading
   `rest[i]` back / a freestanding list-literal alloc (deferred). Front-end crate:
   `ck_types/src/let_pattern.rs` (+ `check_block.rs`,
   `match_check::single_arm_covers_all`); goldens under
   `tests/types/let_destructure_*` and `let_refutable_*`.
   ✅ **R2d landed 2026-07-02 (bare-variant match arms + `when` guards; payload
   destructure deferred to payload-variant layout).** The value-position `match`
   now completes the R2 branch layer: **bare-variant head arms** (`Color::Red -> …`)
   dispatch by tag — a bare variant IS its P2.3 tag word, so the arm is an `icmp eq`
   against the arm's tag (the same shape a literal arm uses). The head `TypeId` is
   read off the CST at check time and `ck_lower ↛ ck_resolve`, so the **driver**
   resolves each arm head to its tag (`ck_types::read_variant_pattern_head` →
   `VariantTags`) and threads a span→tag `MatchArmTags` map into codegen (the
   `MemTypes` precedent). **`when` guards** insert a guard block after the pattern
   test: a `false` guard **falls through to the next arm** (not the merge), so a
   guarded catch-all does not end the dispatch chain (TY7 guarantees a following
   unguarded cover — a guarded arm never counts toward exhaustiveness). A
   bare-variant `data` parameter (`c: Color`) passes as one `i64` tag word
   (`abi_types`). Gates: `tests/corpus/match_variant` (exit 42) + `match_guard`
   (exit 43 = guard-TRUE `1` + guard-FALSE fall-through `42`), freestanding, via
   `ck_driver/tests/match_variant_run.rs` / `match_guard_run.rs`. The actor-emit
   block moved to `ck_lower::codegen::actor` (R3 file-cap headroom for the new
   threading). Out of frame: variant-**payload** destructure (`Maybe::Some(x)`) —
   no payload-variant layout exists yet (P2.3 is a lone tag), so a variant arm with
   subpatterns is a real `Unsupported` at lowering (`record::project_field` will
   destructure it when the layout lands); plus list/type-assert/nested patterns.
4. **FS5-Arena** (needs R2a+R2b **and** `with` + generics + `Panic` — each plausibly
   its own sub-slice; confront the budget explicitly). ✅ **Landed 2026-07-02**
   (post-LC10, freestanding half — §8 FS5 row; libc `ck_rt_alloc` → FS8).
5. **FS6** (add `openat`; needs FS5-Arena + payload variants + a Buffer/StringBuf port).
6. **FS7a** (needs FS5-Arena + the call-compiled-behavior mechanism). *(✅
   landed 2026-07-02 — LC7's `FuncAddr`/`CallIndirect` was the mechanism; see
   the §8 FS7a row. Landed beside FS6 in parallel: the program-substrate half
   has no meta dependency.)*
7. **FS7b → FS8** (last; CkLang Supervisor/Meta/Arena all lowering freestanding).

The one-line takeaway: **the floor-in-CkLang tail is not "just port and lower" —
it sits behind an explicit R2 (+`with`/generics/`Panic`/payload-variant/behavior-
call) predecessor block. Start with FS5-mem, then build R2.**

---

## 9.6 Session 2 close-out (2026-07-02) — **START HERE next session**

§9.5 was the prior-session *plan*; this session executed it. **The R2 wall is
down.** FS5-mem shipped, and R2a→R2d built the executor's whole control-flow +
binding layer. What remains splits cleanly across two docs: the **lowering**
work (payload variants, `with`, generics, closures — the old "R2e" and beyond) is
now owned by `lowering.md`'s **LC cascade**; the **lego-block** work (the FS
floor-in-CkLang tail — `Arena.ck` … `Wire.ck` + the FS8 link flip) is this doc's,
and is blocked on that LC cascade. See the scope note below.

### Landed this session (7 commits on `master`, all 4 gates green each)

| Commit | Slice | Observable |
|---|---|---|
| `e712a0b` | **FS5-mem** | `ckc run/test --mem` prints calculated vs measured arena, honest, NOT reconcile-gated |
| `fc9ae6e` | **R2a** | `let` (scalar `Int` + `String` 2-word) + dependent lets + locals-aware int arithmetic; `let_int`→42, `let_log` |
| `f75111a` | **R2b** | value-position `match` on a scalar (Bool/Int) → Cranelift blocks/`brif`/merge; `<`/`>`/`<=`/`>=`/`!=` added; `match_bool`/`match_int`→42 |
| `63f7644` | **R2c-fe** | destructuring is a language primitive — HIR `Let` carries `Pattern`; irrefutable-destructure typecheck; **E0731** refutable-`let` |
| `3ee9d11` | **R2c-fe fix** | list-in-`let` irrefutable **iff** pure `[..rest]` (bounded lists are dynamic length 0..=N) — soundness |
| `0f15494` | **R2c-cg** | runtime record destructure (`project_field`, the reusable primitive) + `[..rest]`; `let_destructure`(_wide)→42 |
| `d60fa02` | **R2d** | bare-variant match arms (tag dispatch via `MatchArmTags`) + `when` guards (fall-through); `match_variant`→42, `match_guard`→43 |

Executor now runs, freestanding: `let`/destructure/`match`/guards/comparisons —
exit-code and stdout gated. (User also committed `64c1c8c` snake corpus app +
`551c4f5` cleanup-skill edit — not part of the R-series.)

### Design decisions locked this session (canonical — honor these)

1. **Destructuring is a LANGUAGE PRIMITIVE**, not a match-only feature: one
   `Pattern` binds in `let`, function params, and match arms. In `let`/param
   position it must be **irrefutable** (refutable → **E0731**, "use a `match`").
2. **List destructuring in `let` is irrefutable only for a pure `[..rest]`** —
   `List<T,N>` carries `N` as a *maximum* (length 0..=N), so fixed-arity/`[a,..rest]`
   miss shorter lengths and are E0731. (Reuses `match_list::list_cover`.)
3. **`when` stays a match-arm feature — do NOT give it its own slice.** It has
   exactly one consumer (match); its reusable half ("evaluate a boolean") is
   already R2b. A one-consumer block is decomposition for its own sake.
4. **Variants ARE records** (`data` = sugar, [[project_type_model]]): a
   payload-carrying variant is a **tagged record**, so its construction and
   destructure are a *composition* of pieces that already exist — NOT a new
   layout primitive. (This corrected a mis-deferral; see §9.1-style lesson —
   apply the locked "data is sugar" principle up front.)

### Scope: this doc owns the lego blocks, not how they lower

**`stdlib.md` (this doc) owns the *lego blocks*** — the per-OS syscall table and
the CkLang stdlib units (`Memory`, `Sys`, `Log`, `Arena`, `Supervisor`,
`Mailbox`, `Wire`, `Socket`, `Net`, …): *what* is written in CkLang over syscalls
and *when* each is promoted. **How a user construct desugars onto those blocks —
payload variants, `with`, generics, closures, `match` — lives in `lowering.md`
(the LC cascade), never here.** The old "R2e" plan that this section used to spell
out as a *codegen arm* is retired: payload-variant lowering is **`lowering.md`
LC5**. This doc points at LC; it does not re-specify it.

### Next session — order to start in

The floor-in-CkLang tail (the original §8 goal) is the lego-block work:
**FS5-Arena → FS6 → FS7a → FS7b → FS8.** Its predecessors are **lowering**
capabilities, all owned by `lowering.md` — do not build them here:

| A lego block needs… | …which is a `lowering.md` slice |
|---|---|
| `Arena.ck`, `Supervisor.ck` use `with` (field-update) | **LC3** |
| `Arena.ck`, `Buffer`/`StringBuf` use generics | **LC6** (monomorphization) |
| `MetaEvent` (FS6) is a payload variant | **LC5** |
| the CkLang floor uses closures / higher-order list ops | **LC8 / LC9** |
| `Arena.ck` OOM→`raise`, `Supervisor.ck` teardown, FS9 mmap-`errno`→`Panic::raise` | **LC10** (`raise`/`defer`/teardown) |
| any typed layout in a lowered floor body | **LC1** (typed Floor IR — the precondition) |

Lego-block work that is genuinely *this* doc's (not lowering):

- **`openat`(257)** — a trivial syscall-table addition (FS6).
- **socket syscalls** (`socket`/`bind`/`accept`/`recvfrom`/`sendto`) + scheduler
  `futex`/`epoll` — the table entries the live server (Rung 3) needs.
- **the CkLang floor units themselves** — `Arena.ck`, `Supervisor.ck`,
  `Mailbox.ck`, `Scheduler.ck`, `Clock.ck`, `Time.ck`, `Meta.ck`, `Wire.ck`
  written over the syscall leaves (Rust keeps only codegen + the irreducible
  syscall floor). Most are live in `stdlib/`; **`Bootstrap.ck` (the app entry as
  CkLang source) STILL NEEDS TO BE BUILT** ([bootstrap.md](bootstrap.md)),
  and `Supervisor` is to be reshaped from its current `fn run` protocol form into
  a real **actor** (root actor; see bootstrap.md §§2–3).
- **flip the actor path off `LinkMode::LibcFloor`** (FS8) — ✅ **landed**; there is
  one link mode now and `ck_rt` is deleted.

**One-line takeaway:** R2 is done; the executor runs bindings + control flow +
destructuring freestanding. The floor-in-CkLang tail (FS5-Arena→FS8) is blocked on
**`lowering.md`'s LC cascade** (typed Floor IR, `with`, payload variants,
generics, closures) — build those there first, then the lego blocks here
(`Arena.ck` … `Wire.ck`) and the FS8 link flip fall out.

*(2026-07-02, post-close-out: the LC cascade landed LC2–LC7 + LC10 the same day,
and **FS5-Arena, FS6, FS7a and FS7b landed on top of it** — `Arena.ck`,
`Meta.ck` and `Supervisor.ck` are live in `stdlib/`, the freestanding actor
runs its whole lifecycle AND emits the full 5-event meta stream through them,
and `plan.md` §3 is now the ordering authority for what follows:
FS-test → FS8.)*

## 9.7 Session 3 close-out (2026-07-02) — **FS8: the goal is the state**

**FS-test and FS8 landed the same day. The `ck_rt` crate is gone.** Rust is
involved in exactly one thing: compilation (including READING observability —
the host-side `MetaEvent` model + wire codec moved to the tiny `ck_wire`
crate). Everything that runs is CkLang over the one syscall seam; every binary
— `fn main`, actor, `ckc test` — is a `-nostdlib -static` ELF linked against
`ck_start.o` only. `stdlib_old/` is deleted; `tests/corpus/stdlib` is THE
stdlib and the compiled-in default.

What FS8 changed, precisely (see the §8 FS8 row for the full inventory):

- **one link mode** — `LinkMode` and the libc link fn deleted; a leaf with no
  freestanding lowering is an honest codegen error, never a fallback;
- **goldens, not tautologies** — the last real libc meta streams are checked
  in as raw wire bytes (`ck_driver/tests/goldens/`), and the plural-lowerings
  stream diffs (`helloWorld` run, `soft_asserts`/greeter test) assert against
  them;
- **the trivial lifecycle is supervisor-owned** — an actor with no `spawn`
  slot runs an empty behavior through `Supervisor.ck`; `noop`/`assertions`
  are REAL container runs now (the in-memory Rust model died with the crate);
- **`--mem` sizes the armed shape** — `frame_alloc_footprint_with` counts
  `Call(Arena::alloc)` by stamped type; greeter's report got MORE honest
  (`16 B bounded + unbounded bare-String content` vs `measured 9 B`);
- **helloWorld + greeter `trap.md`s retired** into `RUNTIME_TESTED` (their
  declared retirement condition — closure-routed run + effect execution — is
  met); `route/trap.md` re-ratcheted to the live-stdlib diagnostic columns.

Declared residue carried forward (plan.md §4 has each row's named future
slice): empty lifecycle `kind`/`error`/`hint` values, timestamps 0, per-emit
fd unclosed *(CLOSED 2026-07-03, MA1.0 — the `close`(3) leaf landed and every
per-emit `openat` site in `Meta.ck`/`Test.ck` closes its fd after its
writes)*, per-event emit fns (not the `MetaEvent` union ABI), the
stderr-only bare-`fn main` crash, the 4096-byte `TestFailed` entries bound.

**Next (plan.md §3 row 14): MA1..n — the multi-actor runtime in pure CkLang**
(`send`/`receive`, `Mailbox.ck`, `Scheduler.ck` over `futex`/`epoll`), gated
by `tests/corpus/counter` running. Surface the send/receive design to the
owner at slice start per [[feedback_design_before_implementation]].*
