// Meta — impl: the meta-stream wire framing in CkLang (FS6 + FS7b). Public
// surface + prose in Meta.ckh. Ordinary CkLang over the floor: `Sys::openat`
// opens the stream, an `mmap`'d region holds one record's bytes,
// `Memory::store` word writes lay down the framing, and `Sys::write_bytes`
// appends it — the proof the wire codec is not a native runtime library (it
// was `ck_rt::wire::frame` in Rust; the libc paths keep that until FS8).
//
// WIRE RECORDS (bit-compatible with ck_rt::wire, which the host reader
// decodes). Every record: [0..4) body_len u32 LE · [4..12) timestamp u64 LE
// (0 = unstamped) · [12] tag u8 · then the variant's fields. The per-variant
// bodies this floor frames (offsets from the record start):
//
//   ActorSpawned (tag 0) — spawned_root / spawned:
//     [13..17) actor u32 · [17..21) kind_len u32 (0 — empty string, residue)
//     [21] parent flag u8 (0 absent / 1 present) · [22..26) parent u32
//     body 10 / record 22 (root, absent) · body 14 / record 26 (child, present)
//   ActorDespawned (tag 1) — despawned:
//     [13..17) actor u32 · [17] reason u8 (0 Normal · 2 Crashed)
//     body 6 / record 18
//   ArenaHighWater (tag 8) — arena_high_water:
//     [13..17) actor u32 · [17..25) bytes u64 — one full word store, exactly
//     body 13 / record 25
//   ArenaReclaimed (tag 9) — arena_reclaimed:
//     [13..17) actor u32 · body 5 / record 17
//   ActorCrashed (tag 10) — crashed / crashed_at:
//     [13..17) actor u32 · [17..21) error_len u32 (0 — empty, residue)
//     [21..25) hint_len u32 (0 — empty, residue)
//     [25..29) site.file u32 · [29..33) site.start u32 · [33..37) site.end u32
//     body 25 / record 37
//
// FRAMING WITHOUT NARROW STORES (the honest word-store encoding, stdlib.md §8
// FS6). The floor's only writer is `Memory::store::<Int>` — an 8-byte word
// store. A u32/u8 field is written by storing its 8-byte word at the field's
// offset in STRICTLY INCREASING offset order: each store's low bytes ARE the
// field, its high bytes are zero (every value < 2^32; the ArenaHighWater
// bytes word is the one genuine u64 and lands as one exact word), and the
// NEXT store (4+ bytes higher) overwrites those high bytes. `os_acquire`
// hands back a zero-filled region (MAP_ANONYMOUS), so a field that is
// statically zero (the timestamp, an empty-string length, an absent-parent
// flag, the root's actor id 0) needs no store at all. The final store may
// write past the record's end into the region's slack; `write_bytes` sends
// exactly the record's bytes, so the slack never ships.
//
// FD DESIGN (FS7b, chosen + documented): each emit fn is SELF-CONTAINED — it
// `openat`s the stream (O_APPEND, so per-emit opens compose into one ordered
// stream), acquires a fresh 64-byte region, frames, writes, and releases the
// region. The deferred `ck_meta_fd_cell` persistent-fd design stays deferred:
// it needs a second writable cell + new pass special forms, while per-emit
// opens are correct as-is for the single-actor bootstrap's ≤7 events per run.
// The per-emit fd is NOT closed (no `close` syscall leaf yet) — a bounded,
// documented leak the process exit reclaims; the region IS released.
//
// The `kind` / `error` / `hint` strings ship empty: copying their runtime
// bytes into the region needs a String→region byte copy the surface cannot
// yet spell (no byte-width load/store loop; a later slice), so the bootstrap
// emits a length-0 string rather than fabricate one.
//
// The literal constants are OS/wire ABI facts, inlined (the freestanding
// lowering folds literals, not module `const` refs):
//   openat(-100 = AT_FDCWD, "meta.stream\0", 1089 = O_WRONLY|O_CREAT|O_APPEND,
//          420 = 0644)

mod Meta

// Emit the root supervisor's `ActorSpawned` (actor 0, kind "", no parent).
// Every field beyond the body length is statically zero — one store frames
// the whole record.
fn spawned_root() -> Unit {
  let fd = Sys::openat(-100, "meta.stream\0", 1089, 420);
  let region = Memory::os_acquire(64);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 0), 10);
  Sys::write_bytes(fd, region, 22);
  Memory::os_release(region, 64);
}

// Emit a child `ActorSpawned` (kind "", parented to `parent_id`): actor at
// 13, the parent-present flag (1) at 21, the parent id at 22.
fn spawned(actor_id: Int, parent_id: Int) -> Unit {
  let fd = Sys::openat(-100, "meta.stream\0", 1089, 420);
  let region = Memory::os_acquire(64);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 0), 14);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 13), actor_id);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 21), 1);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 22), parent_id);
  Sys::write_bytes(fd, region, 26);
  Memory::os_release(region, 64);
}

// Emit `ActorDespawned` with the wire reason code (0 Normal · 2 Crashed —
// ck_rt::wire's REASON_* discriminants, an ABI fact the caller inlines).
fn despawned(actor_id: Int, reason: Int) -> Unit {
  let fd = Sys::openat(-100, "meta.stream\0", 1089, 420);
  let region = Memory::os_acquire(64);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 0), 6);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 12), 1);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 13), actor_id);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 17), reason);
  Sys::write_bytes(fd, region, 18);
  Memory::os_release(region, 64);
}

// Emit `ArenaHighWater` — the actor's measured peak in `bytes`. The bytes
// field is the wire's one u64: the word store at 17 IS the field, exactly.
fn arena_high_water(actor_id: Int, bytes: Int) -> Unit {
  let fd = Sys::openat(-100, "meta.stream\0", 1089, 420);
  let region = Memory::os_acquire(64);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 0), 13);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 12), 8);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 13), actor_id);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 17), bytes);
  Sys::write_bytes(fd, region, 25);
  Memory::os_release(region, 64);
}

// Emit `ArenaReclaimed` — the actor's whole region went back to the OS.
fn arena_reclaimed(actor_id: Int) -> Unit {
  let fd = Sys::openat(-100, "meta.stream\0", 1089, 420);
  let region = Memory::os_acquire(64);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 0), 5);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 12), 9);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 13), actor_id);
  Sys::write_bytes(fd, region, 17);
  Memory::os_release(region, 64);
}

// Emit one `ActorCrashed` record with the FS6 bootstrap's synthetic site
// {file 0, start 1, end 2} — the shape the FS6 gate pinned. Real crash paths
// (the FS7b supervisor teardown) call `crashed_at` with the raise cell's
// actual site words instead.
fn crashed(actor_id: Int) -> Unit {
  crashed_at(actor_id, 0, 1, 2);
}

// Emit one `ActorCrashed` record carrying a real raise-site span (the cell's
// file/start/end words). The `error`/`hint` strings ship empty (residue, see
// the header); best-effort like every emit: a negative fd from a failed open
// makes the writes no-ops — the meta channel never crashes the program it
// observes.
fn crashed_at(actor_id: Int, site_file: Int, site_start: Int, site_end: Int) -> Unit {
  let fd = Sys::openat(-100, "meta.stream\0", 1089, 420);
  let region = Memory::os_acquire(64);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 0), 25);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 12), 10);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 13), actor_id);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 25), site_file);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 29), site_start);
  Memory::store::<Int>(Memory::handle_at::<Int>(region, 33), site_end);
  Sys::write_bytes(fd, region, 37);
  Memory::os_release(region, 64);
}
