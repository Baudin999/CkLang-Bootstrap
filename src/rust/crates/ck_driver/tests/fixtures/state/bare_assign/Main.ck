// bare_assign — MA3c-2a fixture: bare `=` stays EXACTLY today's parse
// error. There is no bare-`=` reassignment in the language
// (docs/actors.md · "Actor state is mutable — the deliberate carve-out":
// `with mut` is the single mutation operator, no `=` carve-out), so a
// state-field assignment statement still breaks the block parse (the E0036
// family) — this fixture pins that `with mut` landing did NOT quietly
// legalize `=`. Driven by `actor_state_run.rs`.

mod Main

actor Main {
  state {
    count: Int = 0,
  }

  spawn() -> Unit {
    count = count + 1;
  }

  test {}
}
