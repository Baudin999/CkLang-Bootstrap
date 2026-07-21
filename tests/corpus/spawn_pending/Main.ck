// spawn_pending — the `<Actor>::spawn()` front-end stone: a spawn expression
// that TYPE-CHECKS but does not LOWER.
//
// The spawn expression's FRONT END landed with this slice: `Widget::spawn()`
// below PARSES (`spawn` is recognized by the `Spawn` token after `::`, wrapped
// in a `SpawnExpr`), RESOLVES (its target is the declared `Widget` actor), and
// TYPE-CHECKS to `Actor<Widget>` (its zero arguments match `Widget`'s `spawn`
// slot). What does NOT exist yet is the LOWERING: bringing an actor instance
// to life (the spawn kernel + the actor's state region + supervisor wiring) is
// the next slice, so a spawn reaching the lowering pass is an honest spanned
// error ("the `<Actor>::spawn()` … does not lower yet"), never a
// silently-dropped statement (the `SendUnsupported` precedent). `ckc run
// tests/corpus/spawn_pending` therefore FAILS AT COMPILE TIME with that error
// — this app exists to pin it (gated by `ck_driver/tests/spawn_pending_run.rs`).
//
// When the spawn lowering lands, this app graduates into a real two-actor
// birth: `Main` brings a `Widget` to life and the two exchange messages.

mod Main

actor Main {
  fn spawn() -> Unit {
    Widget::spawn();
  }

  test {}
}

actor Widget {
  fn spawn() -> Unit {}

  test {}
}
