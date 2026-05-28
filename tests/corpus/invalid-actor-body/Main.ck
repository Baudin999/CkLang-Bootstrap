// Main — a DELIBERATELY INVALID actor body. Negative companion to `noop/` and
// `helloWorld/`, kept here so a regression that re-introduces the
// "garbage body silently passes" cheat fails loudly instead of being noticed
// by accident.
//
// The `spawn` block calls `nonexistent_helper`, which is not declared anywhere
// in the module, the stdlib, or any imported unit. Body resolution (N3) must
// fire **E0301** on the unresolved head, and the loader must refuse to start
// (see `docs/impl/resolution/N3-local-scope-resolution.md`). The corpus test
// in `crates/ck_driver/tests/corpus.rs` asserts both: load returns `Err`,
// and the diagnostic carries E0301 + names the offending symbol.
//
// This file is intentionally not runnable. It is documentation of *what
// failure looks like*, not an example to learn the language from.

mod Main

actor Main {
  spawn() {
    nonexistent_helper()
  }
  test {}
}
