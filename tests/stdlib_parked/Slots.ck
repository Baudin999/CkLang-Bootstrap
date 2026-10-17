// Slots — impl: ONE receive function's mailbox, as an array of fixed-size
// slots with per-slot occupancy, in PURE CkLang over the registered floor ISA
// (`Floor::{load,store,address_at}` word ops over a region the CALLER owns).
// Public surface + prose in Slots.ckh. Every line here is CkLang; no Rust runs,
// and the only non-load/store calls are REAL LC10 `Panic::raise` guards.
//
// WHY THIS IS NOT A SECOND MODE ON Ring.ck (T10, 2026-08-11). `Ring.ck` is a
// CURSOR structure: its whole surface — `enqueue`/`dequeue`/`stage`/`commit`/
// `peek`/`consume`/`cycle`/`len` — is defined by a read cursor, a write cursor
// and a live count, and its contract is strict FIFO. A slot array removes all
// three words and changes what every one of those verbs means: "full" stops
// being `count == capacity` and becomes "no free slot"; "oldest" stops being
// the read cursor and becomes "the lowest arrival stamp"; allocation stops
// cycling and becomes lowest-free-index. A mode flag would make each of Ring's
// ten functions branch on which structure it is today — two ideas wearing one
// name. Ring keeps its FIFO callers (`ring_roundtrip`, `ring_overflow`) and
// stays exactly what it says it is. It is RETAINED deliberately even though
// nothing on the actor path calls it any more (owner, 2026-08-12 — the lock
// lives in Ring.ck's header): the two units are the CPU-ways PAIR, and both
// are needed to teach the one discipline. THIS one is set-associative
// occupancy — a fixed set of ways, the lowest free one taken, three states in
// one word, never freed, over-written. RING is the bounded FIFO over unbounded
// arrival. Same bounded, deterministic storage; two ways of ordering what
// lands in it.
//
// THE SLOT WORD IS THE ARRIVAL STAMP, AND ITS SIGN IS THE STATE. Each slot
// begins with one word, and three states live in it with no extra memory:
//
//   0    FREE     — nothing here; an enqueue may over-write the payload
//   s>0  FILLED   — holds a message that arrived at stamp `s`
//   s<0  RUNNING  — its handler is executing; the payload is being read in
//                   place (the record IS the slot), so it is not allocatable
//
// The stamp
// REPLACES the dispatch tag the shared ring needed: a mailbox holds exactly one
// message type, so there is nothing to tag — same word, more information.
//
// THE STAMP IS DERIVED, NOT STORED (T11). The next stamp is `1 + the highest
// stamp resident in ANY of this actor's mailboxes` — the caller folds `high`
// across them. That is monotonic over every set of co-resident messages, which
// is the only set in which an order can be observed; it restarts at 1 exactly
// when the actor is fully drained, when nothing is left to be ordered against.
// It costs no counter word, so the size law stays `header + Σ over receive fns
// of (hdr + N × (stamp + sizeof M))` with nothing hidden in it.
//
// BOUNDED-EVERYTHING, sizes all compile-time-calculable (CLAUDE.md · the actor
// model): `capacity` (the declared `concurrency N`) and `slot_size` are fixed
// forever at `install` and held in the two header words; the mailbox is
// `16 + capacity*slot_size` bytes, known the moment those two numbers are.
// NOTHING here allocates: the mailbox does NOT own its storage — it lives
// inside the actor's ONE region, behind the state record, so one `mmap` still
// covers the whole actor and one `munmap` still frees it.
//
// A FULL MAILBOX RAISES (the locked no-backpressure decision): every slot live
// + another send does not block and does not allocate — it crashes the system.
// The hint comes from the CALLER, because only the generated send site knows
// which `receive` slot this mailbox belongs to and what `concurrency` it
// declared.
//
// Region layout (two header words, then the slots):
//   word 0 (offset  0): capacity   — the slot count N (fixed at install)
//   word 1 (offset  8): slot_size  — bytes per slot   (fixed at install)
//   bytes 16 .. 16 + capacity*slot_size: the slots, each
//     word 0: the arrival stamp (0 free, >0 filled, <0 running)
//     bytes 8..slot_size: the message payload

mod Slots

trait Error { hint: String }

data MailboxFull composes Error {
  NoFreeSlot
}

data SlotMisuse composes Error {
  SlotOutOfRange,
  WordOutOfSlot
}

// The mailbox's fixed header, written into a region the CALLER already owns
// (the actor's one region, behind the state record). Unlike `Ring::install`
// this acquires nothing: a mailbox is a VIEW over bytes the actor's single
// `mmap` already reserved, which is what keeps "one region per actor, one
// munmap" true after the split into one mailbox per receive fn. The slot words
// start FREE because a fresh mapping is zeroed. Returns a dummy `0`.
fn install(mb: Region, capacity: Int, slot_size: Int) -> Int {
  Floor::store::<Int>(Floor::address_at(mb, 0::usize), capacity);
  Floor::store::<Int>(Floor::address_at(mb, 8::usize), slot_size);
  0
}

