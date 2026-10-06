// clock_coalesce — the MA3c-0 catch-up stone (decisions-scheduler-model.md
// §"Multi-period catch-up", LOCKED 2026-07-05): a caller that stalls past
// SEVERAL intervals gets exactly ONE late fire, and the entry RE-ANCHORS to
// `now + interval` — missed periods are skipped, never delivered as a
// burst. Every property is an exact-value check (the mailbox_ring
// proof-chain pattern): a burst delivery, a drained backlog, or the
// superseded `next_due += interval` semantics each break a DISTINCT check.
//
//   1. install the mailbox + the clock, register ONE 20 ms tick
//      (20000000 ns, msg 7), `defer Clock::deregister(clock, t)` — the tick
//      lifecycle law — then STALL 70 ms with `Time::sleep`: THREE full
//      intervals go by missed (due at +20/+40/+60 ms);
//   2. ONE `check_due` pass → `fired1 == 1` and `len1 == 1`: the stalled
//      entry fired ONCE (a burst would enqueue 3), and the dequeued word is
//      the registered payload (`m == 7` — corruption cannot pass);
//   3. a SECOND immediate pass → `fired2 == 0` and `len2 == 0`: the
//      re-anchor proof's teeth — under the superseded `+= interval`
//      semantics the entry (walked forward to +40 ms, with now ≈ +70 ms)
//      would STILL be due and fire again;
//   4. `wait > 0`: `next_due` is STRICTLY in the future — the entry was
//      re-anchored to now + 20 ms, not stepped one interval into the past
//      (where the wait floors to 0).
//
// Distinct failure exit codes (1..6) land every broken property on its own
// exit; all six hold → exit 42. (A pass that fired NOTHING would crash the
// dequeue — `MailboxEmpty`, exit 101 — also never 42.) Gated by
// `ck_driver/tests/clock_coalesce_run.rs`.

mod Main

fn main() -> Int {
  let mb = Mailbox::install_raw(8, 8);
  let clock = Clock::install();
  let t = Clock::register(clock, 20000000, mb, 7);
  defer Clock::deregister(clock, t);
  Time::sleep(70000000);
  let now1 = Time::now();
  let fired1 = Clock::check_due(clock, now1);
  let len1 = Mailbox::len(mb);
  let m = Mailbox::dequeue(mb);
  let now2 = Time::now();
  let fired2 = Clock::check_due(clock, now2);
  let len2 = Mailbox::len(mb);
  let now3 = Time::now();
  let wait = Clock::next_due(clock, now3);
  match fired1 == 1 {
    true -> match len1 == 1 {
      true -> match m == 7 {
        true -> match fired2 == 0 {
          true -> match len2 == 0 {
            true -> match wait > 0 {
              true  -> 42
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
