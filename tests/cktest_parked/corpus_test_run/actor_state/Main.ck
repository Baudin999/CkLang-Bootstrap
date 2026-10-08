// actor_state — the region-law stone (plan_actor_state.md §0/§8 steps 4+5):
// an actor-scope `let mut` binding lives in the actor's REGION and persists
// across separate receiver-taking calls over the same instance.
//
// The path proven end-to-end: Bootstrap starts `Main` through the generated
// `Actor::start` (region acquired off the record fold, the record
// default-initialized ONCE over that region — the seated literal), the user
// `spawn` receives the REGION as `c` (records pass by reference), two
// helper calls mutate the binding in place (14, then 28 — the old
// actor_state_run law), a third observes the accumulated 42 and prints it,
// and `stop()` hard-kills: the region `c` came from is released (§3a).
// Output: `42`, exit 0.

mod Main

actor Main {

  let mut total: u8 = 0::u8;

  fn spawn() -> Unit {
    add(14::u8);
    add(28::u8);
    report();
  }

  fn add(n: u8) -> Unit {
    total with mut (total + n);
  }

  fn report() effect Log -> Unit {
    Log::info(Show::show(total::u64));

    stop();
  }
}
