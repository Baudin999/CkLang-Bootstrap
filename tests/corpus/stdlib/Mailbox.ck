// Mailbox — impl: the bounded FIFO ring in PURE CkLang (MA3a, plan row 14c's
// first checkpoint). Public surface + prose in Mailbox.ckh. Every line here is
// CkLang over the registered floor ISA — `Memory::{load,store,handle_at}` word
// ops over one `Memory::os_acquire`d region (the Arena.ck header-words
// precedent) — plus a REAL LC10 `Panic::raise` on each misuse path. No loop
// exists in this unit: enqueue/dequeue are straight-line slot arithmetic.
//
// THE RING NEVER BUMP-ALLOCATES PER MESSAGE (plan §4's owner-flagged shape):
// `install` pre-allocates N slots ONCE; enqueue/dequeue recycle them by
// head/tail advance with wraparound — arenas.md's sanctioned
// capacity-reserved-slot case. Full → `MailboxFull::NoFreeSlot` raised at the
// send site (decisions-scheduler-model.md: raise, NEVER backpressure — a
// parked message would be unaccounted state outside every declared bound).
//
// BOOTSTRAP SHAPE, stated honestly (the generic-free Arena.ck precedent —
// LC6 templates don't stamp cross-module): capacity and slot width are
// INSTALL-TIME parameters held in the region header, not the type-level
// `Mailbox<Msg, N>` surface (a later slice); MA3a payloads are single words
// (`Int`) — byte payloads ride MA4's send-is-serialize codec over `Bytes.ck`.
// Dequeue-on-empty RAISES (`MailboxEmpty::NothingQueued`): the MA3b drain
// loop probes `len` before it takes, so an empty dequeue is scheduler misuse,
// not a wait — parking an actor is the scheduler's job, never the ring's.
//
// TWO-WORD SLOTS (MA3c-2b): the slot width was ALWAYS an install parameter;
// `enqueue2`/`peek`/`consume` are the two-word spellings the scheduler's
// (tag, payload) envelope rides — one envelope, ONE slot, one count unit.
// Single-word users (enqueue/dequeue over width-8 rings) are untouched.
//
// Region layout (five header words, then the slots):
//   word 0 (offset  0): capacity — the slot count N
//   word 1 (offset  8): slot width — bytes per slot
//   word 2 (offset 16): head — the next dequeue's slot index
//   word 3 (offset 24): tail — the next enqueue's slot index
//   word 4 (offset 32): count — live messages (0..=capacity)
//   bytes 40 .. 40 + capacity*width: the pre-allocated slots

mod Mailbox

trait Error { hint: String }

data MailboxFull composes Error {
  NoFreeSlot
}

data MailboxEmpty composes Error {
  NothingQueued
}

data MailboxMisuse composes Error {
  SlotTooNarrow,
  SlotOverrun
}

// Pre-allocate the ring ONCE: acquire the region and write the two install
// parameters into the header. head/tail/count start 0 — stored explicitly,
// the Arena::install precedent. Returns the region base: the mailbox handle
// every other fn takes.
fn install(capacity: Int, slot_width: Int) -> Region {
  let slots = capacity * slot_width;
  let mb = Memory::os_acquire(40 + slots);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 0), capacity);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 8), slot_width);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 16), 0);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 24), 0);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 32), 0);
  mb
}

// FIFO enqueue: the bound check, then the tail slot write. A full ring is a
// REAL raise at the send site — the locked no-backpressure decision; the
// crash (untrapped) is exactly the observable that sizes N. Returns a dummy
// `0` (the bootstrap's value-position `match` shape — every arm yields one
// word, the Arena::alloc precedent; the caller discards it).
fn enqueue(mb: Region, value: Int) -> Int {
  let capacity = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 0));
  let count = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 32));
  match count == capacity {
    true  -> Panic::raise(MailboxFull::NoFreeSlot, "the mailbox's pre-allocated ring is full; a send never parks (no backpressure) — trap MailboxFull at the send site, or size the mailbox's capacity for the sender's burst")
    false -> put(mb, value)
  }
}

// FIFO dequeue: the emptiness check, then the head slot read. Empty is
// MISUSE, not a wait — the drain loop probes `len` first; an actor with
// nothing to read is parked by the scheduler, never spun here.
fn dequeue(mb: Region) -> Int {
  let count = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 32));
  match count == 0 {
    true  -> Panic::raise(MailboxEmpty::NothingQueued, "dequeue on an empty mailbox; the drain loop must probe `Mailbox::len` before it takes — an empty mailbox parks the actor, it is never polled by dequeue")
    false -> take(mb)
  }
}

// Live message count — the drain loop's probe (`len(mb) > 0` gates every
// dequeue) and the emptiness test in one word.
fn len(mb: Region) -> Int {
  Memory::load::<Int>(Memory::handle_at::<Int>(mb, 32))
}

