//! The **raise cell** layout law (LC10) — the one writable global the
//! error-return transform stores a pending raise into.
//!
//! LC10's chosen propagation mechanism is an **error-return transform over a
//! well-known cell** (`docs/decisions/decisions-error-and-type-model.md` §0 locked the
//! *semantics*; the mechanism is the pass's private choice — there are no
//! unwind tables in the freestanding target). `Panic::raise` stores the
//! pending raise here and returns a dummy word; every sanctioned call to a
//! may-raise fn is followed by a pass-emitted check of the tag word, which
//! runs the frame's registered `defer`s and either dispatches into a matching
//! lexically-enclosing `trap` handler or propagates by returning its own
//! dummy. At the boundary (entry wrapper / actor behavior) codegen checks the
//! tag once more and reports the crash (`ck_codegen`, `CrashSink`).
//!
//! Both `ck_lower` (the pass emits `Load`/`Store` at these offsets through
//! the raise cell's [`crate::floor_ir::ExprKind::CellBase`]) and `ck_codegen` (the boundary
//! check + the cell's data-object definition) read this module — the layout
//! is stated once, never re-derived.
//!
//! Layout (all offsets in bytes; every slot one `i64`/pointer word):
//!
//! | offset | slot |
//! |---|---|
//! | 0  | `tag` — `0` = no pending raise, else the raised payload type's tag |
//! | 8  | `name_ptr` / 16 `name_len` — the payload type's display name |
//! | 24 | `hint_ptr` / 32 `hint_len` — the raise's mandatory hint `String` |
//! | 40 | `span_file` / 48 `span_start` / 56 `span_end` — the raise site span |
//! | 64 | payload area ([`PAYLOAD_WORDS`] words) — the raised value's words |
//! | 96 | [`TRAIL_DEPTH`] — how many crash-trail frames are live |
//! | 104 | the crash trail — `capacity × `[`FRAME_BYTES`], innermost first |
//!
//! # The crash trail (`plan_call_stack.md` §2.2, ruling #46 (2))
//!
//! The trail is a **`Ring` over the cell's own region**: `capacity` fixed
//! blocks of six words, written innermost-first as the error-return transform
//! unwinds, over-written on the next raise and never freed. Each block is one
//! `Types.ck` `Frame` — two spans and nothing else, because **no strings enter
//! the binary** (ruling #46 (3)): the reader holds the source and derives the
//! name, the line and the column from `(file, start, end)`.
//!
//! `capacity` is **derived, never magic** (`CLAUDE.md` §1 rule 3): it is the
//! unit's maximum call depth in FRAMES, the number
//! `ck_types::trail_depth` folds over the same closure-wide call graph
//! `ckc sizes` prices the bytes with — *"the stack's size and the trace's
//! capacity are the same number, computed once."* A unit whose depth is not
//! provable (an unbounded chain, an unpriced indirect edge) and an actor unit
//! (whose handler roots do not exist until Stage 4) get capacity `0`: an
//! honest empty trail, never a guessed one.
//!
//! The cell's size is therefore [`size_for`]`(capacity)`, not a constant. A
//! program that never touches the cell still declares none at all, so a
//! raise-free binary is byte-identical.
//!
//! A one-word payload (a bare-variant tag) occupies the first payload word; a
//! record payload is copied field-by-field in **declaration order** (the
//! [`crate::layout::RecordLayout`] the driver planned from the decl — both
//! the raise site and the trap binder use the same plan, so the copy-out is
//! offset-stable). A record wider than the payload area is an honest
//! [`crate::LowerError`], never a truncated copy.

/// The cell's symbol name in the emitted object (one per program, `Linkage::
/// Local`, writable, zero-initialized).
pub const SYMBOL: &str = "ck_raise_cell";

/// Byte offset of the tag word (`0` = clear).
pub const TAG: u32 = 0;
/// Byte offset of the payload type-name pointer word.
pub const NAME_PTR: u32 = 8;
/// Byte offset of the payload type-name length word.
pub const NAME_LEN: u32 = 16;
/// Byte offset of the hint pointer word.
pub const HINT_PTR: u32 = 24;
/// Byte offset of the hint length word.
pub const HINT_LEN: u32 = 32;
/// Byte offset of the raise site's file-id word.
pub const SPAN_FILE: u32 = 40;
/// Byte offset of the raise site's span-start word.
pub const SPAN_START: u32 = 48;
/// Byte offset of the raise site's span-end word.
pub const SPAN_END: u32 = 56;
/// Byte offset of the payload area (the raised value's words).
pub const PAYLOAD: u32 = 64;
/// The payload area's capacity in 8-byte words.
pub const PAYLOAD_WORDS: u32 = 4;

/// Byte offset of the crash trail's live-frame count (`0` = empty trail).
pub const TRAIL_DEPTH: u32 = PAYLOAD + PAYLOAD_WORDS * 8;
/// Byte offset of the first trail frame — also the cell's header size, the
/// whole cell when the capacity is `0`.
pub const FRAMES: u32 = TRAIL_DEPTH + 8;
/// One trail frame's words: `fn_site` (file, start, end) then `call_site`
/// (file, start, end) — the `Types.ck` `Frame` record, span-only.
pub const FRAME_WORDS: u32 = 6;
/// One trail frame's stride in bytes — the `Ring`'s block size.
pub const FRAME_BYTES: u32 = FRAME_WORDS * 8;
/// Byte offsets **within** one trail frame.
pub const FRAME_FN_FILE: u32 = 0;
/// Byte offset of a frame's `fn_site.start`.
pub const FRAME_FN_START: u32 = 8;
/// Byte offset of a frame's `fn_site.end`.
pub const FRAME_FN_END: u32 = 16;
/// Byte offset of a frame's `call_site.file`.
pub const FRAME_CALL_FILE: u32 = 24;
/// Byte offset of a frame's `call_site.start`.
pub const FRAME_CALL_START: u32 = 32;
/// Byte offset of a frame's `call_site.end`.
pub const FRAME_CALL_END: u32 = 40;

/// The cell's total byte size for a trail of `capacity` frames — the header
/// plus the `Ring`'s blocks. `capacity` is the unit's derived maximum call
/// depth; see this module's header for why it is never a literal.
#[must_use]
pub const fn size_for(capacity: u32) -> u32 {
    FRAMES + capacity * FRAME_BYTES
}
