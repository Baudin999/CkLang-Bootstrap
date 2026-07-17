//! The **current-arena cell** layout law (FS5-Arena) — the one writable
//! pointer word holding the running program's installed arena (the region base
//! `Arena::install` returned).
//!
//! On the freestanding `fn main` path the compiler's arena allocation
//! ([`crate::floor_ir::ExprKind::Alloc`]) retargets in the pass to an ordinary
//! `Call` on the CkLang `Arena::alloc(arena, bytes)` — the `docs/lowering.md` §4
//! seam, closed at FS5-Arena. `Arena::alloc`'s first argument is the current
//! arena, which CkLang cannot spell (there are no mutable globals in the
//! surface): the pass reads it from this cell
//! (the arena cell's [`crate::floor_ir::ExprKind::CellBase`] + a `Load`), and the freestanding
//! entry wrapper stores `Arena::install()`'s result here before the body runs
//! (`ck_codegen`).
//!
//! **Single-actor interim, stated honestly:** one process, one cell, one
//! arena — the `ck_mock_state_*` / `ck_raise_cell` precedent. The `FS7a`
//! supervisor (and the eventual scheduler) owns a per-actor arena instead;
//! this cell is the `fn main` bootstrap shape and dies into that design, not
//! beside it. Layout: exactly one pointer word at offset 0.

/// The cell's symbol name in the emitted object (one per program,
/// `Linkage::Local`, writable, zero-initialized).
pub const SYMBOL: &str = "ck_arena_cell";

/// The cell's total byte size — the installed arena's **whole `Region` value**
/// (`{ offset, size }`), two pointer words. `Arena::install` returns a `Region`
/// (built by `Alloc::os_acquire = Region { offset: Floor::mmap(bytes), size:
/// bytes }`), and `Arena::alloc(arena: Region, …)` takes one by value; a
/// value-typed record crosses a `fn` boundary as its flattened word sequence
/// (FC-a), so the cell holds both words and the synthesized `Arena::alloc` call
/// passes the full `Region` its callee ABI expects. Word 0 (offset — the region
/// base) is what every other cell reader loads; word 1 (size) rides the
/// arena-alloc call's Region-flattening.
pub const SIZE: u32 = 16;
