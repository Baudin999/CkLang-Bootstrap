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
  (see the "Promotes" column of §8). A promoted unit is *deleted* from
  `stdlib_old`, not copied — the two directories never hold the same live unit.

**End state (FS8 — the `helloWorld` actor runs freestanding):** every unit has
been promoted, `stdlib/` is the sole stdlib, and **this directory is deleted**
along with the Rust `ck_rt` floor. If `stdlib_old/` still exists, the migration
is not done.
