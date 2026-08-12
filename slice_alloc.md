# slice_alloc.md — the runbook for slice 3 (alloc — the region / arena library)

The orchestrate-ready implementation plan for **plan.md slice 3**. There is no
leaf; the law it realizes is `plan_values_02.md` §4 (values are `(position, length)`
offsets into a fenced region, never addresses) and `plan_actor.md` §1a (the
ring-fence). This file is the *how* — file-anchored. Paths relative to
`src/rust/crates/`.

## Goal

`Alloc.ck` (authored at repo root) lands as an **always-linked root unit** sitting
directly on the OS floor (`Floor.mmap`/`munmap`/`handle_at`/`load`/`store`). It is
the **whole memory model** — no heap, no GC, no free-list, no borrow checker, no
growing bump allocator. A program reserves **one region per actor** from the OS,
sized at compile time (the ring-fence, `plan_actor.md` §1a), and carves it into
sub-spans by pure **offset arithmetic**; "going out of scope" is a cursor reset, not
a `free`. Everything is offsets, never addresses (`plan_values_02.md` §4).

**`Alloc.ck` supersedes the old corpus `Memory.ck`.** The low-level memory model is
the *root's* job, not the stdlib's; `Buffer` / `File` and friends live one tier up,
on top of `Alloc`, and are out of scope here.

## What is a floor leaf and what is CkLang (the line this slice draws)

- **Floor leaves (slice 1, in `Floor.ck`):** `mmap` / `munmap` (raw 1:1 syscalls),
  `handle_at`, `load`, `store`. Each is exactly one machine op / syscall.
- **CkLang over the floor (this slice, in `Alloc.ck`):** `os_acquire` / `os_release`
  (pairing `mmap`'s raw address with the caller's known size to build a `(base, size)`
  `Region` — a call + a record build, so **>1 op, NOT a leaf**), `slice` (offset
  carving), the typed `read` / `write` doorway over `load`/`store`, and the
  per-dispatch bump `Arena` (`alloc` / `reset`). None of these is one instruction, so
  none is an intrinsic — they are the language expressing itself over the tiny floor.

This is the exact distinction `Floor.ck`'s syscall header and `plan_intrinsics.md`
§2 draw: `os_acquire`/`os_release` are condemned as intrinsics precisely because they
translate; here they become their honest CkLang form.

## Depends on

- **Slice 1 (intrinsics / `Floor.ck` live)** — hard. `Alloc.ck` calls `Floor.mmap`,
  `Floor.munmap`, `Floor.handle_at`, `Floor.load`, `Floor.store` and uses the
  `Region` / `Handle` / `usize` types **declared in `Floor.ck`** (the root owns them).
  The floor must be a loadable, type-checkable unit first.
- **Not** dependent on primitives (slice 2): `Alloc.ck` names concrete widths
  (`usize`) that resolve whether the scalars are still compiler atoms or already
  declared leaves.
- **Measured additions (2026-07-11, machine-verified; owner-approved reorder):**
  `Alloc.ck`'s bodies also need **(a)** record construction — **brace form only**:
  `Region { offset: …, size: … }`. (The positional `Region(a, b)` spelling in the
  original draft of `Alloc.ck` was a **spelling error**, not a language form —
  owner ruling 2026-07-17; the design file is corrected. Records are
  brace-constructed by design, so this dependency is met by the landed values
  machinery as-is.) And **(b)** cross-module
  type-position resolution (`Region` declared in `Floor.ckh` lifts to `Ty::Unknown`
  in `Alloc.ck`, E0301) — both values-slice machinery — and **(c)** the
  record-by-value word-list ABI (`Region` as a genuine two-word `{offset, size}`
  value; today it is one raw address word, `ck_codegen/src/user_fn.rs` /
  `resolution.rs`) — the function-calls slice's named gap. **This slice therefore
  runs after values and function calls.**

## Feeds

- **Slice 4 (values)** — `String` / `List` / `Concat` copy their bytes into a
  freshly-carved region over `Alloc.slice` / `Alloc.write`.
- **Slice 9 (actors)** — the ring-fenced actor region (`plan_actor.md` §1a) is one
  `os_acquire` carved by `Alloc.slice` into header / state / mailbox / timer-table /
  arena; the per-dispatch `Arena` is `reset` at end-of-dispatch.

## ADD to the `.ck` spec files

- **`Alloc.ck` + `Alloc.ckh`** (both authored at repo root) — `os_acquire`/
  `os_release`, `slice`, `handle`/`read`/`write`, `record Arena`,
  `arena_over`/`alloc`/`reset`. The **header is required** (measured 2026-07-17:
  a module fn without a `.ckh` declaration is module-private, E0302 — the
  `Memory.ckh`/`Floor.ckh` pattern). Place both in `tests/corpus/stdlib/`; the
  always-linked closure puts them in scope unqualified, never imported.

