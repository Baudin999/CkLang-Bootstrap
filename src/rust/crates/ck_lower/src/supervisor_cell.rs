//! The **Supervisor registry cell** layout law (the routing slice,
//! `plan_actor_state.md` §4/§8 steps 2–3) — the one program-global, bounded
//! table holding the live-instance registry the Supervisor owns.
//!
//! The registry is conceptually the Supervisor's own actor-scope `let mut`
//! (`plan_actor_state.md` §4): the Supervisor is one-per-program, its scope IS
//! the program, and a program-scope binding's allocation is the program-global
//! cell — the same generic [`crate::floor_ir::ExprKind::CellBase`] law the
//! raise and arena cells ride. CkLang cannot spell the cell's address in
//! surface text, so the §2a load-time desugar (the one sanctioned synthesis
//! channel, `lower::seats`) marks each generated lifecycle call whose first
//! argument is the cell base; the pass rewrites that argument to this cell's
//! `CellBase` node. Every registry operation itself is plain CkLang in
//! `Supervisor.ck` over an ordinary `cell: usize` parameter — no compound
//! intrinsic, no by-name arm.
//!
//! Layout (id-indexed bounded table — no hashing, no dynamic Map):
//!   word 0 (offset  0): next-id mint counter (ids 1..=CAP; 0 = "transient,
//!                       never registered" — a receive-less actor's id)
//!   word 1 (offset  8): live count — the §3a program-exit probe
//!   word 2 (offset 16): row for id 0 — permanently zero (the transient id)
//!   word 2+i          : row for id i — the instance's region base, 0 = dead

/// The cell's symbol name in the emitted object (one per program,
/// `Linkage::Local`, writable, zero-initialized — so the mint counter, live
/// count, and every row start 0 with no install step).
pub const SYMBOL: &str = "ck_supervisor_cell";

/// The bounded instance capacity — ids 1..=CAP; registering past it raises
/// `Registry::Full` in `Supervisor.ck` (bounded-everything, CLAUDE.md).
pub const CAPACITY: u32 = 64;

/// The cell's total byte size: the two header words + the id-0 row + one row
/// per id (8 bytes each).
pub const SIZE: u32 = 8 * (3 + CAPACITY);
