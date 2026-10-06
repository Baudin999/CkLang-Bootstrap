// Wayward — impl: the fixed rotating slot-buffer, pure CkLang over `Alloc`
// offset arithmetic. Public surface + the owner's "ways" prose in Wayward.ckh.
// A way is `Alloc::slice(region, head * slot_size, slot_size)` — a fenced
// window, carved by offsets, no syscall. Functional: `rotate` computes the next
// cursor, it never mutates.
//
// ABI SHAPE (the floor the compiler has today). The `record Wayward` (declared
// in the header) is the CALLER'S model — the app constructs it and reads its
// fields. It is NOT passed across these function boundaries as one value: a
// `Wayward` is 5 words (Region + 3 scalars), and the bootstrap record-ABI
// reliably crosses only 2-word records by value (record_fn_cross's `Point`;
// wider records over-run the register file — the ceiling that also leaves
// `Alloc::alloc`'s 4-word record return "not exercised"). So each op takes the
// Region + the scalar geometry it needs (every arg ≤ 2 words) and returns a
// `Region` (a way) or a `usize` (the cursor). Fully faithful to the "ways"
// semantics; only the record's boundary-crossing is spelled as its fields.

mod Wayward

// The active way over `region` — the window the next chunk is slotted into.
// Pure offset arithmetic through `Alloc::slice`, no syscall, no allocation.
fn current(region: Region, slot_size: usize, head: usize) -> Region =
  Alloc::slice(region, head * slot_size, slot_size)

// Rotate one way forward, wrapping to 0 at `slot_count`; returns the NEXT
// cursor. A compare-and-wrap (not `%`): the successor is `head + 1`, or 0 once
// it reaches the count.
fn rotate(head: usize, slot_count: usize) -> usize {
  let next = head + 1::usize;
  match next < slot_count {
    true  -> next
    false -> 0::usize
  }
}

// The way `k` rotations back (`k < slot_count`). Wrap without underflow: add
// `slot_count` before subtracting `k`, then fold back into `[0, slot_count)`.
fn lookback(region: Region, slot_size: usize, slot_count: usize, head: usize, k: usize) -> Region {
  let raw = (head + slot_count) - k;
  let idx = match raw < slot_count {
    true  -> raw
    false -> raw - slot_count
  };
  Alloc::slice(region, idx * slot_size, slot_size)
}
