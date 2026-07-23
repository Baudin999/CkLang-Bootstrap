// ring_roundtrip — the `Ring.ck` stone: the bounded ring of fixed-size blocks
// in PURE CkLang round-trips single-word values with the write cursor CYCLING
// past the end, every property proven by full-width `==` (the mailbox_ring
// pattern — a chain of exact-value checks that no LIFO order, dropped block, or
// corrupted word can also satisfy):
//
//   1. `capacity` reports the fixed block count (`cap == 4`);
//   2. three enqueues fill blocks 0, 1, 2 (write cursor at 3, count 3);
//   3. two dequeues drain the OLDEST two (`a == 7`, `b == 11` — FIFO, not
//      LIFO: a stack would hand back 13 then 11);
//   4. three MORE enqueues CYCLE the write cursor past the end — block 3, then
//      it wraps to block 0, then block 1 (the released slots 0 and 1, recycled
//      storage, OVER-WRITTEN, never a fresh allocation); the ring is now full
//      (count 4);
//   5. four dequeues drain the rest in arrival order across the wrap
//      (`c == 13`, `d == 17`, then `e == 19`, `f == 23` — the read cursor
//      cycles too; any block confusion at the seam breaks an exact check);
//   6. `n == 0` proves the ring drained clean.
//
// Distinct primes as payloads + distinct failure exit codes (1..8) make every
// wrong order land on a wrong exit. Gated by
// `ck_driver/tests/ring_roundtrip_run.rs` (exit 42, freestanding).

mod Main

fn main() -> Int {
  let ring = Ring::install(4, 8);
  let cap = Ring::capacity(ring);

  Ring::enqueue(ring, 7);
  Ring::enqueue(ring, 11);
  Ring::enqueue(ring, 13);

  let a = Ring::dequeue(ring);
  let b = Ring::dequeue(ring);

  // These three CYCLE the write cursor past the end: block 3, wrap to 0, then 1.
  Ring::enqueue(ring, 17);
  Ring::enqueue(ring, 19);
  Ring::enqueue(ring, 23);

  let c = Ring::dequeue(ring);
  let d = Ring::dequeue(ring);
  let e = Ring::dequeue(ring);
  let f = Ring::dequeue(ring);
  let n = Ring::len(ring);

  match cap == 4 {
    true -> match a == 7 {
      true -> match b == 11 {
        true -> match c == 13 {
          true -> match d == 17 {
            true -> match e == 19 {
              true -> match f == 23 {
                true -> match n == 0 {
                  true -> 42
                  false -> 8
                }
                false -> 7
              }
              false -> 6
            }
            false -> 5
          }
          false -> 4
        }
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
