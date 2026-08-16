// Meta — impl: the meta-stream wire framing in CkLang (FS6 + FS7b). Public
// surface + prose in Meta.ckh. Ordinary CkLang over the floor: `Floor::openat`
// opens the stream, `Floor::store` word writes lay the framing down in a
// region, and `Floor::write_bytes` appends it.
//
// THIS ROOT'S COPY IS DIVERGENT (plan_stdlib.md §2.2), in two ways, both of
// them the same fact:
//
//   1. THE STAGING REGION IS A PARAMETER, NOT AN ACQUISITION. On
//      `tests/corpus/stdlib` every emit fn `Alloc::os_acquire`s its own
//      64/4096-byte region and releases it — sixteen condemned sites, the
//      single largest row in the M1 inventory. Here the record is framed in
//      memory the COMPILER placed: the verdict aggregator's own `wire` state
//      field, sized and located by the actor's record fold (docs/sizes.md ·
//      "The composition": `actor_size = header + sizeof(state)`; a declared
//      instance's location is a compile-time fact, owner ruling #43). One
//      buffer, over-written per record, never freed — the ring discipline,
//      not an allocator.
//   2. THE STAMP IS A PARAMETER TOO. `Time::now` needs a placed timespec of
//      its own, and the caller is the page that has one. So this unit reads no
//      clock: it writes the `at` word it is handed.
//
// The consequence of (1) that the zero-fill did for free must now be written,
// and it IS written — see the framing law below.
//
// AND THE ROSTER IS THE CLOSURE'S, NOT THE BOOTSTRAP'S. The test triad ships
// here — `TestStarted` · `AssertEvaluated` · `TestPassed`, plus the
// `TestFailed` head the aggregator frames itself — and with it the one
// lifecycle event this closure's entry shell has a caller for:
// `spawned_root`, the root Supervisor's own `ActorSpawned`. The rest of the
// lifecycle set (`spawned`/`despawned`/`arena_*`/`crashed*`) still has none,
// and plan_stdlib.md §3 admits surface by demand, never speculatively — those
// emits enter with the first page that emits one.
//
// WIRE RECORDS (bit-compatible with ck_rt::wire, which the host reader
// decodes — `ck_driver::harness` reconciles the suite off exactly these).
// Every record: [0..4) body_len u32 LE · [4..12) timestamp u64 LE (ns since
// the Unix epoch) · [12] tag u8 · then the variant's fields:
//
//   ActorSpawned (tag 0) — spawned_root:
//     [13..17) actor u32 (0 — the root) · [17..21) kind_len u32 (0 — empty
//     string, residue) · [21] parent flag u8 (0 — nothing above the root)
//     body 10 / record 22
//   TestStarted (tag 5) / TestPassed (tag 6) — test_event:
//     [13..17) actor u32 · [17..21) name_len u32 · [21..21+n) name bytes
//     body 9+n / record 21+n
//   AssertEvaluated (tag 4) — assert_evaluated:
//     [13..17) actor u32 · [17] kind u8 (0 Soft) · [18..22) pred_len u32
//     [22..22+p) predicate bytes · [22+p] passed u8 · [23+p] hint present u8 (1)
//     [24+p..28+p) hint_len u32 · [28+p..28+p+h) hint bytes
//     [28+p+h..40+p+h) site file/start/end u32×3
//     body 28+p+h / record 40+p+h
//
// FRAMING WITHOUT NARROW STORES (the honest word-store encoding, stdlib.md §8
// FS6). The floor's only writer is `Floor::store::<Int>` — an 8-byte word
// store. A u32/u8 field is written by storing its 8-byte word at the field's
// offset in STRICTLY INCREASING offset order: each store's low bytes ARE the
// field, its high bytes are zero (every value < 2^32; the MA3b timestamp at
// offset 4 is the one genuine u64 and lands as one exact word), and the NEXT
// store (4+ bytes higher) overwrites those high bytes.
//
// THE ZERO-FILL IS NOT ASSUMED — it is COVERED. On the bootstrap's root a
// freshly `mmap`'d region made every statically-zero field free; a REUSED
// buffer carries the previous record's bytes, so nothing here may depend on a
// zero it did not write. It does not: every byte of every record below is
// covered by a store's own eight bytes, and `AssertEvaluated`'s kind byte at
// 17 is the high half of the actor word stored at 13 — written zero, not found
// zero. `spawned_root` is where that difference IS the whole body: on the
// bootstrap's root two stores frame the record and a fresh mapping's zero-fill
// covers bytes 12..22; here four do, the last two being explicit zero words at
// 12 and 14 whose eight bytes each cover 12..20 and 14..22. The final store may
// write past the record's end into the buffer's slack; `write_bytes` sends
// exactly the record's bytes, so the slack never ships and the next record
// over-writes it.
//
// FD DESIGN (FS7b): each emit is SELF-CONTAINED — it `openat`s the stream
// (O_APPEND, so per-emit opens compose into one ordered stream), frames,
// writes, and `Floor::close`s the fd (MA1.0). A negative fd from a failed open
// is passed to `close` too, which the kernel rejects harmlessly (`-EBADF`,
// result discarded) — the meta channel never crashes the program it observes.
//
// The literal constants are OS/wire ABI facts, inlined (the freestanding
// lowering folds literals, not module `const` refs):
//   openat(-100 = AT_FDCWD, "meta.stream\0", 1089 = O_WRONLY|O_CREAT|O_APPEND,
//          420 = 0644)

