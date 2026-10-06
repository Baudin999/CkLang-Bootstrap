// Ring — impl: the bounded ring of fixed-size blocks, in PURE CkLang over the
// registered floor ISA (`Floor::{load,store,address_at}` word ops over one
// `Alloc::os_acquire`d region — the Arena.ck / Mailbox.ck header-words
// precedent). Public surface + prose in Ring.ckh. Every line here is CkLang;
// no Rust runs, and the only non-load/store call is a REAL LC10 `Panic::raise`
// on each misuse path. No loop exists in this unit: every op is straight-line
// block arithmetic.
//
// RING IS RETAINED DELIBERATELY, AND IT IS NO LONGER ON THE ACTOR PATH (owner
// decision, 2026-08-12). Since T9/T10 — one mailbox per receive fn, slot
// occupancy in place of FIFO cursors — nothing in the runtime calls it:
// `Ring::` appears only here, in Slots.ck's prose, in the `ring_roundtrip` /
// `ring_overflow` corpus apps, and in the `ring_*` capability cells. Under
// "shrink is the only legal direction" that would normally make it a
// subtraction candidate. The owner has decided it STAYS, and this paragraph is
// the lock, so no later slice deletes it as dead weight.
//
// WHY IT STAYS: it is the worked example of the language's central tension —
// BOUNDED, DETERMINISTIC STORAGE MEETING INPUT WHOSE SIZE IS NOT KNOWN IN
// ADVANCE. Every other answer to that tension either allocates (a heap), waits
// (backpressure), or drops. A ring does none of the three: a fixed count of
// fixed-size blocks, written in arrival order, read FIFO, recycled by cursor
// advance — NEVER freed, NEVER grown, NEVER blocked, and full is a CRASH. An
// agent who has read this unit knows how to work in CkLang; one who has not
// will reach for a heap the first time an arrival rate is unknown.
//
// THE OWNER'S FRAMING IS THE CPU'S "WAYS", and the pair is the lesson:
// `Slots.ck` is SET-ASSOCIATIVE OCCUPANCY — a fixed set of ways, lowest free
// one taken, three states in one word (free / filled / running), never freed,
// over-written. `Ring.ck` is the BOUNDED FIFO OVER UNBOUNDED ARRIVAL — the
// same fixed storage, ordered by two cursors instead of by stamps. Two shapes,
// one discipline; read both and the discipline generalizes.
//
// BOUNDED-EVERYTHING, sizes all compile-time-calculable (CLAUDE.md · the
// actor model): `capacity` (the block count) and `block_size` (bytes per
// block) are fixed forever at `install` and held in the region header; the
// region is `40 + capacity*block_size` bytes, known the moment those two
// numbers are. Nothing here allocates per enqueue — `install` acquires the
// whole ring ONCE and every enqueue reuses a block.
//
// THE WRITE CURSOR CYCLES, IT NEVER BUMPS (plan_actor_state.md §4, owner
// 2026-07-23): an enqueue copies into the block the write cursor names and
// CYCLES the cursor to the next block (folding capacity back to 0). "Cycle"
// is advance-in-a-fixed-ring; "bump" would mean allocate, which a ring never
// does. A full ring (every block live) + another enqueue does NOT block and
// does NOT allocate — it RAISES `RingFull::NoFreeBlock` and crashes the
// system (decisions-scheduler-model.md: full = raise, NEVER backpressure — a
// parked value would be unaccounted state outside every declared bound).
//
// Region layout (five header words, then the blocks):
//   word 0 (offset  0): capacity     — the block count N (fixed at install)
//   word 1 (offset  8): block_size   — bytes per block   (fixed at install)
//   word 2 (offset 16): read_cursor  — the oldest live block (next dequeue)
//   word 3 (offset 24): write_cursor — the next free block  (next enqueue)
//   word 4 (offset 32): count        — live blocks (0..=capacity)
//   bytes 40 .. 40 + capacity*block_size: the pre-allocated blocks

mod Ring

trait Error { hint: String }

data RingFull composes Error {
  NoFreeBlock
}

data RingEmpty composes Error {
  NoBlock
}

data RingMisuse composes Error {
  WordOutOfBlock
}

