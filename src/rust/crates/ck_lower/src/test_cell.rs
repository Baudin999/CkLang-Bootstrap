//! The **test cell** layout law (FS-test) — the two `Region` fields holding
//! the RUNNING `test fn`'s per-test regions, armed by the CkLang `Test.ck`
//! around each test and read by the CkLang `Assert.ck`.
//!
//! `Assert::check` observations are emitted from arbitrary call sites inside a
//! test body (via the codegen assert tier's retargeted call), so the per-test
//! state cannot be threaded as a parameter — CkLang has no mutable globals,
//! exactly the [`crate::arena_cell`] situation. The pass desugars `Test.ck`'s
//! `= intrinsic` special forms over this cell instead
//! (the test cell's [`crate::floor_ir::ExprKind::CellBase`], `lower::test_lower`):
//!
//! - field 0 ([`HEAD`]): the test's **head region** — the `TestFailed` record
//!   head under construction plus the per-test header words (actor id, failed
//!   flag, entry cursor, entry count) at the region's tail.
//! - field 1 ([`ENTRIES`]): the test's **entries region** — the wire-encoded
//!   `FailedAssert` entries accumulated as soft asserts fail.
//!
//! The region layout law itself is stated once, in `tests/corpus/stdlib/Test.ck`'s
//! header; `docs/testing.md` carries the model. Nothing here knows the offsets
//! inside a region — only where the two regions live.
//!
//! # The size is COMPUTED, never asserted (owner ruling #25, 2026-08-13)
//!
//! Each field holds a whole `Region` — a two-word plex `{ offset, size }` —
//! because a `Region` crossing this boundary is stored WHOLE: a store takes
//! all of a value or refuses it (the fit-or-error law, `docs/values.md`), and
//! narrowing a `Region` to its base word was rejected outright. E0743's
//! one-word answer governs the machine LEAVES (`Floor::store`/`Floor::load`);
//! a `Region` is not a leaf.
//!
//! So the cell's geometry is the ordinary Σ law every record obeys — the sum
//! of its field sizes, each field the sum of ITS field sizes, bottoming out at
//! [`crate::layout::WORD_BYTES`]. Nothing here is a hand-written footprint.
//! The previous `SIZE = 16` was wrong twice over: wrong in value (it described
//! two BASE WORDS, not two `Region`s, so arming the second field wrote its
//! size word one word PAST the cell) and wrong in kind (a hand-asserted
//! constant standing where a computed size belongs). That stray word was
//! invisible only while `ck_test_cell` was the last object in a test binary's
//! `.bss`; arming the tick sites puts `ck_tick_table` immediately after it,
//! and the overwritten count word took the bounded-capacity trap on the first
//! registration.
//!
//! **DET-4 interim.** Deriving the footprint in Rust is the sanctioned interim,
//! not the destination: when the sizes slices reach this (`plan_sizes` Stage 3 —
//! structural Σ), the geometry comes from the compiler's own computed layout
//! of the declared fields and these constants die into it. Until then the Rust
//! DERIVES the number from the fields it writes; it does not assert one.
//!
//! **Sequential-tests interim, stated honestly:** one process, one cell, one
//! running test — the `ck_arena_cell` / `ck_raise_cell` precedent. Tests run
//! strictly sequentially (the emitted entry calls `Test::run_one` in turn), so
//! the cell always addresses the running test's fresh regions; the multi-actor
//! scheduler owns per-actor state instead.

use crate::layout::WORD_BYTES;

/// The cell's symbol name in the emitted object (one per program,
/// `Linkage::Local`, writable, zero-initialized).
pub const SYMBOL: &str = "ck_test_cell";

/// `Region`'s own fields — `offset` and `size`, one machine word each. The
/// bottom of the Σ; everything below is summation, not assertion.
const REGION_FIELD_BYTES: [u32; 2] = [WORD_BYTES, WORD_BYTES];

/// One `Region`'s footprint: Σ over its fields. (`crate::arena_cell` holds
/// exactly one of these and still spells its own footprint as a literal — the
/// two unify when `plan_sizes` Stage 3 computes both.)
const REGION_BYTES: u32 = REGION_FIELD_BYTES[0] + REGION_FIELD_BYTES[1];

/// The cell's fields, in declaration order — `head`, then `entries`, each a
/// whole `Region`. The one place the cell's shape is stated; both the offsets
/// and the total below are read off THIS.
const FIELD_BYTES: [u32; 2] = [REGION_BYTES, REGION_BYTES];

/// Byte offset of the head region — the first field, so zero.
pub const HEAD: u32 = 0;

/// Byte offset of the entries region — past the head field, never a literal.
pub const ENTRIES: u32 = FIELD_BYTES[0];

/// The cell's total byte size — Σ over [`FIELD_BYTES`], the same law a record
/// folds by.
pub const SIZE: u32 = FIELD_BYTES[0] + FIELD_BYTES[1];
