//! The **test cell** layout law (FS-test) — the two writable pointer words
//! holding the RUNNING `test fn`'s per-test regions, armed by the CkLang
//! `Test.ck` around each test and read by the CkLang `Assert.ck`.
//!
//! `Assert::check` observations are emitted from arbitrary call sites inside a
//! test body (via the codegen assert tier's retargeted call), so the per-test
//! state cannot be threaded as a parameter — CkLang has no mutable globals,
//! exactly the [`crate::arena_cell`] situation. The pass desugars `Test.ck`'s
//! `= intrinsic` special forms over this cell instead
//! (the test cell's [`crate::floor_ir::ExprKind::CellBase`], `lower::test_lower`):
//!
//! - word 0 ([`HEAD`]): the test's **head region** base — the `TestFailed`
//!   record head under construction plus the per-test header words (actor id,
//!   failed flag, entry cursor, entry count) at the region's tail.
//! - word 1 ([`ENTRIES`]): the test's **entries region** base — the
//!   wire-encoded `FailedAssert` entries accumulated as soft asserts fail.
//!
//! The region layout law itself is stated once, in `tests/corpus/stdlib/Test.ck`'s
//! header; `docs/testing.md` carries the model. Nothing here knows the offsets
//! inside a region — only where the two bases live.
//!
//! **Sequential-tests interim, stated honestly:** one process, one cell, one
//! running test — the `ck_arena_cell` / `ck_raise_cell` precedent. Tests run
//! strictly sequentially (the emitted entry calls `Test::run_one` in turn), so
//! the cell always addresses the running test's fresh regions; the multi-actor
//! scheduler owns per-actor state instead.

/// The cell's symbol name in the emitted object (one per program,
/// `Linkage::Local`, writable, zero-initialized).
pub const SYMBOL: &str = "ck_test_cell";

/// The cell's total byte size — two pointer words.
pub const SIZE: u32 = 16;

/// Byte offset of the head-region word.
pub const HEAD: u32 = 0;

/// Byte offset of the entries-region word.
pub const ENTRIES: u32 = 8;
