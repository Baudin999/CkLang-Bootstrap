//! The **program plex** — the composed region every declared roster instance
//! is a FIELD of (owner ruling #43, 2026-08-14).
//!
//! > To send to an actor you must know where its mailbox is; in the finished
//! > language the compiler placed every slot, so a declared roster instance's
//! > location is a NUMBER THE COMPILER KNOWS — never a runtime handle to thread
//! > through frames. The bootstrap's per-actor `mmap` is scaffolding, not the
//! > language.
//!
//! # There is no placement law here — there is the record law
//!
//! `Program.ck` declares the instances; the program is the plex holding them.
//! So the roster **is a record**, its instances **are its fields**, and an
//! instance's address is what a field's address always is: `Σ of the sizes of
//! everything declared before it`. Nothing in this slice computes an offset by
//! a rule of its own — the driver folds the SAME per-actor Σ that
//! `ckc sizes` / `--mem` already report
//! (`ck_types::arena_size_with_mailbox` — state record + mailbox ring), in
//! `Roster::started` order, and the running total IS the offset. That is
//! `CLAUDE.md` §4's `program_size = Σ actors` made real:
//!
//! ```text
//! actor_size  = header + sizeof(state) + Σ concurrency(R) × block_size(R)
//! offset(k)   = Σ over j < k of actor_size(j)          ← the record-offset law
//! plex bytes  = Σ over every declared instance          ← program_size
//! ```
//!
//! A hand-asserted capacity would be DET-4's family (owner ruling #25); there
//! is no constant in this module for exactly that reason. The plex's size is
//! carried as DATA on the seat the driver settles, because it is a fact of one
//! program's roster, not a law of the compiler.
//!
//! # What the backend does with it
//!
//! The plex is a compiler-known region, and the emitter already has exactly one
//! way to put a compiler-known region in an object: the generic
//! [`crate::floor_ir::ExprKind::CellBase`] node (`ck_codegen::cell`), which
//! declares one named, writable, zero-initialized `Linkage::Local` data object
//! per symbol and reuses it after. The zero-initialization is load-bearing in
//! the same way a fresh mapping's zeroes were: the generated `ck_start_at`
//! installs the mailbox headers over slot words that must start free.
//!
//! A program whose roster declares nothing never seats a placement, so the
//! symbol is never declared and the binary is byte-identical to one built
//! before placement existed (owner ruling #34's opt-in law, unchanged).

/// The plex's object symbol — one per program, the generic cell mechanism's
/// `(symbol, size)` pair completed by the roster's own Σ at the seat.
pub const SYMBOL: &str = "ck_program_plex";
