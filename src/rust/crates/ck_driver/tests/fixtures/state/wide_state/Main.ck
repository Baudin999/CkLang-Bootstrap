// wide_state — MA3c-2a error fixture: a `state` field whose declared type
// cannot ride ONE word of the state region (a `String` is a two-word
// `(ptr, len)` value). The layout reader must reject it with the honest
// spanned `LowerError::StateWidth` naming MA4's codec — never a guessed
// layout. Driven by `actor_state_run.rs`.

mod Main

actor Main {
  state {
    label: String = "boot",
  }

  spawn() -> Unit {}

  test {}
}