## Measured facts (2026-07-17 probes — fold into the dispatch brief)

- `os_release` is **1-arg** (`os_release(r: Region)` — the Region carries its
  size); every old corpus call is 2-arg (`Memory::os_release(region, bytes)`).
  Inventory: **46 `os_acquire` + 34 `os_release` call lines across 23 files**
  (13 app + 9 stdlib units + 1 nested-call site in `freestanding_mem`
  `Memory::os_release(Memory::os_acquire(64), 64)` → `Alloc::os_release(Alloc::os_acquire(64))`).
- Rust touchpoints beyond the intrinsics/SyscallSpec KILLs: `ck_load/src/loader.rs`
  fixture module lists (`["Main", "Memory"]` ×2, lines ~652/713),
  `ck_load/tests/corpus.rs:113` floor-unit list, and
  `ck_resolve/src/bodies/tests.rs:214` (`registered_intrinsic_body_resolves_clean`
  uses an inline `mod Memory` fixture — **re-point to a surviving condemned
  compound, e.g. `Scheduler::cycle`**; the allow-list machinery itself survives,
  carrying its actors/prelude rows).
- Parser golden `tests/parser/fn/intrinsic_body.cktest` pins `Memory.ck` syntax —
  re-point or re-specify when the module dies.
- `record Arena` (Alloc) beside the stdlib `mod Arena` resolves clean — measured,
  no namespace collision.
- The bodies exercise forms that required the 2026-07-17 lowering-completeness
  slices (record-field initializers with calls, floor-record params, generic
  `read<T>`/`write<T>` threading, the named-tuple `alloc` return) — those slices
  are the gate; do not dispatch alloc before they are landed.

## Steps (ordered, anchored — confirm anchors against the tree before Step 3)

- **Step 1 — land `Alloc.ck` + `Alloc.ckh` as corpus stdlib units.** Copy the
  authored root files into `tests/corpus/stdlib/`. Real CkLang lowered through
  the ordinary pipeline — no Rust.
- **Step 2 — wire it always-linked (NOT a new mechanism).** The injected stdlib is a
  whole directory loaded by the closure loader (`ck_driver/src/load.rs:225–227`,
  `closure_load → load_project(&fs, app_root, Some(stdlib_root))`). `Alloc.ck` links
  unqualified alongside `Floor.ck`.
- **Step 3 — KILL the corpus `Memory.ck` remnant + the `os_acquire`/`os_release`
  intrinsics.** Slice 1 already folds the raw memory *leaves* (`load`/`store`/
  `handle_at`) into `Floor.ck`; this step removes whatever remains of the old
  `Memory.ck` (the condemned `os_acquire`/`os_release` compound `= intrinsic` forms,
  `plan_intrinsics.md` §2/§3) and re-expresses them as the `Alloc.ck` CkLang wrappers.
  Any codegen/resolve arm that name-matched `os_acquire`/`os_release` as an intrinsic
  is deleted (the dead-code gate forces the tail once `Alloc.ck` supplies the bodies).

## Arch-test (mandatory, error-level)

Reuses slice 1's **`intrinsic.*`-confined-to-`Floor.ck`** walk (the machine-checked
rule is `ck_driver/tests/architecture/floor.rs`; the law is `plan_intrinsics.md`):
because `Alloc.ck` is ordinary CkLang, it must contain **zero**
`intrinsic.*` — every machine touch goes through `Floor.<fn>`. An `intrinsic.` in
`Alloc.ck` is a hard failure, proving the region library earns its place over the
floor rather than smuggling a machine op.

## KILL (Rust shrink)

The corpus `Memory.ck` unit (superseded by `Alloc.ck` + slice 1's `Floor.ck`); any
`os_acquire` / `os_release` intrinsic registration and its codegen/resolve name-match
arms (condemned in `plan_intrinsics.md` §3, retired here). Net: the memory model is
CkLang over five floor leaves; no Rust knows what a `Region` or an `Arena` is.

## Definition of done (per `plan_execution.md` §6)

`Alloc.ck` is live and always-linked; the region/arena API resolves and lowers over
`Floor.*` with zero `intrinsic.*` of its own; the old `Memory.ck` and the
`os_acquire`/`os_release` intrinsics are gone (dead-code gate green); the
`intrinsic.*`-confined arch-test covers `Alloc.ck`; the 692-test suite is green.
