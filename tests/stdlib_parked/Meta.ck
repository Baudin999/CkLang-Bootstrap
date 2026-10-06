// Meta — impl: the meta-stream wire framing in CkLang (FS6 + FS7b). Public
// surface + prose in Meta.ckh. Ordinary CkLang over the floor: `Floor::openat`
// opens the stream, an `mmap`'d region holds one record's bytes,
// `Floor::store` word writes lay down the framing, and `Floor::write_bytes`
// appends it — the proof the wire codec is not a native runtime library (it
// was `ck_rt::wire::frame` in Rust; the libc paths keep that until FS8).
//
// WIRE RECORDS (bit-compatible with ck_rt::wire, which the host reader
// decodes). Every record: [0..4) body_len u32 LE · [4..12) timestamp u64 LE
// (ns since the Unix epoch — REAL since MA3b: every emit stamps `Time::now()`
// at offset 4, closing the FS6 "timestamp 0" residue) · [12] tag u8 · then
// the variant's fields. The per-variant bodies this floor frames (offsets
// from the record start):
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
// FS6). The floor's only writer is `Floor::store::<Int>` — an 8-byte word
// store. A u32/u8 field is written by storing its 8-byte word at the field's
// offset in STRICTLY INCREASING offset order: each store's low bytes ARE the
// field, its high bytes are zero (every value < 2^32; the ArenaHighWater
// bytes word and the MA3b timestamp at offset 4 are the two genuine u64s and
// land as one exact word each), and the
// NEXT store (4+ bytes higher) overwrites those high bytes. `os_acquire`
// hands back a zero-filled region (MAP_ANONYMOUS), so a field that is
// statically zero (an empty-string length, an absent-parent
// flag, the root's actor id 0) needs no store at all. The final store may
// write past the record's end into the region's slack; `write_bytes` sends
// exactly the record's bytes, so the slack never ships.
//
// FD DESIGN (FS7b, chosen + documented): each emit fn is SELF-CONTAINED — it
// `openat`s the stream (O_APPEND, so per-emit opens compose into one ordered
// stream), acquires a fresh 64-byte region, frames, writes, closes the fd,
// and releases the region. The deferred `ck_meta_fd_cell` persistent-fd
// design stays deferred: it needs a second writable cell + new pass special
// forms, while per-emit opens are correct as-is for the single-actor
// bootstrap's ≤7 events per run. Since MA1.0 (2026-07-03) every emit
// `Floor::close`s its fd after its writes (the `close`(3) leaf — the FS7b
// "per-emit fd unclosed" residue is CLOSED); a negative fd from a failed open
// is passed to `close` too, which the kernel rejects harmlessly (`-EBADF`,
// result discarded) — the meta channel never crashes the program it observes.
//
// The lifecycle records' `kind` / `error` / `hint` strings ship empty. The
// String→region byte copy itself EXISTS since FS-test (`append_str`, below —
// the test records carry real names/predicates/hints through it); what is
// still missing is the VALUES: the actor's kind name is not threaded into
// `Supervisor::run`, and the crash `error`/`hint` live as raw `(ptr, len)`
// words in the raise cell with no surface String constructor. A length-0
// string is emitted rather than fabricated.
//
// The literal constants are OS/wire ABI facts, inlined (the freestanding
// lowering folds literals, not module `const` refs):
//   openat(-100 = AT_FDCWD, "meta.stream\0", 1089 = O_WRONLY|O_CREAT|O_APPEND,
//          420 = 0644)

mod Meta

// Emit the root supervisor's `ActorSpawned` (actor 0, kind "", no parent).
// Every field beyond the body length and the timestamp is statically zero —
// two stores frame the whole record.
fn spawned_root() -> Unit {
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  let region = Alloc::os_acquire(64::usize);
  Floor::store::<Int>(Floor::address_at(region, 0::usize), 10);
  Floor::store::<Int>(Floor::address_at(region, 4::usize), Time::now());
  Floor::write_bytes(fd, region, 22);
  Floor::close(fd);
  Alloc::os_release(region);
}

// Emit a child `ActorSpawned` (kind "", parented to `parent_id`): actor at
// 13, the parent-present flag (1) at 21, the parent id at 22.
fn spawned(actor_id: Int, parent_id: Int) -> Unit {
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  let region = Alloc::os_acquire(64::usize);
  Floor::store::<Int>(Floor::address_at(region, 0::usize), 14);
  Floor::store::<Int>(Floor::address_at(region, 4::usize), Time::now());
  Floor::store::<Int>(Floor::address_at(region, 13::usize), actor_id);
  Floor::store::<Int>(Floor::address_at(region, 21::usize), 1);
  Floor::store::<Int>(Floor::address_at(region, 22::usize), parent_id);
  Floor::write_bytes(fd, region, 26);
  Floor::close(fd);
  Alloc::os_release(region);
}