// Install the ring ONCE: acquire a region sized for `capacity` blocks of
// `block_size` bytes behind the five header words, and write the two fixed
// parameters into the header. read/write cursors and count start 0 — stored
// explicitly, the Arena::install precedent. Returns the region base: the ring
// handle every other fn takes. Ownership of the acquire lives here (the
// Mailbox.ck precedent — a ring owns its own storage), so the caller sizes the
// ring by (capacity, block_size) and never touches a raw region.
fn install(capacity: Int, block_size: Int) -> Region {
  let blocks = capacity * block_size;
  let ring = Alloc::os_acquire(40::usize + blocks::usize);
  Floor::store::<Int>(Floor::address_at(ring, 0::usize), capacity);
  Floor::store::<Int>(Floor::address_at(ring, 8::usize), block_size);
  Floor::store::<Int>(Floor::address_at(ring, 16::usize), 0);
  Floor::store::<Int>(Floor::address_at(ring, 24::usize), 0);
  Floor::store::<Int>(Floor::address_at(ring, 32::usize), 0);
  ring
}

// FIFO enqueue of a single-word value: copy it into word 0 of the next free
// block, then seal the block (`commit` CYCLES the write cursor and grows the
// count). Built ON `stage` + `commit`, so the full-guard and the cursor CYCLE
// are shared with the multi-word path. A full ring RAISES through `stage`.
fn enqueue(ring: Region, value: Int) -> Int {
  stage(ring, 0, value);
  commit(ring)
}

// FIFO dequeue of a single-word value: read word 0 of the oldest block, then
// release the block (`consume` CYCLES the read cursor and shrinks the count).
// Built ON `peek` + `consume`. An empty ring RAISES through `peek`.
fn dequeue(ring: Region) -> Int {
  let value = peek(ring, 0);
  consume(ring);
  value
}

// Stage one word into the CURRENT write block WITHOUT cycling: `word` is the
// 0-based, block-local word index (a `block_size`-byte block holds
// `block_size / 8` words). Fill a multi-word block by staging each word, then
// `commit`. A full ring has no free block to stage into — RAISE
// `RingFull::NoFreeBlock` (never a wild write); a word past the block width is
// misuse — RAISE `RingMisuse::WordOutOfBlock`. Returns a dummy `0`; discard it.
fn stage(ring: Region, word: Int, value: Int) -> Int {
  guard_full(ring);
  guard_word(ring, word);
  let block_size = Floor::load::<Int>(Floor::address_at(ring, 8::usize));
  let write = Floor::load::<Int>(Floor::address_at(ring, 24::usize));
  let base = write * block_size;
  Floor::store::<Int>(Floor::address_at(ring, (40::usize + base::usize) + word::usize * 8::usize), value);
  0
}

// Seal the staged write block: guard full once more, CYCLE the write cursor to
// the next block (wrapping capacity back to 0 — the recycled block is
// over-written, never freed), and grow the live count. Returns a dummy `0`.
fn commit(ring: Region) -> Int {
  guard_full(ring);
  let capacity = Floor::load::<Int>(Floor::address_at(ring, 0::usize));
  let write = Floor::load::<Int>(Floor::address_at(ring, 24::usize));
  let count = Floor::load::<Int>(Floor::address_at(ring, 32::usize));
  let next = cycle(write, capacity);
  Floor::store::<Int>(Floor::address_at(ring, 24::usize), next);
  Floor::store::<Int>(Floor::address_at(ring, 32::usize), count + 1);
  0
}

// Read one word of the OLDEST block WITHOUT consuming it (`word` = the 0-based,
// block-local word index): read a multi-word block by peeking each word, then
// `consume`. Empty = the dequeue misuse RAISE; a word past the block width is
// misuse — RAISE.
fn peek(ring: Region, word: Int) -> Int {
  guard_nonempty(ring);
  guard_word(ring, word);
  let block_size = Floor::load::<Int>(Floor::address_at(ring, 8::usize));
  let read = Floor::load::<Int>(Floor::address_at(ring, 16::usize));
  let base = read * block_size;
  Floor::load::<Int>(Floor::address_at(ring, (40::usize + base::usize) + word::usize * 8::usize))
}

