// mailbox_ring — the MA3a `Mailbox.ck` stone (plan row 14c's first
// checkpoint): the bounded FIFO ring in PURE CkLang round-trips messages
// with WRAPAROUND, every property proven by full-width `==` (the
// bytes_roundtrip pattern — a chain of exact-value checks that no LIFO
// order, dropped slot, or corrupted word can also satisfy):
//
//   1. four enqueues fill a capacity-4 ring EXACTLY (`full == 4` proves the
//      count tracks; the fourth enqueue sits at the bound without raising —
//      the raise twin is `mailbox_full`);
//   2. two dequeues drain the OLDEST two (`a == 7`, `b == 11` — FIFO, not
//      LIFO: a stack would hand back 17 and 13);
//   3. two more enqueues WRAP the tail back through slots 0 and 1 — the
//      recycled storage, never a fresh allocation;
//   4. four dequeues drain the rest in arrival order across the wrap
//      (`c == 13`, `d == 17`, then `e == 19`, `f == 23` — the head wraps
//      too; any slot confusion at the seam breaks an exact check);
//   5. `n == 0` proves the ring drained clean.
//
// Distinct primes as payloads + distinct failure exit codes (1..8) make
// every wrong order land on a wrong exit. Gated by
// `ck_driver/tests/mailbox_run.rs`.

mod Main

fn main() -> Int {
  let mb = Mailbox::install_raw(4, 8);
  Mailbox::enqueue(mb, 7);
  Mailbox::enqueue(mb, 11);
  Mailbox::enqueue(mb, 13);
  Mailbox::enqueue(mb, 17);
  let full = Mailbox::len(mb);
  let a = Mailbox::dequeue(mb);
  let b = Mailbox::dequeue(mb);
  Mailbox::enqueue(mb, 19);
  Mailbox::enqueue(mb, 23);
  let c = Mailbox::dequeue(mb);
  let d = Mailbox::dequeue(mb);
  let e = Mailbox::dequeue(mb);
  let f = Mailbox::dequeue(mb);
  let n = Mailbox::len(mb);
  match full == 4 {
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