// Emit `ActorDespawned` with the wire reason code (0 Normal · 2 Crashed —
// ck_rt::wire's REASON_* discriminants, an ABI fact the caller inlines).
fn despawned(actor_id: Int, reason: Int) -> Unit {
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  let region = Alloc::os_acquire(64::usize);
  Floor::store::<Int>(Floor::address_at(region, 0::usize), 6);
  Floor::store::<Int>(Floor::address_at(region, 4::usize), Time::now());
  Floor::store::<Int>(Floor::address_at(region, 12::usize), 1);
  Floor::store::<Int>(Floor::address_at(region, 13::usize), actor_id);
  Floor::store::<Int>(Floor::address_at(region, 17::usize), reason);
  Floor::write_bytes(fd, region, 18);
  Floor::close(fd);
  Alloc::os_release(region);
}

// Emit `ArenaHighWater` — the actor's measured peak in `bytes`. The bytes
// field is the wire's one u64: the word store at 17 IS the field, exactly.
fn arena_high_water(actor_id: Int, bytes: Int) -> Unit {
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  let region = Alloc::os_acquire(64::usize);
  Floor::store::<Int>(Floor::address_at(region, 0::usize), 13);
  Floor::store::<Int>(Floor::address_at(region, 4::usize), Time::now());
  Floor::store::<Int>(Floor::address_at(region, 12::usize), 8);
  Floor::store::<Int>(Floor::address_at(region, 13::usize), actor_id);
  Floor::store::<Int>(Floor::address_at(region, 17::usize), bytes);
  Floor::write_bytes(fd, region, 25);
  Floor::close(fd);
  Alloc::os_release(region);
}

// Emit `ArenaReclaimed` — the actor's whole region went back to the OS.
fn arena_reclaimed(actor_id: Int) -> Unit {
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  let region = Alloc::os_acquire(64::usize);
  Floor::store::<Int>(Floor::address_at(region, 0::usize), 5);
  Floor::store::<Int>(Floor::address_at(region, 4::usize), Time::now());
  Floor::store::<Int>(Floor::address_at(region, 12::usize), 9);
  Floor::store::<Int>(Floor::address_at(region, 13::usize), actor_id);
  Floor::write_bytes(fd, region, 17);
  Floor::close(fd);
  Alloc::os_release(region);
}

// Emit one `ActorCrashed` record with the FS6 bootstrap's synthetic site
// {file 0, start 1, end 2} — the shape the FS6 gate pinned. Real crash paths
// (the FS7b supervisor teardown) call `crashed_at` with the raise cell's
// actual site words instead.
fn crashed(actor_id: Int) -> Unit {
  crashed_at(actor_id, 0, 1, 2);
}

// --- FS-test: the test observation triad + the string forms ---------------
//
// TEST RECORDS (same wire, ck_rt::wire's tags — offsets from record start):
//
//   TestStarted (tag 5) / TestPassed (tag 6) — test_started / test_passed:
//     [13..17) actor u32 · [17..21) name_len u32 · [21..21+n) name bytes
//     body 9+n / record 21+n
//   AssertEvaluated (tag 4) — assert_evaluated:
//     [13..17) actor u32 · [17] kind u8 (0 Soft) · [18..22) pred_len u32
//     [22..22+p) predicate bytes · [22+p] passed u8 · [23+p] hint present u8 (1)
//     [24+p..28+p) hint_len u32 · [28+p..28+p+h) hint bytes
//     [28+p+h..40+p+h) site file/start/end u32×3
//     body 28+p+h / record 40+p+h
//
// The name/predicate/hint strings are REAL here — the FS6/FS7b "no
// String→region byte copy" residue closed at FS-test, and since MA1.5b the
// copy is REAL CkLang: `str_len` / `append_str` below are ordinary fns over
// the `Bytes.ck` unit (its `copy` is a `while<65536>` of `::<u8>`
// loads/stores; `of_str`/`str_len` are pure-CkLang String rep reads over the
// newtype convention) — the pass's LC4 byte-copy / `StrPair` special forms
// are RETIRED.
// The word-store framing law from the header holds unchanged: every store's
// offset strictly increases, `append_str` overwrites the previous store's
// zero high-bytes, and the final store's spill past the record end never
// ships.

