// with_mut_local — MA3c-2a error fixture: `with mut` on a plain `let`
// local. The single mutation operator lowers onto an actor `state` field
// this slice; a `let` target is the honest spanned
// `LowerError::WithMutTarget` (the M4 ownership checker + `let mut` are
// later slices) — never a guessed store. Driven by `actor_state_run.rs`.

mod Main

actor Main {
  spawn() -> Unit {
    let x = 1;
    x with mut x + 1;
  }

  test {}
}
