// The purity-tier fixture (T15 / owner decision D6). Four `receive` slots, one
// per cell of the classification, so `ckc sizes` reports all three tiers on one
// actor and the fourth slot pins the half of the `pure` test that is NOT about
// state.
//
// Consumed by `tests/sizes_query.rs`. The tier is DERIVED — nothing here
// declares one, and no generated signature depends on it.

mod Main

record Bump {}
record Peek {}
record Free {}
record Noisy {}

actor Main {

  let mut n: u8 = 0::u8;

  fn spawn() -> Unit {}

  // mutating — `with mut` is the one mutation operator, and its target is an
  // actor-scope binding.
  fn receive<Bump>(m: Bump) -> Unit {
    n with mut (n + 1::u8);
  }

  // reading — reaches the binding through a helper and never writes it.
  fn receive<Peek>(m: Peek) -> Unit {
    let v = seen();
  }

  // pure — no actor-scope access, and nothing in its reach declares an effect.
  fn receive<Free>(m: Free) -> Unit {
    let x = double(2::u8);
  }

  // NOT pure, and the point of this slot: it touches no state at all, but it
  // reaches an `effect` row through `shout`. Its output is observable, so it is
  // not order-free — and it declares no row of its own, because a written row
  // names only DIRECT effects (docs/effect-rows.md). Reading this handler's own
  // row would call it pure.
  fn receive<Noisy>(m: Noisy) -> Unit {
    // The literal buckets to `String<8>`; `shout` takes the canonical
    // `String<64>` surface, and the annotated `let` is the widening (the same
    // `let tag: String = " USD"` spelling `Types.ck` uses throughout). Binding
    // a literal touches no actor-scope state, so the derived tier is unmoved.
    let line: String = "noise\n";
    shout(line);
  }

  fn seen() -> u8 {
    n
  }

  fn double(v: u8) -> u8 {
    v + v
  }

  fn shout(line: String) -> Unit effect Log {
    Log::info(line);
  }
}
