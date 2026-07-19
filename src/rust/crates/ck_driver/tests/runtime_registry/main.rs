//! The **runtime-coverage registry** — `RUNTIME_TESTED` + its exhaustiveness
//! gate, split out of `corpus.rs` (R3: the registry GROWS with every corpus
//! stone, and the fixture-reconcile machinery it lived beside is a separate
//! responsibility). The registry is the runtime-coverage **allow-list**
//! (CLAUDE.md discipline: every entry carries the one-line justification
//! naming the `#[test]` that drives it), and `runtime_coverage_is_exhaustive`
//! turns it into an error-level gate over the DISK-derived app set: a clean,
//! runnable corpus app missing from the registry fails the build, and a stale
//! or non-clean entry fails too.
//!
//! The contract has two tiers:
//!
//! - [`registry::RUNTIME_TESTED`] — the runtime-coverage allow-list: every entry names
//!   the `#[test]` that drives it.
//! - [`coverage::RUNTIME_EXEMPT`] — the runtime-gate **exemption** allow-list (owner
//!   ruling, 2026-07-19): the tensor research stones are excused from the
//!   "clean + runnable ⇒ must have a runtime `#[test]`" requirement. Every
//!   row carries its own one-line justification (CLAUDE.md rule 4); a new
//!   exemption is a conscious per-row addition, never a prefix wildcard.
//!
//! This is a directory test target (R3: split out of the former single-file
//! `runtime_registry.rs`, which outgrew `MAX_FILE_LOC` — the registry GROWS
//! one justified row per corpus stone, so a single-file cap raise would be a
//! ceiling, not a fix). [`registry`] holds the `RUNTIME_TESTED` allow-list
//! itself; [`coverage`] holds the `RUNTIME_EXEMPT` allow-list, the disk-app
//! helpers, and the `runtime_coverage_is_exhaustive` gate `#[test]` that
//! reconciles both lists against the corpus on disk.

mod coverage;
mod registry;
