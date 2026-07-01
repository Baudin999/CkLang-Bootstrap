# stdlib_old — the freestanding-migration holding pen

**Purpose.** During the freestanding no-libc/no-std migration (`stdlib.md` §8,
the FS cascade), this directory holds every stdlib unit in its **current,
`ck_rt`/libc-backed form** — the `= intrinsic` bodies that lower to `ck_rt_*`
symbols and link against static glibc + Rust `std`.

**The contract (a ratchet, not a warehouse):**

- `tests/corpus/stdlib/` is the **live freestanding stdlib**. A unit lives there
  **only when its freestanding rewrite compiles *and* lowers** under the one
  pipeline (`ck_types` → Floor IR → Cranelift → `-nostdlib -static`). Every file
  in `stdlib/` is covered by a per-file `#[test]` that builds it freestanding;
  nothing enters until its FS slice's gate is green.
- `stdlib_old/` holds the not-yet-ported units. The **old link mode** (the
  existing green corpus and the actor path, per §8's two-link-mode transition)
  resolves its stdlib from here via `$CK_STDLIB` / `--stdlib`, so the ~20
  currently-green corpus apps stay green throughout.
- Each FS slice **promotes** the units it makes ready from here into `stdlib/`
  (see the "Promotes" column of §8). A promoted unit whose **only** consumer moves
  with it is *deleted* from `stdlib_old` (not copied) — a clean move.
- **Exception — a unit exercised by BOTH link modes during the transition lives
  in both dirs, in different forms, until FS8.** Logging is the case: the ~20
  libc apps + the actor path (helloWorld/greeter) resolve `Log`/`StdoutLog` from
  here and **must** use the `= intrinsic` `StdoutLog` (the libc link carries no
  `ck_syscall`), while the freestanding fixtures need the CkLang-over-`Sys::write`
  form in `stdlib/`. So `Log`/`Log.ckh`/`StdoutLog` deliberately exist in both
  dirs (FS3): the `= intrinsic` form here, the CkLang form in `stdlib/`. This is
  not a leak — it is the dual of the two-link-mode split itself; FS8 (which flips
  the actor path to freestanding) deletes the `= intrinsic` form with the rest of
  `stdlib_old`, restoring the single-form invariant. Units with a single consumer
  (`Memory`, `Arena`, …) still move cleanly, one at a time.

**End state (FS8 — the `helloWorld` actor runs freestanding):** every unit has
been promoted, `stdlib/` is the sole stdlib, and **this directory is deleted**
along with the Rust `ck_rt` floor. If `stdlib_old/` still exists, the migration
is not done.
