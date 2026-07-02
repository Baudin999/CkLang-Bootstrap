// Meta — impl: the meta-stream wire framing in CkLang (FS6). Public surface +
// prose in Meta.ckh. Ordinary CkLang over the floor: `Sys::openat` opens the
// stream, an `mmap`'d region holds one record's bytes, `Memory::store` word
// writes lay down the framing, and `Sys::write_bytes` appends it — the proof
// the wire codec is not a native runtime library (it was `ck_rt::wire::frame`
// in Rust; the libc paths keep that until FS8).
//
// WIRE RECORD (bit-compatible with ck_rt::wire, which the host reader decodes):
//   [0..4)   body_len  u32 LE   — the byte count of the body that follows the ts
//   [4..12)  timestamp u64 LE   — nanoseconds since the epoch (0 = unstamped)
//   [12]     tag       u8       — the MetaEvent variant discriminant
//   … then the variant's fields. For ActorCrashed (tag 10):
//   [13..17) actor     u32 LE
//   [17..21) error_len u32 LE   (a `put_str` length prefix)
//   … error bytes …             (0 bytes here — empty string, FS6 residue)
//   [21..25) hint_len  u32 LE
//   … hint bytes …              (0 bytes here — empty string)
//   [25..29) site.file  u32 LE
//   [29..33) site.start u32 LE
//   [33..37) site.end   u32 LE
//
// FRAMING WITHOUT NARROW STORES (the honest word-store encoding, stdlib.md §8
// FS6). The floor's only writer is `Memory::store::<Int>` — an 8-byte word
// store. A u32/u8 field is written by storing its 8-byte word at the field's
// offset in STRICTLY INCREASING offset order: each store's low bytes ARE the
// field, its high bytes are zero (every value < 2^32), and the NEXT store (4+
// bytes higher) overwrites those high bytes. `os_acquire` hands back a
// zero-filled region (MAP_ANONYMOUS), so the skipped zero fields (the
// timestamp, the two empty-string lengths, site.file) need no store at all.
// The final store writes past the record's 37th byte into the region's slack;
// `write_bytes` sends exactly 37 bytes, so the slack never ships.
//
// The `error` / `hint` strings ship empty: copying their runtime bytes into the
// region needs a String→region copy the surface cannot yet spell (a later
// slice), so the bootstrap emits a length-0 string rather than fabricate one.

mod Meta

// Emit one `ActorCrashed` record for `actor`. Opens the stream (best-effort:
// a negative fd from a failed open makes the writes no-ops, the meta channel
// never crashes the program it observes), frames the record into a fresh
// zero-filled region, and appends its 37 bytes.
//
// The literal constants are OS/wire ABI facts, inlined (the freestanding
// lowering folds literals, not module `const` refs):
//   openat(-100 = AT_FDCWD, "meta.stream\0", 1089 = O_WRONLY|O_CREAT|O_APPEND,
//          420 = 0644)
//   body_len = 25, record_len = 37, ActorCrashed tag = 10, site = {0, 1, 2}.
fn crashed(actor_id: Int) -> Unit {
  let fd = Sys::openat(-100, "meta.stream\0", 1089, 420);
  let region = Memory::os_acquire(64);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 0), 25);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 12), 10);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 13), actor_id);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 29), 1);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 33), 2);
  Sys::write_bytes(fd, region, 37);
}
