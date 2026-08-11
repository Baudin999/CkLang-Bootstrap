//! The **runtime-coverage gate** — "no clean, runnable corpus app goes
//! unexecuted", enforced structurally.
//!
//! # What changed, and why the allow-list is gone
//!
//! This gate used to reconcile TWO hand-maintained allow-lists against the
//! corpus on disk: `RUNTIME_TESTED` (92 rows, 674 lines, each naming the
//! `#[test]` that drove one app) and [`coverage::RUNTIME_EXEMPT`]. The first
//! existed only because runtime coverage was itself hand-written — one
//! `<app>_run.rs` per app — so nothing but a list could answer "is this app
//! executed?".
//!
//! Coverage is now **structural**: an app is executed because it is a directory
//! in `tests/corpus_test_run/`, swept by `corpus_run.rs` with no manifest and no
//! opt-in. That makes `RUNTIME_TESTED` a second, weaker copy of a fact the
//! filesystem already states — precisely the drift engine CLAUDE.md's
//! no-parallel-store rule forbids — so it is deleted rather than maintained.
//!
//! # What still needs saying
//!
//! The split introduces exactly one way to lose coverage silently: put a clean,
//! runnable app in the READ tree (`tests/corpus/`), where nothing runs it. That
//! is the hole this gate now covers, and the only allow-list that survives is
//! the one recording a **deliberate** choice to do so, each row carrying its own
//! justification (CLAUDE.md rule 4).
//!
//! The contract, in full:
//!
//! 1. A clean (no `trap.md`), runnable (has `Main.ck`) app in `tests/corpus/`
//!    must be in [`coverage::RUNTIME_EXEMPT`] with a reason — otherwise it is an
//!    app nobody decided not to run.
//! 2. No stale exemptions: every exempt name is a directory in `tests/corpus/`.
//! 3. No app is both exempt and in `tests/corpus_test_run/` — running it makes
//!    the exemption row a lie.
//!
//! An app that is *not* clean (ships a `trap.md` with declared traps) cannot
//! produce a binary, so it needs no exemption; that is what `*_trapped` means.

mod coverage;