// The fixed slot count set at install — this receive's declared `concurrency`.
fn capacity(mb: Region) -> Int {
  Floor::load::<Int>(Floor::address_at(mb, 0::usize))
}

// The fixed bytes per slot set at install — one stamp word plus the message.
fn slot_size(mb: Region) -> Int {
  Floor::load::<Int>(Floor::address_at(mb, 8::usize))
}

// The byte offset of slot `slot`'s stamp word, from the mailbox base.
fn slot_off(mb: Region, slot: Int) -> Int {
  16 + slot * slot_size(mb)
}

// Read slot `slot`'s state word: 0 free, >0 the arrival stamp of a filled
// slot, <0 the negated stamp of a running one.
fn stamp(mb: Region, slot: Int) -> Int {
  guard_slot(mb, slot);
  peek_word(mb, slot)
}

// The UNGUARDED state-word read, module-private and RAISE-FREE — the scans
// below drive `slot` from `0` to `capacity(mb)`, so the loop bound IS the
// guard, and a guarded read there would put a may-raise call in the operand
// position of every comparison (LC10 refuses that, correctly: a raise inside an
// operand has no statement to be checked after).
fn peek_word(mb: Region, slot: Int) -> Int {
  let off = slot_off(mb, slot);
  Floor::load::<Int>(Floor::address_at(mb, off::usize))
}

// Write slot `slot`'s state word — the COMMIT of an enqueue (`s` = the arrival
// stamp) and the clear of a completed one (`s` = 0). Returns a dummy `0`.
fn mark(mb: Region, slot: Int, s: Int) -> Int {
  guard_slot(mb, slot);
  let off = slot_off(mb, slot);
  Floor::store::<Int>(Floor::address_at(mb, off::usize), s);
  0
}

// Release slot `slot` — FREE, over-written by a future enqueue, never freed.
fn clear(mb: Region, slot: Int) -> Int {
  mark(mb, slot, 0)
}

// Mark slot `slot` RUNNING: negate its arrival stamp, keeping the stamp's
// magnitude (so the actor's clock still sees it) while taking it out of the
// selectable set (`low` skips it) and out of the allocatable set (`free` skips
// it). That second half is the point: an enqueue that arrives while a handler
// is reading its message in place must not over-write the slot it is reading.
fn run(mb: Region, slot: Int) -> Int {
  let s = stamp(mb, slot);
  mark(mb, slot, 0 - s)
}

// The ADDRESS of slot `slot`'s payload — the message record's base, read in
// place by the dispatch delivery (the record IS the slot), never copied out.
fn addr(mb: Region, slot: Int) -> usize {
  guard_slot(mb, slot);
  let off = slot_off(mb, slot);
  mb.offset + (off + 8)::usize
}

// Stage one payload word into slot `slot` (`w` = the 0-based, slot-local word
// index into the message, so word 0 is the message's first word — the stamp
// word is not addressable through here). Fill a slot by staging each word, then
// `mark` it with its arrival stamp: the mark IS the commit. A word past the
// message width is misuse — RAISE. Returns a dummy `0`.
fn stage(mb: Region, slot: Int, w: Int, value: Int) -> Int {
  guard_slot(mb, slot);
  guard_word(mb, w);
  let off = slot_off(mb, slot);
  Floor::store::<Int>(Floor::address_at(mb, ((off + 8) + w * 8)::usize), value);
  0
}

// The LOWEST-INDEX free slot, or `-1` when every slot holds live work — the
// CPU-ways allocation: fixed set of ways, take the first clear one, never grow.
fn free(mb: Region) -> Int {
  let cap = capacity(mb);
  let mut found: Int = 0 - 1;
  let mut i: Int = 0;
  while<1024> i < cap {
    mut found with (take_free(mb, i, found));
    mut i with i + 1;
  }
  found
}

// `free`'s fold step: keep the first free slot seen, ignore every later one.
fn take_free(mb: Region, i: Int, found: Int) -> Int {
  let s = peek_word(mb, i);
  match found < 0 {
    true  -> match s == 0 {
      true  -> i
      false -> found
    }
    false -> found
  }
}

// Claim the lowest free slot, or CRASH: a full mailbox never blocks and never
// allocates (decisions-scheduler-model.md — full = raise, NEVER backpressure).
// `hint` comes from the generated send site, the only place that knows which
// `receive` slot this mailbox serves and what `concurrency` it declared.
fn claim(mb: Region, hint: String<1024>) -> Int effect Panic {
  let slot = free(mb);
  match slot < 0 {
    true  -> Panic::raise(MailboxFull::NoFreeSlot, hint)
    false -> slot
  }
}