// The ADDRESS of one word of the OLDEST block — `peek`'s twin for an in-place
// reader: the dispatch delivery hands the payload words to the receive as the
// message record's base (the record IS the block), so the block is read where
// it lies rather than copied out word-by-word. Same guards as `peek`.
fn peek_addr(ring: Region, word: Int) -> usize {
  guard_nonempty(ring);
  guard_word(ring, word);
  let block_size = Floor::load::<Int>(Floor::address_at(ring, 8::usize));
  let read = Floor::load::<Int>(Floor::address_at(ring, 16::usize));
  let base = read * block_size;
  let off = (40 + base) + word * 8;
  ring.offset + off::usize
}

// Release the oldest block (CYCLE the read cursor, shrink the count) without
// reading it — the `peek` twin: peek each word, then consume, is the multi-word
// dequeue. The released block is now reusable — a future `stage` OVER-WRITES
// it; the ring never frees. Empty RAISES `RingEmpty::NoBlock`.
fn consume(ring: Region) -> Int {
  guard_nonempty(ring);
  let capacity = Floor::load::<Int>(Floor::address_at(ring, 0::usize));
  let read = Floor::load::<Int>(Floor::address_at(ring, 16::usize));
  let count = Floor::load::<Int>(Floor::address_at(ring, 32::usize));
  let next = cycle(read, capacity);
  Floor::store::<Int>(Floor::address_at(ring, 16::usize), next);
  Floor::store::<Int>(Floor::address_at(ring, 32::usize), count - 1);
  0
}

// The live block count — the drain loop's emptiness probe (`len(ring) > 0`
// gates every dequeue) and the fullness test in one word.
fn len(ring: Region) -> Int {
  Floor::load::<Int>(Floor::address_at(ring, 32::usize))
}

// The fixed block count set at install — the ring's capacity, a probe over the
// header word (the ring can never hold more than this many live blocks).
fn capacity(ring: Region) -> Int {
  Floor::load::<Int>(Floor::address_at(ring, 0::usize))
}

// The ring's CYCLE: the block index after `index`, folding `capacity` back to
// 0 — the read and write cursors advance through this one fn, so they can never
// disagree about the ring's shape. This is "cycle the offset" (advance in a
// fixed ring), never "bump" (allocate).
fn cycle(index: Int, capacity: Int) -> Int {
  match index + 1 == capacity {
    true  -> 0
    false -> index + 1
  }
}

// The fullness guard, in statement position (LC10's sanctioned may-raise
// slots): a full ring never blocks and never allocates — it crashes the
// system, the locked no-backpressure decision. Shared by `stage` and `commit`.
fn guard_full(ring: Region) -> Int effect Panic {
  let capacity = Floor::load::<Int>(Floor::address_at(ring, 0::usize));
  let count = Floor::load::<Int>(Floor::address_at(ring, 32::usize));
  match count == capacity {
    true  -> Panic::raise(RingFull::NoFreeBlock, "the ring is full — every block holds a live value; a ring never blocks and never allocates, so an enqueue into a full ring crashes the system (size the ring's capacity for the writer's burst)")
    false -> 0
  }
}

// The emptiness guard: an empty ring has no oldest block to hand back. The
// drain loop must probe `Ring::len` before it reads — an empty ring parks its
// reader (the scheduler's job), it is never polled by dequeue.
fn guard_nonempty(ring: Region) -> Int effect Panic {
  let count = Floor::load::<Int>(Floor::address_at(ring, 32::usize));
  match count == 0 {
    true  -> Panic::raise(RingEmpty::NoBlock, "read on an empty ring — probe `Ring::len` before you dequeue; an empty ring has no oldest block, so it parks its reader rather than being polled")
    false -> 0
  }
}

// The word-index guard: the word must lie inside the declared block width — a
// `block_size`-byte block holds `block_size / 8` words. An index below 0 or at
// or past the width would read or write past the block — RAISE, never wild.
fn guard_word(ring: Region, word: Int) -> Int effect Panic {
  let block_size = Floor::load::<Int>(Floor::address_at(ring, 8::usize));
  match word < 0 {
    true  -> Panic::raise(RingMisuse::WordOutOfBlock, "the word index is block-local and 0-based; an index outside the block width would read or write past the block")
    false -> match word * 8 < block_size {
      true  -> 0
      false -> Panic::raise(RingMisuse::WordOutOfBlock, "the word index is block-local and 0-based; an index outside the block width would read or write past the block")
    }
  }
}