mod Meta

// The String value's byte length — the `Bytes.ck` rep read, delegated.
fn str_len(s: String) -> Int {
  Bytes::str_len(s)
}

// Copy `s`'s bytes into `region` starting at byte `offset` — the pure-CkLang
// `Bytes::copy` over the String's content words, a `fn rec<65536>` walk whose
// loop state is the frame the compiler placed.
fn append_str(region: Region, offset: Int, s: String) -> Unit {
  Bytes::copy(Bytes::of_str(s), region, offset, Bytes::str_len(s));
}

// Emit the root Supervisor's `ActorSpawned` (tag 0): actor 0, kind "" and no
// parent — nothing above the root, so every field past the body length and the
// timestamp is a zero, and every one of them is STORED. The caller's buffer is
// its own placed state, carrying whatever the previous record left, so a zero
// found is not a zero written (Supervisor.ck · the root's placed buffer).
fn spawned_root(wire: Region, at: Int) -> Unit {
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  Floor::store::<Int>(Floor::address_at(wire, 0::usize), 10);
  Floor::store::<Int>(Floor::address_at(wire, 4::usize), at);
  Floor::store::<Int>(Floor::address_at(wire, 12::usize), 0);
  Floor::store::<Int>(Floor::address_at(wire, 14::usize), 0);
  Floor::write_bytes(fd, wire, 22);
  Floor::close(fd);
}

// Emit one test-lifecycle record with the given wire tag (5 TestStarted ·
// 6 TestPassed — same field layout), carrying the REAL test name, framed in
// the caller's placed `wire` buffer and stamped with the caller's `at`.
fn test_event(wire: Region, tag: Int, actor_id: Int, name: String, at: Int) -> Unit {
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  let n = str_len(name);
  Floor::store::<Int>(Floor::address_at(wire, 0::usize), 9 + n);
  Floor::store::<Int>(Floor::address_at(wire, 4::usize), at);
  Floor::store::<Int>(Floor::address_at(wire, 12::usize), tag);
  Floor::store::<Int>(Floor::address_at(wire, 13::usize), actor_id);
  Floor::store::<Int>(Floor::address_at(wire, 17::usize), n);
  append_str(wire, 21, name);
  Floor::write_bytes(fd, wire, 21 + n);
  Floor::close(fd);
}

// Emit `TestStarted` (tag 5) with the real test name.
fn test_started(wire: Region, actor_id: Int, name: String, at: Int) -> Unit {
  test_event(wire, 5, actor_id, name, at);
}

// Emit `TestPassed` (tag 6) with the real test name.
fn test_passed(wire: Region, actor_id: Int, name: String, at: Int) -> Unit {
  test_event(wire, 6, actor_id, name, at);
}

// Emit one `AssertEvaluated` record (tag 4): kind Soft (0 — the high half of
// the actor word at 13, written), the REAL predicate text, the evaluated
// `passed` word (0/1), the REAL hint (wire `Option<String>`, always present)
// and the assert call site's span words.
fn assert_evaluated(wire: Region, actor_id: Int, passed: Int, text: String, hint: String, site_file: Int, site_start: Int, site_end: Int, at: Int) -> Unit {
  let fd = Floor::openat(-100, "meta.stream\0"::String, 1089, 420);
  let p = str_len(text);
  let h = str_len(hint);
  Floor::store::<Int>(Floor::address_at(wire, 0::usize), (28 + p) + h);
  Floor::store::<Int>(Floor::address_at(wire, 4::usize), at);
  Floor::store::<Int>(Floor::address_at(wire, 12::usize), 4);
  Floor::store::<Int>(Floor::address_at(wire, 13::usize), actor_id);
  Floor::store::<Int>(Floor::address_at(wire, 18::usize), p);
  append_str(wire, 22, text);
  Floor::store::<Int>(Floor::address_at(wire, 22::usize + p::usize), passed);
  Floor::store::<Int>(Floor::address_at(wire, 23::usize + p::usize), 1);
  Floor::store::<Int>(Floor::address_at(wire, 24::usize + p::usize), h);
  append_str(wire, 28 + p, hint);
  Floor::store::<Int>(Floor::address_at(wire, (28::usize + p::usize) + h::usize), site_file);
  Floor::store::<Int>(Floor::address_at(wire, (32::usize + p::usize) + h::usize), site_start);
  Floor::store::<Int>(Floor::address_at(wire, (36::usize + p::usize) + h::usize), site_end);
  Floor::write_bytes(fd, wire, (40 + p) + h);
  Floor::close(fd);
}