// The LOWEST arrival stamp among this mailbox's FILLED slots, or `0` when none
// is filled — the actor's drain folds this across its mailboxes and dispatches
// the globally lowest, so total arrival order survives the split into one
// mailbox per receive fn and starvation is impossible.
fn low(mb: Region) -> Int {
  let cap = capacity(mb);
  let mut best: Int = 0;
  let mut i: Int = 0;
  while<1024> i < cap {
    mut best with (take_low(mb, i, best));
    mut i with i + 1;
  }
  best
}

// `low`'s fold step: a free or running slot is not selectable; among filled
// ones the smaller stamp wins (`best == 0` means nothing seen yet).
fn take_low(mb: Region, i: Int, best: Int) -> Int {
  let s = peek_word(mb, i);
  match s < 1 {
    true  -> best
    false -> match best == 0 {
      true  -> s
      false -> match s < best {
        true  -> s
        false -> best
      }
    }
  }
}

// The index of the slot holding stamp `s`, or `-1` when no slot does. Stamps
// are unique per actor, so this identifies exactly one slot.
fn find(mb: Region, s: Int) -> Int {
  let cap = capacity(mb);
  let mut at: Int = 0 - 1;
  let mut i: Int = 0;
  while<1024> i < cap {
    mut at with (take_hit(mb, i, s, at));
    mut i with i + 1;
  }
  at
}

// `find`'s fold step: keep the first match, ignore every later one.
fn take_hit(mb: Region, i: Int, s: Int, at: Int) -> Int {
  let here = peek_word(mb, i);
  match at < 0 {
    true  -> match here == s {
      true  -> i
      false -> at
    }
    false -> at
  }
}

// How many slots are FILLED — the drain loop's emptiness probe. A running slot
// is deliberately not counted: its work is already in flight.
fn filled(mb: Region) -> Int {
  let cap = capacity(mb);
  let mut n: Int = 0;
  let mut i: Int = 0;
  while<1024> i < cap {
    mut n with (n + one_if_filled(mb, i));
    mut i with i + 1;
  }
  n
}

// `filled`'s fold step: one for a filled slot, zero for free or running.
fn one_if_filled(mb: Region, i: Int) -> Int {
  let s = peek_word(mb, i);
  match s > 0 {
    true  -> 1
    false -> 0
  }
}

// The HIGHEST stamp resident in this mailbox, counting running slots (their
// stamp is negated, so its magnitude is taken), or `0` when the mailbox is
// empty — the actor's clock is `1 + the max of this across its mailboxes`.
fn high(mb: Region) -> Int {
  let cap = capacity(mb);
  let mut h: Int = 0;
  let mut i: Int = 0;
  while<1024> i < cap {
    mut h with (take_high(mb, i, h));
    mut i with i + 1;
  }
  h
}

// `high`'s fold step: the larger magnitude wins.
fn take_high(mb: Region, i: Int, h: Int) -> Int {
  let s = peek_word(mb, i);
  let a = magnitude(s);
  match a > h {
    true  -> a
    false -> h
  }
}

// A stamp word's magnitude — its arrival stamp, whichever state it is in.
fn magnitude(s: Int) -> Int {
  match s < 0 {
    true  -> 0 - s
    false -> s
  }
}

// The slot-index guard: the index must name a declared slot. An index below 0
// or at or past the capacity would read or write outside the mailbox — RAISE,
// never wild.
fn guard_slot(mb: Region, slot: Int) -> Int effect Panic {
  match slot < 0 {
    true  -> Panic::raise(SlotMisuse::SlotOutOfRange, "the slot index is 0-based and bounded by the mailbox's declared `concurrency`; an index outside it would read or write past the mailbox")
    false -> match slot < capacity(mb) {
      true  -> 0
      false -> Panic::raise(SlotMisuse::SlotOutOfRange, "the slot index is 0-based and bounded by the mailbox's declared `concurrency`; an index outside it would read or write past the mailbox")
    }
  }
}

// The word-index guard: the word must lie inside the message payload, which is
// `slot_size - 8` bytes wide (the stamp word is not payload). An index outside
// it would read or write past the slot — RAISE, never wild.
fn guard_word(mb: Region, w: Int) -> Int effect Panic {
  match w < 0 {
    true  -> Panic::raise(SlotMisuse::WordOutOfSlot, "the word index is payload-local and 0-based; an index outside the message width would read or write past the slot")
    false -> match (w * 8) + 8 < slot_size(mb) {
      true  -> 0
      false -> Panic::raise(SlotMisuse::WordOutOfSlot, "the word index is payload-local and 0-based; an index outside the message width would read or write past the slot")
    }
  }
}
