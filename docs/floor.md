# The floor and its intrinsics

**SOLL** — what the language intends. Every claim cites its authority.
**IST** — what the compiler does today; the [capability matrix](../tests/capability/)
is the store, this section is the index into it.

---

## SOLL

### What an intrinsic is

> the floor is no longer "the syscalls plus the `Memory` ops"; it is **the
> closed set of pure 1:1 machine-instruction emissions**, named explicitly as
> `intrinsic.<opcode>`. — `plan_intrinsics.md:4-6` (owner decision, 2026-07-10)

An intrinsic is a function whose body is a single machine instruction sent
verbatim: no lowering decision, no branch, no fix-up, no name match.

> **Is this exactly one instruction, sent with zero translation? Yes → it may be
> an intrinsic. No → it is CkLang, composed over the 1:1 leaves.**
> — `plan_intrinsics.md:25-26`

A **compound** intrinsic — one that translates — is the forbidden thing.

### Where an intrinsic may appear

`intrinsic.<opcode>` may appear **only** in `Floor.ck`. Every other `.ck` file
reaches the machine through `Floor.<fn>`. The opcode is named in the function
**body**, never inferred from the function name — there is no compiler-held
`name → opcode` table, and membership is the syntactic fact "the body is
`intrinsic.<opcode>` and the file is `Floor.ck`."
— `plan_intrinsics.md:51-60`

### What is in the set

- The **scalar ISA** — `iadd` … `fcvt_from_sint`.
- The **memory machine-ops** — `address_at`, `load`, `store`.
- The **syscall leaves** — `mmap`, `munmap`, `write_bytes`, `openat`, `close`,
  `clock_gettime`, `nanosleep`, plus the 2026-07-19 IO widening: `read_bytes`,
  `socket`, `connect`, `sendto`, `recvfrom`, `bind`, `listen`, `getsockname`,
  `setsockopt`, `accept4`.

`Floor.ck` is the live roster — read it, not a table in prose.

> Signedness is a SPLIT OF LEAVES, not a tag the compiler reads.
> — `Floor.ck:27`

`sdiv`/`udiv`, `sextend`/`uextend` are separate leaves.

### What is deliberately not a leaf

- `os_acquire` / `os_release` — pairing an address with a size is more than one
  op, so they are CkLang in `Alloc.ck`. — `plan_intrinsics.md:74-76`
- `size_of` — a type width is a compile-time `iconst`, never a runtime
  emission. — `plan_intrinsics.md:77-78`

### The one sanctioned exception

`Floor.tick` is the single non-1:1 grain. It registers a handler to fire every
`interval`, indefinitely, and returns immediately — it never runs a loop itself.

> No second grain is ever added. — `plan_intrinsics.md:121`

Every CkLang loop carries a declared bound (`while<N>`, `rec<N>`); only a tick
handler may run forever.

### The no-fn-pointer lock

> `handler` is inlined at the **registration site**, not a stored function
> pointer — the no-fn-pointer lock.
> — `plan_intrinsics.md:117-118`, `plan_actor.md:85`

`Fn(...) -> ...` is compile-time only and unsizable, so no runtime word can hold
one. The compiler numbers registration sites, and the one program-wide
recurrence dispatches each due entry by static site tag to a **direct call**.
— `Floor.ck:213-224`

### No Rust in the binary

> **Now (FS8, landed):** the floor is **CkLang** … `ck_rt` is deleted; there is
> **zero Rust in the binary**. — `docs/runtime.md:117-118`

Backend locks B1–B3 state the rest: a static `-nostdlib -static` ELF with a
hand-written `_start` and `ck_syscall`; Rust is compiler-only; Cranelift does
mechanical emit with no invented libcalls, gated by an empty `nm -u`.
— `docs/decisions/decisions-backend-locks.md:23-25`

Linux x86-64 only, by design.

### The memory law at the floor

> **Owner ruling, 2026-08-13.** Once the grammar and sizes plans land,
> `Alloc.ck`'s **only** legal use is reserving the actual memory region of an
> actor or a freestanding `main` — the one reservation, taken when the
> application starts. No scratch `os_acquire`, no per-call regions, no cursor
> threading.

