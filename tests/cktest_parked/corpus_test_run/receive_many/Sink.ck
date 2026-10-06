// Sink — an actor carrying FIVE `receive` fns, the arity gate for the
// generated mailbox arithmetic.
//
// The size law is `header + sizeof(state) + Σ over receivers of concurrency ×
// block_size` (CLAUDE.md · the actor model), and the §2a desugar writes that Σ
// out as ordinary CkLang: `ck_mbbytes()` sums every mailbox's byte size,
// `ck_filled(base)` sums every mailbox's pending count, and each mailbox after
// the first sums the ones AHEAD of it to find its own offset inside the
// actor's one region (`ck_load/src/desugar/lifecycle.rs`).
//
// Until 2026-08-12 those three sums were joined with a bare `" + "`, and
// CkLang deliberately refuses unparenthesised same-precedence chaining (E0146
// — "no associativity is universal"). So an actor was capped at TWO receive
// fns: at three the whole-set sums read `a + b + c` and the compiler rejected
// source it had generated itself, and at four the per-mailbox `ahead` offset
// did too. This app is the regression gate for the parenthesised left fold
// that replaced the join — five receives puts three terms in `ahead` and five
// in both whole-set sums, so every one of the three sites is exercised.
//
// The message types are defined OUTSIDE the actor block so both sides agree on
// the type and its size (CLAUDE.md · the actor model); the SENDER (mod Main)
// names them `Sink::Bit1` … `Sink::Report`.

mod Sink

record Bit1 {}
record Bit2 {}
record Bit4 {}
record Bit8 {}
record Report {}

actor Sink {

  // The observation channel. Each accumulating handler adds a DISTINCT POWER
  // OF TWO, so the total is a bit set: 15 is reachable only if all four ran
  // exactly once. A dropped handler, a doubled dispatch, or two message types
  // routed to the same slot all produce a different number.
  let mut bits: u8 = 0::u8;

  fn spawn() -> Unit {}

  fn receive<Bit1>(m: Bit1) -> Unit {
    bits with mut (bits + 1::u8);
  }

  fn receive<Bit2>(m: Bit2) -> Unit {
    bits with mut (bits + 2::u8);
  }

  fn receive<Bit4>(m: Bit4) -> Unit {
    bits with mut (bits + 4::u8);
  }

  fn receive<Bit8>(m: Bit8) -> Unit {
    bits with mut (bits + 8::u8);
  }

  // The fifth slot observes the accumulated state and ends the program. It is
  // sent LAST, and the drain takes the globally oldest arrival stamp across
  // the five mailboxes, so total arrival order survives the split — this one
  // cannot run before the four it reports on.
  fn receive<Report>(m: Report) -> Unit {
    // The 3-way concat folds to `String<82>`; `announce` takes the canonical
    // `String<64>` surface, so narrow through the newtype-ctor round-trip.
    let line = ("counted to: " ++ Show::show(bits::u64)) ++ "\n";
    announce(String((| line.value.position, line.value.len |)));
  }

  // Helper — touches `stop`, so it takes the receiver under §2a
  // (`announce(…)` becomes `SinkOps::announce(c, …)`; `stop()` becomes
  // `Actor::stop(c)`, plan_actor_state.md §7).
  fn announce(line: String) -> Unit effect Log {
    Log::info(line);

    stop();
  }
}
