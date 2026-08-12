//! FS5.2 — the recursion-safety + recursion-sizing driver query, end to end.
//!
//! `ck_driver::compile::analyze_app_recursion` is pure static analysis (no run,
//! no Docker): it loads a fixture app's closure, builds each module's function
//! call graph from name resolution (the *full* surface, so a self-call inside a
//! `match` arm is seen even though `match` codegen is unbuilt), enforces the
//! recursion-bound rule, and sizes each fn's recursion-aware call stack.
//!
//! Fixtures live under `tests/fixtures/recursion/` (deliberately **not** in
//! `tests/corpus/`, which the corpus `trap.md` harness scans) so these
//! error-path apps do not need a reconciled `trap.md`.

use std::path::PathBuf;

use ck_driver::compile::analyze_app_recursion;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("recursion")
        .join(name)
}

fn stdlib() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
}

fn codes(app: &str) -> Vec<&'static str> {
    let r = analyze_app_recursion(&fixture(app), &stdlib(), None)
        .unwrap_or_else(|e| panic!("`{app}` front-end must be clean: {e:?}"));
    r.diagnostics.iter().map(|d| d.code).collect()
}

// ---- The fib acceptance: parses + cycle-check passes + sizes to 11 frames ----

#[test]
fn fib_bounded_type_checks_clean_and_sizes_to_eleven_frames() {
    let r = analyze_app_recursion(&fixture("fib_bounded"), &stdlib(), None)
        .expect("fib_bounded front-end is clean");
    assert!(
        r.diagnostics.is_empty(),
        "a bound-declared self-cycle raises no recursion diagnostic: {:?}",
        r.diagnostics
    );
    // `fn rec<10> fib(n: Int)`: one 8-byte Int parameter × (10 + 1) = 88 bytes.
    let fib = r.stack_sizes.get("fib").expect("fib was sized");
    assert!(
        fib.is_bounded(),
        "a bounded recursion is not unbounded: {fib:?}"
    );
    assert_eq!(
        fib.bounded_bytes, 88,
        "11 frames of an 8-byte (single Int param) frame"
    );
}

/// A bounded `List<T, N>` parameter is worth `descriptor + N × stride`, and
/// BOTH halves of that are **project-global** facts declared in the stdlib's
/// `Types`, not on this page. The nominal `List` is one: a per-module
/// `scope.lookup("List")` misses it and the parameter sizes opaque, reporting
/// the whole chain unbounded. The descriptor is the other: `List<T, size>` is
/// declared `= (| position: usize, len: usize |)`, and the widths of those two
/// components live in the closure's field-type table — so this query builds its
/// layout tables over the WHOLE closure, exactly as `ckc sizes` and `--mem` do.
/// A per-page table reads the representation `Unknown` and the frame comes back
/// unbounded for the wrong reason.
#[test]
fn a_bounded_list_parameter_sizes_concretely_not_opaque() {
    let r = analyze_app_recursion(&fixture("list_param"), &stdlib(), None)
        .expect("list_param front-end is clean");
    let walk = r.stack_sizes.get("walk").expect("walk was sized");
    assert!(
        walk.is_bounded(),
        "every parameter here has a static bound: {walk:?}"
    );
    // `fn rec<2> walk(xs: List<Int, 4>, n: Int)`: the declared 16-byte
    // descriptor + 4×8 elements + 8 = 56 per frame, × (2 + 1) frames.
    assert_eq!(walk.bounded_bytes, 168, "3 frames of a 56-byte frame");
}

// ---- The error paths: an unbounded cycle is a compile error (E0901) ----------

#[test]
fn unbounded_self_recursion_is_e0901() {
    assert!(codes("unbounded_self").contains(&"E0901"));
}

#[test]
fn unbounded_mutual_recursion_is_e0901() {
    let r = analyze_app_recursion(&fixture("mutual_unbounded"), &stdlib(), None)
        .expect("clean front-end");
    let e0901: Vec<_> = r.diagnostics.iter().filter(|d| d.code == "E0901").collect();
    assert_eq!(e0901.len(), 1, "one cycle: {:?}", r.diagnostics);
    // The message names the full cycle path (both functions, closing back).
    assert!(
        e0901[0].message.contains("a → b → a"),
        "cite the cycle: {}",
        e0901[0].message
    );
}

#[test]
fn unbounded_transitive_recursion_is_one_e0901() {
    let r = analyze_app_recursion(&fixture("transitive_unbounded"), &stdlib(), None)
        .expect("clean front-end");
    let e0901: Vec<_> = r.diagnostics.iter().filter(|d| d.code == "E0901").collect();
    assert_eq!(e0901.len(), 1, "one maximal cycle: {:?}", r.diagnostics);
}

#[test]
fn bounded_mutual_recursion_is_clean() {
    let r = analyze_app_recursion(&fixture("mutual_bounded"), &stdlib(), None)
        .expect("clean front-end");
    assert!(
        r.diagnostics.is_empty(),
        "one bound in the cycle satisfies the rule: {:?}",
        r.diagnostics
    );
}

#[test]
fn rec_on_a_non_recursive_fn_is_e0902() {
    assert_eq!(codes("spurious_rec"), vec!["E0902"]);
}
