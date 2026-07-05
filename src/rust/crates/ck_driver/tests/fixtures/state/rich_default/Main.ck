// rich_default — MA3c-2a error fixture: a `state` field default beyond the
// bootstrap's `Int` literal (an arithmetic expression). The spawn-side init
// folds `Int`-literal defaults into the state words; anything richer is the
// honest spanned `LowerError::StateDefault` naming MA4's state codec —
// never a guessed evaluation order. Driven by `actor_state_run.rs`.

mod Main

actor Main {
  state {
    count: Int = 1 + 2,
  }

  spawn() -> Unit {}

  test {}
}