The word **Arena** names a bounded plex memory **boundary** that cannot grow
and is removed as one thing — see [sizes.md](sizes.md). A boundary is never
bumped, never sliced, and never merged (`CLAUDE.md` §0): below it, every value
is at a `(offset, size)` the compiler computed, and a declared unit's location
is a compile-time number (#43).

> **IST — the bootstrap's machine chain, scaffolding and not design.**
>
> ```
> mmap → os_acquire → slice → address_at → load / store → os_release
> ```
>
> `Alloc.ck` implements `os_acquire`, `os_release`, `slice`, `address`,
> `read<T>` and `write<T>` over `Floor.*`, with **zero `intrinsic.*` of its
> own**; a `Region` carries its own size, so `os_release` takes one argument
> (`Alloc.ck`, `Alloc.ckh`, `slice_alloc.md:80-84`). Today's scratch call sites
> in `Clock.ck`, `Bytes.ck` and `Time.ck`, `Alloc.ck`'s `record Arena`, and
> `Arena.ck`'s bump allocator are the cursor-era mechanism, registered as
> **DET-1**. The `slice` link is the scaffolding's sub-region carve, not a
> language operation. **Retirement:** TEMPORARIES PLACEMENT, the front of the
> global queue per #49 — its endpoint is `Arena::alloc` with no caller and
> `Arena.ck` deleted whole. → [plan_determinism.md](../plan_determinism.md),
> [plan_sizes.md](../plan_sizes.md)

> **IST — DET-9 (owner-confirmed, 2026-08-13) — LIVE.** `Floor::mmap`'s ASLR
> base is program-observable through `Region.offset` as an ordinary `usize`, so
> a pure program can return a nondeterministic result. The register row in
> [plan_determinism.md](../plan_determinism.md) is the store.

### The layering

```
Floor.ck → Alloc.ck → Types.ck → LiteralDSL.ck → Prelude.ck → Operators.ck
                                                     ↑
                                  the stdlib (List, Http, Test, …) sits here
```
— `plan.md:134-154`; see [modules.md](modules.md).

---

## IST

### Gates

| rule | gate |
|---|---|
| `intrinsic.*` is confined to `Floor.ck` | `architecture/floor.rs::f1_intrinsic_opcodes_confined_to_floor_ck` |
| the floor registry is closed and 1:1 | `architecture/floor.rs::f2_floor_registry_is_closed_and_one_to_one` |
| the leaf set is closed, complete, Floor-confined | `architecture/primitives.rs::p1_leaf_set_is_closed_complete_and_floor_confined` |
| no by-name scalar branch downstream | `architecture/primitives.rs::p2_no_by_name_scalar_branch_in_types_lower_codegen` |
| store/load width follows the declared leaf | `ck_driver/tests/store_load_width.rs` |
| the emitted object is byte-reproducible | `ck_driver/tests/reproducible_emit.rs` |
| the toolchain pin is not overridable | `ck_driver/tests/toolchain_pin.rs` |

The `f2` gate carries the allow-list for condemned entries — compound
"intrinsics" awaiting re-expression as CkLang. Each entry needs a written
justification; the list only ratchets down.

### Cells

`tick_registers_and_fires` · `tick_site_in_a_helper_fn` ·
`timer_table_is_one_per_program` · `timer_table_absent_without_a_tick` ·
`timer_table_capacity_is_sixty_four` · `timer_table_full_traps` ·
`div_selects_sdiv_for_signed_and_udiv_for_unsigned` ·
`ord_selects_slt_for_signed_and_ult_for_unsigned` ·
`shr_selects_arithmetic_for_signed_and_logical_for_unsigned` ·
`integer_division_by_zero_traps` · `fn_type_param_names_a_handler` ·
`fn_type_as_record_field`.

---

## Open (owner)

- The condemned-entry allow-list on `f2` is transitional by design: each entry
  leaves when its owning slice lands. Read the gate, not a list in prose, for
  what is still on it.
- Whether the `epoll_create1` / `epoll_ctl` / `epoll_wait` widening has landed —
  sanctioned by the owner, unverified here. Probe.
- Five further leaves (`sendmsg`, `recvmsg`, `memfd_create`, `ftruncate`, an
  `mmap` widening) are named as needed by the native-UI proposal and are
  owner-pending, none landed. See [ui.md](ui.md).
- `plan_intrinsics.md` and `slice_alloc.md` name the memory leaf `handle_at`
  returning a `Handle`; the live `Floor.ck:168` names it `address_at` returning
  an `Address`, and `Alloc.ck` calls `Floor::address_at`. The source is right and
  the plan prose is stale — recorded, not resolved.
