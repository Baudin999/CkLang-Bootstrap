//! The **crash trail is exactly as long as the chain that can fill it** — the
//! derived capacity reconciled against the emitted object, not against a second
//! copy of the arithmetic (`plan_call_stack.md` §2.2, ruling #46 (2)).
//!
//! Three numbers have to be one number:
//!
//! 1. the DEPTH the size fold derives (`ck_types::trail_depth`, exposed as
//!    `compile::app_trail_capacity`) — the maximum call chain in FRAMES;
//! 2. the SIZE the lowering pass writes into its `CellBase` nodes
//!    (`ck_lower::raise_cell::size_for`), which is what bounds every append;
//! 3. the `st_size` the linker sees on the `ck_raise_cell` data symbol.
//!
//! A capacity that drifted from the cell would either truncate the trail (a
//! short report) or leave dead bytes in every raising binary, and neither is
//! visible from the outside — so this gate reads the object's own symbol table.
//! The probe's depth is also hand-derivable, and asserted as a literal: if the
//! fold ever answers something else for `main → top → mid → deep`, the failure
//! names the arithmetic rather than just the mismatch.
//!
//! The second half is what keeps the trail from becoming a flat tax: **a
//! raise-free program declares no cell at all.** `cell_addr` defines a cell on
//! first touch and nothing touches this one unless a body raises or checks, so
//! the binary of a program that cannot fail is unchanged by this whole slice.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

mod common;
use common::symbol_size;

/// The raise cell's symbol, as `ck_lower::raise_cell` names it.
const CELL_SYMBOL: &str = "ck_raise_cell";

/// The freestanding program entry every emitted object exports — the reader's
/// positive control.
const ENTRY_SYMBOL: &str = "ck_entry";

/// The probe's hand-derived maximum call depth in FRAMES: `main → top → mid →
/// deep` is four activations, and `Panic::raise` is an effect op rather than a
/// call, so it adds no node. This is the same three-frame chain
/// `tests/capability/untrapped_raise_reports_no_call_stack.cktest` pins.
const PROBE_DEPTH: u32 = 4;

/// The chain, with the raise at the bottom. Every hop is a `let` initializer —
/// one of LC10's three sanctioned may-raise slots — so each caller carries the
/// post-call check whose taken branch appends this activation to the trail.
const RAISING_PROBE: &str = "\
mod Main

data Sunk composes Error {
   Bottom,
}

fn deep(n: Int) -> Int effect Panic {
  match n < 1 {
    true  -> Panic::raise(Sunk::Bottom, \"bottom of the chain\")
    false -> n
  }
}

fn mid(n: Int) -> Int {
  let r = deep(n - 1);
  r
}

fn top(n: Int) -> Int {
  let r = mid(n - 1);
  r
}

fn main() -> Int {
  let r = top(2);
  r + 42
}
";

/// The same chain with the raise removed — the byte-identical control — and
/// with its arithmetic removed too: every integer operation may raise
/// `IntegerBound` (V5), so a chain that subtracts is a chain that can fail.
const RAISE_FREE_PROBE: &str = "\
mod Main

fn deep(n: Int) -> Int {
  n
}

fn mid(n: Int) -> Int {
  let r = deep(n);
  r
}

fn top(n: Int) -> Int {
  let r = mid(n);
  r
}

fn main() -> Int {
  let r = top(42);
  r
}
";

#[test]
fn the_emitted_cell_is_the_header_plus_the_derived_trail() {
    let app = write_app("ck-trail-raising", RAISING_PROBE);
    let stdlib = stdlib_root();

    // (1) the fold's own answer, through the query seam the emit path reads.
    let trail = ck_driver::compile::app_trail_capacity(&app, &stdlib)
        .expect("the probe closure sizes cleanly");
    assert!(
        trail.depth.unbounded.is_empty(),
        "the probe's chain must be fully bounded, got {:?}",
        trail.depth.unbounded
    );
    assert_eq!(
        trail.unpriced_indirect, 0,
        "the probe holds no indirect-call site"
    );
    assert_eq!(
        trail.depth.bounded_bytes,
        u64::from(PROBE_DEPTH),
        "`main -> top -> mid -> deep` is four activations"
    );

    // (2)+(3) the size the pass wrote, as the object's symbol table reports it.
    let object = object_of(&app, &stdlib);
    let emitted = symbol_size(&object, CELL_SYMBOL).expect("a raising program declares the cell");
    assert_eq!(
        emitted,
        u64::from(ck_lower::raise_cell::size_for(PROBE_DEPTH)),
        "the emitted cell and the derived capacity are one number"
    );
    assert_eq!(emitted, 296, "104 B header + 4 frames x 48 B");
}

#[test]
fn a_raise_free_program_never_declares_the_cell() {
    let app = write_app("ck-trail-clean", RAISE_FREE_PROBE);
    let object = object_of(&app, &stdlib_root());
    // The positive control first: a reader that found NOTHING would report the
    // absence this test is about while proving only that it is broken.
    assert!(
        symbol_size(&object, ENTRY_SYMBOL).is_some(),
        "the symbol reader really reads this object's symbol table"
    );
    assert!(
        symbol_size(&object, CELL_SYMBOL).is_none(),
        "a program that cannot fail must not carry the cell, trail or header"
    );
}

/// Compile one app directory to its object, at the level the `run` path ships.
fn object_of(app: &Path, stdlib: &Path) -> Vec<u8> {
    ck_driver::compile::compile_project_object(
        app,
        stdlib,
        ck_driver::compile::BackendOpt::default(),
    )
    .unwrap_or_else(|e| panic!("compile {}: {e:?}", app.display()))
}

/// `<repo>/`, four parents up from this crate's `CARGO_MANIFEST_DIR`.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

fn stdlib_root() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
}

/// Write a one-page app project into a fresh per-call temp directory.
fn write_app(prefix: &str, main: &str) -> PathBuf {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the probe's project dir");
    std::fs::write(
        dir.join("project.ck"),
        "mod Project\n\nconst name: String = \"trailprobe\";\nconst deps: List<String> = [];\n",
    )
    .expect("write project.ck");
    std::fs::write(dir.join("Main.ck"), main).expect("write Main.ck");
    dir
}