// The String value's byte length — the `Bytes.ck` rep read, delegated.
fn str_len(s: String) -> Int {
  Bytes::str_len(s)
}

// Copy `s`'s bytes into `region` starting at byte `offset` — the pure-CkLang
// `Bytes::copy` over the String's content words. Bounded by `copy`'s 65536
// ceiling (far above any wire record's text).
fn append_str(region: Region, offset: Int, s: String) -> Unit {
  Bytes::copy(Bytes::of_str(s), region, offset, Bytes::str_len(s));
}

// Emit one test-lifecycle record with the given wire tag (5 TestStarted ·
// 6 TestPassed — same field layout), carrying the REAL test name.
fn test_event(tag: Int, actor_id: Int, name: String) -> Unit {
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  let region = Alloc::os_acquire(4096::usize);
  let n = str_len(name);
  Floor::store::<Int>(Floor::address_at(region, 0::usize), 9 + n);
  Floor::store::<Int>(Floor::address_at(region, 4::usize), Time::now());
  Floor::store::<Int>(Floor::address_at(region, 12::usize), tag);
  Floor::store::<Int>(Floor::address_at(region, 13::usize), actor_id);
  Floor::store::<Int>(Floor::address_at(region, 17::usize), n);
  append_str(region, 21, name);
  Floor::write_bytes(fd, region, 21 + n);
  Floor::close(fd);
  Alloc::os_release(region);
}

// Emit `TestStarted` (tag 5) with the real test name.
fn test_started(actor_id: Int, name: String) -> Unit {
  test_event(5, actor_id, name);
}

// Emit `TestPassed` (tag 6) with the real test name.
fn test_passed(actor_id: Int, name: String) -> Unit {
  test_event(6, actor_id, name);
}

// Emit one `AssertEvaluated` record (tag 4): kind Soft (0), the REAL
// predicate text, the evaluated `passed` word (0/1), the REAL hint (wire
// `Option<String>`, always present — the libc leaf's shape), and the assert
// call site's span words.
fn assert_evaluated(actor_id: Int, passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int) -> Unit {
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  let region = Alloc::os_acquire(4096::usize);
  let p = str_len(text);
  let h = str_len(hint);
  Floor::store::<Int>(Floor::address_at(region, 0::usize), (28 + p) + h);
  Floor::store::<Int>(Floor::address_at(region, 4::usize), Time::now());
  Floor::store::<Int>(Floor::address_at(region, 12::usize), 4);
  Floor::store::<Int>(Floor::address_at(region, 13::usize), actor_id);
  Floor::store::<Int>(Floor::address_at(region, 18::usize), p);
  append_str(region, 22, text);
  Floor::store::<Int>(Floor::address_at(region, 22::usize + p::usize), passed);
  Floor::store::<Int>(Floor::address_at(region, 23::usize + p::usize), 1);
  Floor::store::<Int>(Floor::address_at(region, 24::usize + p::usize), h);
  append_str(region, 28 + p, hint);
  Floor::store::<Int>(Floor::address_at(region, (28::usize + p::usize) + h::usize), site_file);
  Floor::store::<Int>(Floor::address_at(region, (32::usize + p::usize) + h::usize), site_start);
  Floor::store::<Int>(Floor::address_at(region, (36::usize + p::usize) + h::usize), site_end);
  Floor::write_bytes(fd, region, (40 + p) + h);
  Floor::close(fd);
  Alloc::os_release(region);
}

// Emit one `ActorCrashed` record carrying a real raise-site span (the cell's
// file/start/end words). The `error`/`hint` strings ship empty (residue, see
// the header); best-effort like every emit: a negative fd from a failed open
// makes the writes no-ops — the meta channel never crashes the program it
// observes.
fn crashed_at(actor_id: Int, site_file: Int, site_start: Int, site_end: Int) -> Unit {
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  let region = Alloc::os_acquire(64::usize);
  Floor::store::<Int>(Floor::address_at(region, 0::usize), 25);
  Floor::store::<Int>(Floor::address_at(region, 4::usize), Time::now());
  Floor::store::<Int>(Floor::address_at(region, 12::usize), 10);
  Floor::store::<Int>(Floor::address_at(region, 13::usize), actor_id);
  Floor::store::<Int>(Floor::address_at(region, 25::usize), site_file);
  Floor::store::<Int>(Floor::address_at(region, 29::usize), site_start);
  Floor::store::<Int>(Floor::address_at(region, 33::usize), site_end);
  Floor::write_bytes(fd, region, 37);
  Floor::close(fd);
  Alloc::os_release(region);
}