// The enqueue happy path: write the value into the tail slot, advance the
// tail with wraparound, grow the count. The slot is RECYCLED storage inside
// the installed region — no allocation happens here, ever.
fn put(mb: Region, value: Int) -> Int {
  let capacity = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 0));
  let width = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 8));
  let tail = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 24));
  let count = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 32));
  let at = tail * width;
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 40 + at), value);
  let next = advance(tail, capacity);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 24), next);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 32), count + 1);
  0
}

// The dequeue happy path: read the head slot, advance the head with
// wraparound, shrink the count, hand the value back.
fn take(mb: Region) -> Int {
  let capacity = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 0));
  let width = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 8));
  let head = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 16));
  let count = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 32));
  let at = head * width;
  let value = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 40 + at));
  let next = advance(head, capacity);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 16), next);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 32), count - 1);
  value
}

// The ring's wraparound: the slot index after `index`, folding capacity back
// to 0 — head and tail advance through the same fn, so they can never
// disagree about the ring's shape.
fn advance(index: Int, capacity: Int) -> Int {
  match index + 1 == capacity {
    true  -> 0
    false -> index + 1
  }
}

// -- two-word slots (MA3c-2b): the scheduler's (tag, payload) envelope ------

// Two-word FIFO enqueue: both words land in ONE slot (install the ring with
// slot_width 16), so an envelope is one `len` unit and one full/raise
// decision — never a half-enqueued pair. The ring must be wide enough or the
// second word would be a wild write — RAISE, never write wild (the Clock.ck
// guard_known precedent).
fn enqueue2(mb: Region, w0: Int, w1: Int) -> Int {
  guard_wide(mb);
  let capacity = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 0));
  let count = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 32));
  match count == capacity {
    true  -> Panic::raise(MailboxFull::NoFreeSlot, "the mailbox's pre-allocated ring is full; a send never parks (no backpressure) — trap MailboxFull at the send site, or size the mailbox's capacity for the sender's burst")
    false -> put2(mb, w0, w1)
  }
}

// Read ONE word of the head slot WITHOUT consuming it (`word` = the 0-based
// slot-local word index): the scheduler takes its envelope pair by value —
// peek word 0, peek word 1, then `consume` — no out-parameter, no partial
// dequeue. Empty = the dequeue misuse raise; a word index outside the slot
// would be a wild read — RAISE.
fn peek(mb: Region, word: Int) -> Int {
  guard_nonempty(mb);
  guard_word(mb, word);
  let width = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 8));
  let head = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 16));
  let at = head * width;
  Memory::load::<Int>(Memory::handle_at::<Int>(mb, 40 + at + word * 8))
}

// Consume the head slot (advance the head with wraparound, shrink the count)
// without reading it — the `peek` twin: peek then consume is the multi-word
// dequeue. Empty = the same misuse raise `dequeue` gives.
fn consume(mb: Region) -> Int {
  guard_nonempty(mb);
  let capacity = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 0));
  let head = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 16));
  let count = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 32));
  let next = advance(head, capacity);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 16), next);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 32), count - 1);
  0
}

// The two-word enqueue happy path: both words into the tail slot, one tail
// advance, one count grow — the `put` shape widened.
fn put2(mb: Region, w0: Int, w1: Int) -> Int {
  let capacity = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 0));
  let width = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 8));
  let tail = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 24));
  let count = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 32));
  let at = tail * width;
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 40 + at), w0);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 40 + at + 8), w1);
  let next = advance(tail, capacity);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 24), next);
  Memory::store::<Int>(Memory::handle_at::<Int>(mb, 32), count + 1);
  0
}

// The emptiness guard, in statement position (LC10's sanctioned may-raise
// slots) — peek/consume share dequeue's misuse law through one fn.
fn guard_nonempty(mb: Region) -> Int {
  let count = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 32));
  match count == 0 {
    true  -> Panic::raise(MailboxEmpty::NothingQueued, "dequeue on an empty mailbox; the drain loop must probe `Mailbox::len` before it takes — an empty mailbox parks the actor, it is never polled by dequeue")
    false -> 0
  }
}

// The two-word width guard: an envelope needs a slot of at least 16 bytes.
fn guard_wide(mb: Region) -> Int {
  let width = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 8));
  match width < 16 {
    true  -> Panic::raise(MailboxMisuse::SlotTooNarrow, "enqueue2 writes a two-word envelope into ONE slot; install the ring with slot_width 16 (or wider) — a narrower slot would take a wild write")
    false -> 0
  }
}

// The peek-index guard: the word must lie inside the declared slot width.
fn guard_word(mb: Region, word: Int) -> Int {
  let width = Memory::load::<Int>(Memory::handle_at::<Int>(mb, 8));
  match word < 0 {
    true  -> Panic::raise(MailboxMisuse::SlotOverrun, "peek's word index is slot-local and 0-based; an index outside the declared slot width would be a wild read")
    false -> match word * 8 < width {
      true  -> 0
      false -> Panic::raise(MailboxMisuse::SlotOverrun, "peek's word index is slot-local and 0-based; an index outside the declared slot width would be a wild read")
    }
  }
}
