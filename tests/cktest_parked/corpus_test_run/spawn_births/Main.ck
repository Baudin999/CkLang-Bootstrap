// spawn_births — the BIRTH-ONLY stone, revived from `corpus_parked/spawn_pending`
// and renamed, on the `send_lowers` precedent: parked, it was a NEGATIVE gate
// pinning "a spawn expression type-checks but does not lower", and that error
// stopped existing when the spawn lowering landed. A name that pins a failure
// outlives its usefulness the moment the failure does, so the `_pending` retires
// with it.
//
// What it proves is what the parked app promised: an actor is brought to life
// and NOTHING is sent to it. Its sibling `send_lowers` covers the exchange; this
// one covers the half of the lifecycle that has no message in it at all — and
// that half was, until T5, exactly the shape the runtime could not start.
//
// The blocker was one condition in the §2a desugar: the generated root pump
// emits `Widget::ck_drain(c.sup, widget.id)` for every start binder it finds,
// but `ck_drain` was only generated for an actor that HAS `receive` slots, so
// starting a receive-less child failed with `E0301 cannot find ck_drain in
// module Widget`. A receive-less actor now carries the empty drain — it has no
// mailbox, so draining it is nothing, and it says so.
//
// Two of the parked app's own points were ordinary stale call sites and are
// fixed here rather than carried: `Widget::spawn()` is now the one spawn law
// `Actor::start::<Widget::Widget>()`, and `Widget` moved to its own module page
// (the §2a desugar emits `ck_start` / `ck_drain` at MODULE scope, so two actors
// in one file collide on those names — one actor per module file).
//
// Output: `widget alive\n`, exit 0 — and the line can ONLY come from the child's
// own `spawn`, which is the whole point: nothing was sent to make it run.

mod Main

actor Main {
  // The root's supervision seat. It starts `Widget` and returns; the generated
  // root pump then drains until the registry empties, which for a receive-less
  // child is immediately — a transient instance (§3a) is never registered, so
  // there is nothing to wait for and the program exits.
  fn spawn() -> Unit {
    let widget: ActorRef<Widget::Widget> = Actor::start::<Widget::Widget>();
  }
}
