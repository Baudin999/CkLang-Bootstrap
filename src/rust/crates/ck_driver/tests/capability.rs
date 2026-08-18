//! The **capability matrix** gate: one fixture per (law, position) cell, each
//! declaring what the compiler does with that cell *today*.
//!
//! The four front-end stages each have a unit-granularity fixture tree
//! (`tests/lex`, `tests/parser`, `tests/resolve`, `tests/types`). The back half —
//! lowering, codegen, running — had only whole-program instruments: the corpus
//! apps (all-or-nothing, and `corpus.rs` is resolution-only so it cannot even see
//! a lowering failure) and the one-off `*_run.rs` gates. Which value-shape lowers
//! in which position was therefore discoverable only by writing a program and
//! hitting a wall.
//!
//! `tests/capability/` is that missing unit level. Each `.cktest` there is the
//! smallest program exercising exactly ONE cell, and carries a `# capability`
//! block naming the outcome:
//!
//! ```text
//! # capability
//!
//! lower: WithMutTarget
//! ```
//!
//! This binary walks the tree and reconciles declared against actual **strictly,
//! in both directions** — the same policy `reconcile_diagnostic_traps` applies to
//! `# trap`. A cell that starts *working* fails exactly as loudly as one that
//! breaks, so the declaration is updated in the same commit as the fix. That is
//! the point: the matrix is a ratchet, not a snapshot.
//!
//! **Failures are matched on the error VARIANT** (`ck_lower::LowerError::kind`,
//! `ck_driver::compile::MonoError::kind`, the `ck_codegen::CodegenError` shape,
//! the `E####` diagnostic codes) and never on a substring of a rendered message.
//! Rewording a diagnostic must not move a cell.
//!
//! **Six outcome forms, one per place the pipeline can stop** — and LC6
//! monomorphization is one of them (`monomorphize: NoInstantiation`). It runs in
//! the DRIVER, after F1 lowered the entry body and before F2 sees anything, so
//! it is a stage in its own right; folding it into `codegen:` would make one
//! word mean two stages. `classify_failure` below is where the mapping lives.
//!
//! **Two tiers, chosen by what the compiler actually did — not by what the
//! fixture declared.** Every cell first goes through the ordinary compile path
//! in-process; a cell that stops at typecheck / lowering / codegen never touches
//! Docker. Only a cell that assembles an object goes on to link and run in the
//! shared `ck-test` container, because only then is there an exit code to
//! observe. A red cell that turns green therefore reports its *exact* new
//! `runs: <n>` line in the failure message.
//!
//! **Two axes, not one** (owner ruling #26, 2026-08-13). WHERE a cell is
//! observed and WHAT was observed are separate questions, and the outcome form
//! answers only the second. The optional `entry: test` line answers the first:
//! it routes the cell through [`observe_tests`] whatever its outcome form is,
//! so "the `ckc test` entry, stopping before running" — the whole class of
//! test-path boundaries, previously expressible only as prose — is now a cell.
//! Nothing about strictness changes: the observer reports the REAL stage the
//! compiler stopped at, and reconciliation stays exhaustive in both directions.
//! `run` is the implicit default and is never written; `test` is the only
//! admitted value.
//!
//! ONE test binary walks the whole tree — deliberately. `ck_driver` already links
//! a hundred-odd integration binaries; the matrix is data, and data does not need
//! a binary per row.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use ck_cktest::{Capability, CapabilityCell, Entry, parse, reconcile_capability};

mod common;
use ck_codegen::{BackendOpt, CodegenError};
use ck_driver::compile::CompileError;
use ck_driver::run::RunError;

/// The exact number of cells in `tests/capability/`. Every fixture exercises
/// one cell, so this is the matrix's size, asserted for **equality** — the same
/// shape as the conformance harness's untrapped-diagnostic ratchet.
///
/// A floor would have been a ceiling. `>=` guards only against the directory
/// being emptied; it lets the matrix sit at ten cells forever while the set of
/// (law, position) pairs it is supposed to cover keeps growing, which is the
/// "threshold that never ratchets" failure the project's allow-list policy
/// exists to prevent. Equality makes every change to the tree a conscious edit:
///
/// - **adding cells** fails until this number is raised in the same commit —
///   the intended direction, and the reason a slice that touches lowering
///   should land its cells alongside the change that moved them;
/// - **deleting cells** fails too. A cell is only legitimately removed when the
///   law it pins stops existing; that is a deliberate act, not a side effect.
// Newtype-constructor typing, 2026-08-18: +1 cell
// (`tag_newtype_ctor_result_is_under_determined`).
//
// List-literal bound, 2026-08-18: 437 -> 439. `Grammar.ckx`'s `max 128` on
// `list_lit` was declared and enforced nowhere — a 200-element literal checked
// clean — so the two cells that make it real land with the enforcement:
// `list_literal_at_the_declared_maximum` (128 elements, runs) and
// `list_literal_past_the_declared_maximum_refuses` (129, E0148). Both marked,
// neither BROKEN, so the other two ratchets do not move.
// The Equals auto-derive, 2026-08-18: 440 -> 442. The derive's two
// discriminating cells land with the body that makes them pass —
// `auto_derived_equals_discriminates_on_a_field` (fields differ -> 7, so a body
// that answered `true` blindly cannot pass) and
// `auto_derived_equals_not_equals_is_derived_too` (the `!=` glyph, so the
// derived impl owes `not_equals` as well as `equals`). The fixed cell itself is
// a RENAME (`auto_derived_equals_on_a_record_does_not_lower` ->
// `auto_derived_equals_on_a_record`), which holds this count.
//
// The coercion turbofish on a container, 2026-08-18: 442 -> 447. The written
// coercion `x::String` performed nothing on a non-scalar receiver and said
// nothing about it, so §1a's strict `fn` boundary had no escape at all and
// every `String` wider than its literal died at E0702 / E0722. Three cells land
// with the clause that fixes it — `string_coercion_turbofish_widens_a_local`
// (the accepting side), `string_coercion_turbofish_refuses_a_narrowing` (the
// §1.4 fit gate, the same clause refusing), and
// `list_coercion_turbofish_widens_a_local` (the parity that makes "no second
// path for a specific type" checkable) — and two more pin what the same probe
// found and deliberately did NOT fix:
// `coercion_turbofish_with_type_arguments_needs_parentheses` (the parse gap)
// and `a_let_slot_narrows_a_computed_bound_unchecked` (the owner fork).
//
// The `String` surface probe, 2026-08-18: 447 -> 454. Seven cells recording
// what a systematic sweep of the type found and this commit did not change —
// one positive (`a_string_payload_crosses_the_actor_boundary`, with a measured
// control), four gaps (`a_module_const_string_does_not_fold`,
// `string_size_of_is_composed_but_never_implemented`,
// `string_ord_is_composed_but_never_implemented`,
// `collection_len_on_a_string_does_not_lower`) and two BY DESIGN refusals whose
// diagnostics send the reader the wrong way
// (`a_show_impl_returning_a_bare_string_literal_refuses`,
// `an_actor_state_slot_does_not_coerce_a_string`).
//
// The console, 2026-08-18: 454 -> 460 (merged; the branch measured 440 -> 446
// against the pre-`String` trunk). `Stdio` + `effect Console` land as the
// standard library's console (`tests/corpus/stdlib/Stdio.ck`), and six cells
// land with them. Five are WORKS and pin the unit's own laws — allocation-free
// integer rendering, the `-1` end-of-input sentinel that exists because
// `String` cannot be empty, one chunk splitting into two lines, an over-long
// line keeping its tail, and the effect answering through a caller's region
// because an operation may not return a length. The sixth is BROKEN and was
// found by building them: `a_floor_load_in_a_test_fn_body_does_not_lower`. It
// blocked nothing — the console routes around it through `Stdio::last_len`,
// which is the better surface regardless.
// The `let` slot's fit gate, 2026-08-18: 454 -> 455. ONE cell lands with the
// gate that closes the unchecked-narrowing hole:
// `a_bounded_list_write_through_an_impl_head`, which proves the capability the
// gate constrained is still reachable. `List` has no `set`, so `let joined:
// List<Int, 4> = xs.take(i) ++ [v] ++ xs.drop(i + 1)` was the only spelling of a
// bounded-list WRITE; it is now E0715, and the write that replaces it names the
// bound in an IMPL HEAD — where `Prelude.ck`'s own `impl Concat<List<Int, sa>,
// List<Int, sb>, List<Int, sa + sb>>` already names one — and re-presents the
// descriptor through the newtype constructor, the `List` twin of `Types.ck`'s
// `String((| wide.value.position, wide.value.len |))` round-trip. That cell
// RUNS; the spelling it replaces never did. The two cells the gate MOVED are
// renames and hold this count:
// `list_concat_bound_narrows_through_a_let_slot` ->
// `list_concat_bound_does_not_narrow_through_a_let_slot`, and
// `a_let_slot_narrows_a_computed_bound_unchecked` ->
// `a_let_slot_refuses_a_narrowing_it_cannot_prove`.
// The coercion turbofish's FOLLOW rule, 2026-08-18: 454 -> 457. The gap cell
// `coercion_turbofish_with_type_arguments_needs_parentheses` is fixed and
// renamed to `coercion_turbofish_with_type_arguments_on_an_identifier` (a
// rename, so it holds the count), and THREE cells land with the rule that fixed
// it — one per direction the rule can be got wrong.
// `two_comparisons_in_an_argument_list_stay_comparisons` is the measured
// counter-example the rule exists for (`two(a < b, c > d)`, seven tokens all
// inside the scan's allow-list): a relaxation that admitted a terminal
// bare-angle list on sight miscompiles it. `coercion_turbofish_ends_an_expression_bodied_fn`
// pins the two FOLLOW members that are not punctuation — the next declaration
// keyword and end-of-file — on one page, so neither half can be narrowed
// unobserved. `coercion_turbofish_under_a_method_call_needs_parentheses` pins
// the set's OTHER side: `.` is deliberately outside it, so the coercion the
// reader means to call into keeps its parenthesised receiver, and the day that
// ruling changes the cell says so.
//
// MERGED, 2026-08-18. Three branches off one trunk (454), landing together and
// composing rather than colliding: console +6, the `let` gate +1 (one added,
// two renamed), the coercion tail +3 (three added, one renamed). 464.
const CELL_COUNT: usize = 464;

#[test]
fn capability_matrix_matches_the_compiler() {
    let root = repo_root();
    let fixtures = collect_fixtures(&root.join("tests").join("capability"));
    // Two asserts rather than one equality, so each direction carries the
    // instruction that actually applies to it.
    let found = fixtures.len();
    assert!(
        found >= CELL_COUNT,
        "the capability matrix has {found} cell(s), but `CELL_COUNT` says \
         {CELL_COUNT} — cells were REMOVED. A cell is only removed when the law it \
         pins stops existing; if that is what happened, lower `CELL_COUNT` to \
         {found} in this commit and name the retired law in the message."
    );
    assert!(
        found <= CELL_COUNT,
        "the capability matrix has {found} cell(s), but `CELL_COUNT` says \
         {CELL_COUNT} — raise `CELL_COUNT` to {found} in this commit. The matrix \
         ratchets UP: a slice that moves a capability lands its cells alongside \
         the change that moved it."
    );

    let stdlib = root.join("tests").join("corpus").join("stdlib");
    // Swept across the shared bounded pool (`common::sweep`) rather than one
    // cell at a time: the cells are independent by construction — each
    // materializes its own temp project, links its own binary into its own
    // `/work/<key>/` subdir, and reads back its own meta stream — and the sweep
    // preserves fixture order, so this report is byte-identical to the serial
    // one. Verified by running the whole tree at one worker and at twelve: the
    // same eight cells, in the same order.
    let failures = common::sweep(&fixtures, |path| {
        check_cell(path, &stdlib)
            .err()
            .map(|message| format!("--- {} ---\n{message}", rel(path, &root)))
    });

    assert!(
        failures.is_empty(),
        "{n} capability cell(s) no longer match their declaration:\n\n{joined}",
        n = failures.len(),
        joined = failures.join("\n\n")
    );
}

/// Materialize one fixture as a project, observe what the compiler does with it,
/// and reconcile that against its `# capability` declaration.
fn check_cell(path: &Path, stdlib: &Path) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read failed: {e}"))?;
    let test = parse(&raw).map_err(|e| format!("parse: {e}"))?;
    let declared = test
        .capability
        .as_ref()
        .ok_or("fixture carries no `# capability` block; every cell must declare its outcome")?;
    if test.pages.is_empty() {
        return Err("fixture has no `# page:` blocks".into());
    }

    let app = TempApp::materialize(path, &test)?;
    // The cell's ENTRY picks which command is asked — `ckc run` or `ckc test`
    // — and nothing else: both observers report the real stage the compiler
    // stopped at, so a test-entry cell that stops at lowering still fails
    // loudly with its `lower:` line. The observed outcome is paired back with
    // the entry it was taken through, so the failure report prints the whole
    // block to write rather than half of it.
    let outcome = match declared.entry() {
        Entry::Test => observe_tests(app.dir(), stdlib, app.work_key())?,
        Entry::Run => observe(app.dir(), stdlib, app.work_key())?,
    };
    let actual = CapabilityCell::new(declared.entry(), outcome);
    let recon = reconcile_capability(declared, &actual);
    if recon.is_clean() {
        Ok(())
    } else {
        Err(recon.report())
    }
}

/// Run the ordinary `ckc run` path over the materialized app and classify where
/// it stopped. The compile stages all run in-process; only a program that
/// assembles reaches the container.
fn observe(app: &Path, stdlib: &Path, work_key: &str) -> Result<Capability, String> {
    let outcome = ck_driver::run::run_project(
        app,
        stdlib,
        ck_driver::container::TEST_CONTAINER,
        work_key,
        BackendOpt::default(),
        false,
    );
    match outcome {
        Ok(run) => Ok(Capability::Runs(run.exit_code)),
        Err(error) => classify_failure(app, stdlib, error),
    }
}

/// The test-entry twin of [`observe`]: run the app's `test fn`s through the
/// real `ckc test` path and reconcile the meta stream into the per-test tally.
///
/// The tally comes from [`ck_driver::harness::reconcile`] — the same function
/// the CLI prints — so a cell pins what the *tests* did, independently of how
/// the CLI then words its summary or picks its exit code (that half is gated by
/// `test_cmd_run.rs`). A compile failure classifies exactly as on the run path.
fn observe_tests(app: &Path, stdlib: &Path, work_key: &str) -> Result<Capability, String> {
    let outcome = ck_driver::run::run_tests(
        app,
        stdlib,
        ck_driver::container::TEST_CONTAINER,
        work_key,
        BackendOpt::default(),
    );
    match outcome {
        Ok(run) => {
            let report = ck_driver::harness::reconcile(&run.events);
            Ok(Capability::Tests {
                passed: report.passed_count(),
                failed: report.failed_count(),
            })
        }
        Err(error) => classify_failure(app, stdlib, error),
    }
}

/// Classify a compile-path failure into the stage it stopped at — shared by
/// both observers, so which command was asked can never change which stage a
/// broken cell reports.
fn classify_failure(app: &Path, stdlib: &Path, error: RunError) -> Result<Capability, String> {
    match error {
        RunError::Compile(CompileError::FrontEnd(rendered)) => front_end_codes(app, stdlib)
            .ok_or_else(|| {
                format!(
                    "the front end rejected the cell, but the check pass reported no \
                     diagnostic to name it by. Rendered failure:\n{rendered}"
                )
            }),
        RunError::Compile(CompileError::Lowering(e)) => Ok(Capability::Lower(e.kind().into())),
        // LC6 stamping is a DRIVER stage between F1 and F2, so it gets its own
        // outcome form rather than being folded into `codegen:` — matched on
        // `MonoError::kind`, never on the rendered message, like its siblings.
        RunError::Compile(CompileError::Monomorphize(e)) => {
            Ok(Capability::Monomorphize(e.kind().into()))
        }
        RunError::Compile(CompileError::Codegen(e)) => Ok(Capability::Codegen(
            // Two variants, matched structurally: the `# capability` name is the
            // variant, never a slice of the rendered message.
            match e {
                CodegenError::Unsupported(_) => "Unsupported",
                CodegenError::Backend(_) => "Backend",
            }
            .into(),
        )),
        other => Err(format!(
            "the cell stopped somewhere the matrix has no outcome form for — it is \
             neither a front-end, lowering, monomorphization, codegen, nor run \
             result. Give it its own `# capability` form rather than forcing it \
             into an existing one:\n{other:?}"
        )),
    }
}

/// The diagnostic codes the full `ckc check` cascade (resolution + the type
/// checker) raises for the app — the identity a `typecheck:` line declares.
/// `None` when the cascade is clean, which contradicts a `FrontEnd` failure.
fn front_end_codes(app: &Path, stdlib: &Path) -> Option<Capability> {
    let (_, files) = ck_driver::app::closure_check_diagnostics(app, stdlib);
    let codes: Vec<String> = files
        .iter()
        .flat_map(|(_, _, diags)| diags.iter().map(|d| d.code.to_owned()))
        .collect();
    if codes.is_empty() {
        None
    } else {
        Some(Capability::typecheck(codes))
    }
}

/// A fixture's pages written out as a real project directory — the app the
/// compile path loads. Removed on drop, along with the run's work subdir.
struct TempApp {
    dir: PathBuf,
    work_key: String,
}

impl TempApp {
    /// Write every `# page:` block into a fresh directory, synthesizing the
    /// `project.ck` manifest when the fixture does not supply one (the cells are
    /// about language shapes, not about project boilerplate).
    fn materialize(path: &Path, test: &ck_cktest::CkTest) -> Result<Self, String> {
        static SEQ: AtomicU32 = AtomicU32::new(0);
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("fixture has no file stem")?;
        let work_key = format!(
            "ck-capability-{}-{}-{stem}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        );
        let dir = std::env::temp_dir().join(&work_key);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).map_err(|e| format!("create app dir: {e}"))?;

        let mut has_manifest = false;
        for page in &test.pages {
            let name = page.path.trim_start_matches('/');
            has_manifest |= name == "project.ck";
            let target = dir.join(name);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("create page dir: {e}"))?;
            }
            fs::write(&target, &page.source).map_err(|e| format!("write page {name}: {e}"))?;
        }
        if !has_manifest {
            let manifest = format!(
                "mod Project\n\nconst name: String = \"{stem}\"\nconst deps: List<String> = []\n"
            );
            fs::write(dir.join("project.ck"), manifest)
                .map_err(|e| format!("write project.ck: {e}"))?;
        }
        Ok(Self { dir, work_key })
    }

    fn dir(&self) -> &Path {
        &self.dir
    }

    fn work_key(&self) -> &str {
        &self.work_key
    }
}

impl Drop for TempApp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
        let _ = fs::remove_dir_all(ck_driver::run::work_dir_for(&self.work_key));
    }
}

fn collect_fixtures(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("cktest"))
        .collect();
    out.sort();
    out
}

/// How many cells are marked `// STATUS: BROKEN` — valid, intended CkLang the
/// compiler does not deliver. **This number may only go DOWN by a fix.**
///
/// Brokenness is NOT derivable from the declared outcome, which is why it is
/// authored rather than computed: a cell can stop at `typecheck:` and be
/// perfectly correct (`named_tuple_is_sealed_from_traits` — the seal IS the
/// law), or reach `runs:` and be broken (`effect_row_is_not_checked_yet` — the
/// row is accepted and ignored). Only the author knows which.
///
/// Asserted for **equality**, the same shape as [`CELL_COUNT`] and for the same
/// reason — a `<=` cap would be a ceiling wearing a floor's name, letting the
/// broken set sit at its current size forever:
///
/// - **The count DROPS** — a fix landed. The gate fails so the constant is
///   lowered in the same commit as the fix. That is the ratchet tightening, and
///   it is the whole point: an untightened threshold is debt.
/// - **The count RISES** — a newly discovered bug got pinned. That is *good*
///   work and must stay possible, but it is a deliberate act: raise the number
///   and say in the commit message which bug you recorded. What this forbids is
///   brokenness accumulating silently.
///
/// **This is not the count of bugs in CkLang.** It is the count of *marked*
/// cells. Cells predating the STATUS convention (2026-08-12) carry no marker and
/// are invisible here regardless of whether they are broken; see
/// `unmarked_cells` below for that migration's own ratchet.
// stack(2c), 2026-08-14: 44 -> 43. `composes_error_does_not_deliver_stacktrace`
// flipped BROKEN -> WORKS — ruling #46 (3) deleted the `stacktrace` field, so
// refusing the projection is the law and not a defect.
// T4 residue, 2026-08-15: 43 -> 42. `module_const_reference` flipped BROKEN ->
// WORKS — the signature pass lifts every `const`'s declared ascription, so the
// body walker types a const ref by its declaration instead of `Unknown` and an
// operator on one selects the same impl an operator on a literal does.
// INPUT vertical, 2026-08-15: 42 -> 43. `fn_main_declares_a_parameter` records a
// newly pinned bug — `ckc check` calls an arity-one `fn main` clean and codegen
// then dies on the parameter's use, so the two stages disagree about an arity the
// entry ABI (`crt/ck_start.s`) settles: `ck_entry()` is called with no arguments.
// Records vertical, 2026-08-16: 45 -> 46. `record_nested_field_path_store_does_not_lower`
// pins that the bootstrap's `with mut` lowering stops at depth-one field paths —
// `q.Home.Street with mut …` refuses while its flat twin lowers and runs; the
// selfhost Gen lowers the same shape at the coherence table's composed offsets,
// so the flip belongs to the D1 lane (ck_lower mut_lower).
// Lists vertical, 2026-08-16: 46 -> 48. Two newly pinned bootstrap bugs, both
// sides of the same envelope: `list_index_into_an_empty_literal` — the
// `ListLayout` carrier has no plan for a `[]` literal under an index, though
// `[]` alone binds and runs (ck_lower list_lower lane); and
// `list_index_below_zero` — E0756 is exact above the bound and lax below it,
// so `xs[0 - 1]` reads one word before the reservation and runs (Law 4's
// both-directions clause). The selfhost answers the closed law in both cells.
// Record list elements, 2026-08-17: 48 -> 50. Two newly pinned bugs, both
// UNCOVERED by closing `record_as_list_element` rather than caused by it — its
// refusal was the lid on both. `record_literal_field_order_is_lost_crossing_a_fn`
// — a record literal is laid out in the order its fields are WRITTEN, not the
// order they are DECLARED, so a callee reading the shared ABI row gets the wrong
// field back and the program runs (ck_lower record_lower lane; the list element
// now writes by name into its declared row, which is the same fix one tier over).
// `a_list_literal_in_a_test_fn_body_fails_the_suite` — any arena-allocating
// construct in a `test fn` body fails the test, with no read of it and a
// trivially-true predicate, while the identical literal on the `run` entry is
// correct; it had never been executed because `corpus_test_run/lists` stopped at
// `ListLayout` in a sibling body, and `corpus_run` gates that app on `exit: 0`,
// which the driver returns even when the tests it ran failed.
// Size binders, 2026-08-17: 50 -> 51, and it is a MARKING, not a regression.
// `const_generic_fn_call` was already broken and already unmarked; this slice
// rewrote it because its declared outcome changed (E0706 -> E0760) and marked it
// on the way past, which is exactly the migration `UNMARKED_CELL_COUNT` exists
// to drive — 148 -> 147 in the same commit. The outcome moved because the
// diagnostic that used to stop it was the WRONG one: `n: Size` is a value
// binder, and E0706 is a type-parameter diagnostic it drew only because
// `FnDecl::generic_params()` discarded the `: Size` ascription and the signature
// pass allocated every binder a `TypeVarId`. The remaining gap is the real one —
// nothing monomorphises `n` to the caller's literal, so `fn main`'s footprint is
// not provable (E0760).
// `or`-union tagged frame (UN1), 2026-08-17: 50 -> 52. Two newly pinned bugs,
// both the REMAINDER of closing `match` over a union return — the construct
// itself now lowers and runs (`union_return_match_*`), and what is left is
// named rather than guessed. `union_arm_of_a_whole_data_union_refuses` — an arm
// whose value is typed at a whole all-bare `data` union has no single member tag
// to store, so it refuses (`UnionValue`); the fix is one `data` union = one
// union member, which needs the variant→parent fact threaded into `ck_lower`.
// `union_return_of_a_bare_member_tail_refuses` — a fn declared `-> T or E`
// whose body is unconditionally one member: the pass never sees the DECLARED
// return, so the tail is not lifted and codegen refuses; the fix is to thread
// the return `Ty` into `lower_body_full`. Both are honest refusals of a shape
// that, before this slice, compiled only because no caller could consume it.
// Collection surface, 2026-08-17: 50 -> 51. `list_size_of_is_composed_but_never_implemented`
// records one newly pinned bug with three faces. `Types.ck` gives `List` a
// `composes Collection<T, size>` clause and `Collection` composes `Sized<T, size>`,
// so `size_of` is DECLARED on every list — and it is E0728 at every call site,
// because (1) an impl head's free const is not in scope in the method body that
// would return it (`impl Collection<List<Int, n>, n> { fn size_of(..) = n }` is
// E0301), (2) the parameter-as-field reading `Bounded.ck` documents is not live
// (`c.size` is E0718), and (3) a `composes` clause with no matching impl is
// accepted in silence, so nothing ever asked. `len` — the runtime half of the
// same pair — runs; the compile-time half never has.
// Newtype-constructor typing, 2026-08-18: 54 -> 49, and `CELL_COUNT` 437 -> 438.
// SIX cells flipped to WORKS, ONE new cell pinned BROKEN. Only one of the six
// was earned by this commit's code change: `newtype_ctor_call_as_an_operator_operand`.
// `ck_types::field_access::newtype_rep_ty` answered only the NAMED-TUPLE rep
// shape, so a scalar-rep `newtype` (`DateSpan = i64`) had no constructor type,
// its `N(r)` call synthesized `Unknown`, the coherence probe (which needs a
// `Ty::Nominal` operand to project its key from) dropped the operand pair, and
// lowering emitted the `Unsupported` codegen refused. Both rep shapes now come
// out of that one function — the same one the `v.value` accessor already read.
// The other five — `money_{add,equals,show}_operator_does_not_lower`,
// `money_value_projection_does_not_lower`,
// `tag_newtype_operator_across_a_module_boundary` — were ALREADY green at
// `b5668540` and had simply never been re-run: `--test capability` is the only
// harness that executes them and it had not run since the slices that fixed
// them merged (plan.md §1, §6). Flipping them is reconciliation, not a fix, and
// the distinction is written here rather than left for the next reader to infer.
// The new cell is `tag_newtype_ctor_result_is_under_determined`: a constructor
// on a newtype with an UNFILLED generic parameter still has no RESULT type, so
// its value crosses a declared boundary unchecked and the Cranelift verifier is
// what catches it. That is the deliberate residue of the same change, named
// rather than guessed.
//
// Literal scan window, 2026-08-18: 54 -> 52. A literal's scan window ended at an
// ordinary token boundary, so the two spellings whose own pattern names a
// non-body character could never be scanned as one lexeme: `Money<USD>`'s
// grouping `,` and `Money<EUR>`'s decimal `,`. The window is now widened by the
// CLAIM'S OWN pattern characters and the pattern walks the widened tail
// longest-first, so it — not a byte class — decides where the lexeme ends.
// `money_usd_grouped_literal` and `money_eur_literal` run. `geo_literal_*` moved
// with them (its pattern names `' '`) but is still BROKEN one stage later, so it
// pays no ratchet: it now lexes and typechecks, and parks in the fold, whose
// named-tuple construction the bounded evaluator has no form for.
//
// Closed currency tag, 2026-08-18: 47 -> 46. `money_unknown_currency_tag_is_accepted`
// was BROKEN because `Money<ZZZ>` was ACCEPTED, and it is not any more, so the
// cell retired itself and was renamed to what it now pins:
// `money_unknown_currency_tag_refuses` (a rename, so `CELL_COUNT` holds at 440).
// The refusal itself was earned by `2237a6a4` (the size-binder slice) and had
// simply never been re-run — `--test capability` is the only harness that
// executes these cells; the same gap that stranded the six newtype cells above.
// What this commit earned is the second half, and the half that makes the cell
// WORKS rather than merely green: the refusal arrived as **E0742**, whose text
// says the slot "takes a number the compiler has", and `Money<currency: Currency>`
// takes no number at all — `USD` is legal there and is no more a number than
// `ZZZ` is. One code explaining two disjoint admissible sets is a diagnostic
// carrying two facts (Law 2), so the tag slot renames: E0742 keeps the numeric
// slot, **E0757** is the closed-`data`-tag slot and enumerates the tag's
// variants. `ck_types::param_args::closed_tag_slot` picks between them off the
// DECLARED ascription, never off the argument or the position.
//
// Also reconciled here, both moved by `2237a6a4` and neither by this tree's
// compiler slices (verified by rebuilding `ckc` at every commit from `b5668540`
// forward): `const_generic_fn_call` typecheck: E0760 -> codegen: Unsupported —
// its E0760 was read off `ckc check`, where the footprint door lives
// (`load.rs:403`), not off the `ckc run` path the matrix observes; and
// `impl_method_signature_size_param` codegen: Unsupported ->
// monomorphize: NoInstantiation, the first cell of the new sixth outcome form.
// Neither is marked, so neither pays a ratchet — `impl_method_signature_size_param`
// is a genuine BROKEN that the marker migration has not reached yet, and marking
// it here would have masked the decrement above.
// FS5 arena on the test entry, 2026-08-18: 46 -> 45.
// `a_list_literal_in_a_test_fn_body_fails_the_suite` is fixed and renamed to
// `a_list_literal_in_a_test_fn_body_runs` (a rename, so `CELL_COUNT` holds at
// 440). The test entry lowered `Arena::alloc` and not `Arena::install`, and
// passed `None` for the entry's install fn on the reasoning that the test path
// "retargets allocations in the codegen tier rather than through an entry
// prologue" — true of WHERE an allocation goes, and not of whether the arena
// exists. Every allocating `test fn` therefore bumped against a zero header
// (`0 + n > 0`) and raised `OutOfMemory::Exhausted`. Both halves of the FS5 pair
// now reach the test object and the prologue runs, the same one a `fn main`
// program gets. The fix is in the entry emit, not the list tier: the list tier
// emitted the same `Alloc` on both paths throughout, which is what the cell said.
// LC10 boundary emit order, 2026-08-18: 45 -> 44.
// `a_loop_bound_raise_in_the_entry_tail_is_swallowed` is fixed and renamed to
// `a_loop_bound_raise_in_the_entry_tail_is_reported` (a rename, so `CELL_COUNT`
// holds at 440). `ck_codegen::cfg::emit_return` emitted the LC10 boundary tag
// load at the TOP of the function, ahead of the `match mode` that emits the
// tail — "before the return" read as "before the return is emitted", and the
// tail is part of that emission. For `Return(Some(call overrun))` the order was
// `load tag` (0) -> `brif` -> `call overrun` (stores tag = 1) -> `return dummy`:
// the check ran before the call it existed to observe, and the propagation
// dummy became the exit code. The `let` twin escaped because its call is a
// Floor STATEMENT emitted ahead of the terminator; a `Panic::raise` tail
// escaped because `raise_lower::lower_tail` emits its own in-block check for a
// call in the may-raise fn set, which is seeded only from `Panic::raise` op
// references — a `while<N>` bound raise seeds nothing. The check now sits at
// each `ReturnMode`'s own return site, after the tail, so the boundary is a
// boundary for every raise kind rather than only the ones the pass already
// checked in-block. The may-raise seed is deliberately NOT widened: doing so
// would re-mask the mis-ordered emit exactly as `Panic::raise` did.
// Effect-row marker migration, 2026-08-18: 44 -> 45, and `UNMARKED_CELL_COUNT`
// 146 -> 145. `effect_row_is_not_checked_yet` was NOT newly broken and no bug was
// found: the cell had declared `runs: 0` and said "still BROKEN" in its own prose
// since T17, while carrying no `// STATUS:` line. So it sat in the unmarked set,
// which is exactly the undercount this ratchet's sibling warns about — a cell
// invisible to `grep -l '^// STATUS: BROKEN'` is invisible to the fix queue. The
// two ratchets moved in opposite directions because a cell leaves the unmarked
// set precisely by entering the marked one.
//
// THE ROW LAW, 2026-08-18: 45 -> 44. Marking it is what put it in the fix queue,
// and it came straight back out. A written `effect` row is now reconciled against
// what the body incurs — **E0413** under-declaring, **E0509** over-declaring
// (`ck_effects::rows`, fed by `ck_resolve::effect_rows` off `module_fns` and by
// the driver's `frame_facts`, the sibling of `interface_ops`). The cell is
// renamed to `effect_row_is_checked_in_both_directions` (a rename, so
// `CELL_COUNT` holds at 440) and declares `typecheck: E0413, E0509, E0509` — the
// three violations its page carries. `UNMARKED_CELL_COUNT` does not move: the
// cell keeps its marker, which now reads WORKS.
// THE HEAD-SHAPE TAIL, 2026-08-18: 44 -> 43. `ck_types::lift::lift_type_expr`'s
// two-segment `Mod::Type` branch returned `Ty::nominal(id, [])` straight off the
// nominal-roster hit, skipping the `data_or_nominal` tail every bare head takes
// through `lift_scope_head` -> `nominal_ty_of`. Same `TypeId`, two shapes: a
// `data` head lifted to its variant union spelled `Shade` and to the opaque
// nominal spelled `Hue::Shade`, so `assignable(Shade::Dim, ..)` took case 2 (tag
// membership, holds) inside the declaring module and case 1 (TypeId equality,
// `Shade::Dim != Shade`) outside it. The branch now ends in `data_or_nominal`.
// The cell is renamed to `data_variant_lifts_to_its_union_across_a_module` (a
// rename, so `CELL_COUNT` holds at 440) and declares `runs: 42`. It carried an
// OWNER CALL — "is a variant module-private in element position?" — which the
// fix answers: it is not, in any position.
// THE DERIVE HAD NO BODY, 2026-08-18: 43 -> 42. `record … composes Equals` was
// real to the front end and absent from the back half: coherence phase 2
// (`ck_types::coherence::register_derives`) allocated an `ImplId` carrying a span
// and NO methods, which is enough for `T is Equals` to probe Yes — so `p == q`
// resolved, typed `Bool`, and `ckc check` reported the program CLEAN — and then
// codegen found no `FnId` behind it and fell through every arm of
// `emit_call_value` to `unsupported Floor IR form`. The row existed; the body
// never had, and the comment above phase 2 said so ("the derived body is
// deferred with the instantiation set").
//
// `ck_load::derive` now writes that body, source-to-source, on the §2a actor
// desugar's precedent (`plan_traits.md` §3: "there is no compiler-level `==`",
// so a derive owes a real hand-writable impl, never a codegen arm). The pass is
// project-global — derivability is: a field's `Equals` may live in another
// module — and it CONSUMES the sugar, cutting `Equals` out of the `composes`
// clause so the page carries the impl instead of a clause anything downstream
// has to interpret. `ck_types` was not touched: with the clause gone, phase 2
// never sees the record, and the generated impl registers through phase 1 like
// any hand-written one.
//
// It derives only where the equality it is about to write genuinely resolves —
// a field type reaching a REAL `impl Equals<…>`, or another derived record. That
// is stricter than **E0711**, deliberately: a `data … composes Equals` holds a
// coherence row that no `==` can reach (its values type as the VARIANTS — the
// still-OPEN `data_sum_composes_equals_has_no_equals_method`), so E0711 passes a
// record like the stdlib's `LogLine { level: LogLevel, … }` that a generated
// body would fail on, and `LogLine` is in every app's closure. Records that miss
// the bar — `snake`'s `Player { body: List<Pos, 256>, … }` — keep their clause,
// their bodyless row, and today's behaviour byte for byte; what blocks them is
// `Equals` over a `List` and over a `data`, not the derive.
//
// The cell is renamed to `auto_derived_equals_on_a_record` (the old name stated
// the bug) and declares `runs: 42`. Two cells land with it, so `CELL_COUNT`
// moves 440 -> 442: `auto_derived_equals_discriminates_on_a_field` (the same
// program with `y` differing — 7, so the body reads every field) and
// `auto_derived_equals_not_equals_is_derived_too` (the `!=` glyph, so the derive
// owes both of the trait's methods). Neither is BROKEN, so this ratchet moves
// only for the cell that was fixed.
// The coercion turbofish on a container, 2026-08-18: 42 -> 43, and the
// direction is worth reading rather than counting.
// `list_concat_bound_does_not_narrow_through_the_turbofish` came OFF the list
// (-1): it pinned "the pin is simply not consulted", and it is consulted now.
// Two newly-probed defects went ON (+2), neither of them a regression:
// `coercion_turbofish_with_type_arguments_needs_parentheses`, where
// `x::String<128>` dies in the PARSER at E0146 because a path segment cannot
// carry generic arguments; and `a_let_slot_narrows_a_computed_bound_unchecked`,
// where the `let` slot's fit gate reads only a LITERAL measure and so lets a
// non-literal initializer assert any bound it likes. The second is an owner
// fork, not an unfixed bug: gating it deletes the only spelling of a bounded
// list write the language has.
//
// The `String` surface probe, 2026-08-18: 43 -> 47. Four newly pinned gaps,
// none of them regressions and none of them fixed here: a `String`-typed module
// `const` cannot be READ (`lower: ConstUnfoldable` in all four measured
// corners, so it is the const folder and not the coercion); `Sized::size_of`
// and `Ord` are both in `String`'s `composes` clause with no impl answering
// either; and `Collection::len` on a `String` type-checks against an impl for a
// trait `String` does not compose, then fails to lower. The last three are one
// defect wearing three faces — a `composes` clause is read back in NEITHER
// direction.
//
// The console, 2026-08-18: 47 -> 48 (merged; the branch measured 43 -> 44
// against the pre-`String` trunk). Building `Stdio` found that
// `Floor::load::<Int>` written directly in a `test fn` body reaches codegen
// unresolved while the `Floor::store` one line above it lowers, and while the
// SAME load reached through a cross-module `fn` (`Alloc::read`) lowers on BOTH
// entries — so the defect is which bodies the test entry stamps, not the leaf.
// Pinned by `a_floor_load_in_a_test_fn_body_does_not_lower`. It blocks nothing:
// the console reads its control block through `Stdio::last_len`, a cross-module
// call that was the better surface anyway. This is the raise the gate's own
// message sanctions ("pinning a newly found bug is good work").
// THE `let` SLOT'S FIT GATE, 2026-08-18: 47 -> 45, and it closes the owner fork
// two entries above. `check_block::coerce_into_slot` fit-gated a `let x: T = e`
// only when the initializer had a LITERAL measure and bailed otherwise, so a
// non-literal initializer took the annotation verbatim and the compiler ended up
// asserting a bound it never computed — Law 1 read backwards, since the bound is
// the capacity every later stage reserves from and `len ≤ size` is the invariant
// `Types.ck` states on the declaration line. The early return is gone: an
// unmeasurable value now measures its own DECLARED bound
// (`ck_types::coerce::declared_measure`), the largest content it could carry,
// which is conservative in the only direction that is safe. That is the SAME
// reader `coerce_container_into` hands the turbofish surface — `docs/values.md`
// rule 3 says the two surfaces are one operation, and they are now one function
// call apart with no second law between them.
//
// Both cells that flip were BROKEN for this one hole; both are RENAMES to what
// they now pin, so only the cell landing beside them moves `CELL_COUNT`.
//
// The fork it resolves was recorded as "gating it deletes the only spelling of a
// bounded list write the language has". True of the SPELLING, not the
// capability: that spelling never ran (`unsupported Floor IR form`), and its
// replacement does — `a_bounded_list_write_through_an_impl_head`, `runs: 42`.
// The codegen wall itself is NOT re-pinned: `ckc build` names a different span
// depending on where the concat sits, so it is not one form, and a cell naming
// a mechanism nobody measured is worse than no cell (Law 3).
// The coercion turbofish's FOLLOW rule, 2026-08-18: 47 -> 46.
// `coercion_turbofish_with_type_arguments_needs_parentheses` flipped BROKEN ->
// WORKS and renamed to `coercion_turbofish_with_type_arguments_on_an_identifier`.
// It had declared the fix an unsettled GRAMMAR FORK, and it was: relaxing
// `parse_bare_angle_generic_args` to admit a TERMINAL list is the one-line
// change and it eats `two(a < b, c > d)`, a running program. What settles it is
// a FOLLOW test that is exact rather than a heuristic — a terminal `<…>` on a
// `::`-reached segment is a coercion target iff the token after the matching
// `>` cannot BEGIN an expression — because a real `>` is the binary comparison
// operator and so always takes a right operand. The two sets are disjoint by
// construction; the rule is DECLARED in `Grammar.ckx` (`coercion_tail`) and
// read from there. Nothing downstream moved: the parser declines the segment
// and leaves the tail to the postfix fold, so `a::String<128>` builds the exact
// `CoercionExpr` `(a)::String<128>` already built.
//
// MERGED, 2026-08-18. The same three branches, moving this ratchet in both
// directions at once: console +1 (a newly pinned `Floor::load` defect), the
// `let` gate -2 (two cells fixed by one change), the coercion tail -1. 45.
const BROKEN_CELL_COUNT: usize = 45;

/// How many cells carry no `// STATUS:` marker at all — the convention's
/// migration debt. **Target 0; may only go DOWN.**
///
/// Same shape as the conformance harness's `MAX_UNTRAPPED_DIAGNOSTICS`: a cap
/// that only ratchets down, so the marker becomes universal by attrition rather
/// than by one large retrofit. Until it reaches 0, [`BROKEN_CELL_COUNT`]
/// undercounts, because an unmarked cell is invisible to the fix queue.
///
/// Marking a cell is cheap and does not touch its declaration: add one comment
/// line naming WORKS / BROKEN / BY DESIGN / OPEN, then lower this number.
/// `with mut` whole-value replace, 2026-08-17: `with_mut_record_valued_expr`
/// was unmarked and is now `WORKS` — the record local's frame is copied over in
/// place (`ck_lower::mut_lower`), so the cell carries a `runs:` and a marker at
/// last. Landed in the same merge as `const_generic_fn_call`'s marking, so the
/// two decrements compose: 148 -> 146.
const UNMARKED_CELL_COUNT: usize = 145;

/// The fix queue is a grep, and these two ratchets keep it honest:
///
/// ```sh
/// grep -l '^// STATUS: BROKEN' tests/capability/*.cktest
/// ```
#[test]
fn broken_cells_only_ratchet_down() {
    let root = repo_root();
    let fixtures = collect_fixtures(&root.join("tests").join("capability"));

    let mut broken = Vec::new();
    let mut unmarked = Vec::new();
    for path in &fixtures {
        let body =
            fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        match status_of(&body) {
            Some(s) if s.starts_with("BROKEN") => broken.push(rel(path, &root)),
            Some(_) => {}
            None => unmarked.push(rel(path, &root)),
        }
    }

    assert!(
        broken.len() <= BROKEN_CELL_COUNT,
        "{} cell(s) are marked BROKEN, but `BROKEN_CELL_COUNT` says {} — the \
         broken set GREW. Pinning a newly found bug is good work and this is not \
         a veto: raise `BROKEN_CELL_COUNT` to {} in this commit and name the bug \
         in the message. What this refuses is brokenness accumulating silently.\n\
         \nMarked BROKEN:\n  - {}",
        broken.len(),
        BROKEN_CELL_COUNT,
        broken.len(),
        broken.join("\n  - ")
    );
    assert!(
        broken.len() >= BROKEN_CELL_COUNT,
        "only {} cell(s) are marked BROKEN, but `BROKEN_CELL_COUNT` says {} — a \
         fix landed. LOWER `BROKEN_CELL_COUNT` to {} in the same commit as the \
         fix; a ratchet that is not tightened is a ceiling.",
        broken.len(),
        BROKEN_CELL_COUNT,
        broken.len()
    );

    assert!(
        unmarked.len() <= UNMARKED_CELL_COUNT,
        "{} cell(s) carry no `// STATUS:` marker, but `UNMARKED_CELL_COUNT` says \
         {} — a NEW cell landed without one. Every cell added from 2026-08-12 \
         states whether it WORKS, is BROKEN, is BY DESIGN, or is OPEN; an \
         unmarked cell is invisible to the fix queue.\n\nUnmarked:\n  - {}",
        unmarked.len(),
        UNMARKED_CELL_COUNT,
        unmarked.join("\n  - ")
    );
    assert!(
        unmarked.len() >= UNMARKED_CELL_COUNT,
        "only {} cell(s) are unmarked, but `UNMARKED_CELL_COUNT` says {} — \
         markers were added. LOWER `UNMARKED_CELL_COUNT` to {} in this commit. \
         The target is 0.",
        unmarked.len(),
        UNMARKED_CELL_COUNT,
        unmarked.len()
    );
}

/// The text after `// STATUS:` on a cell's first such line, if it has one.
///
/// Matched at the start of a line so a STATUS quoted inside a cell's prose
/// cannot be mistaken for the cell's own marker.
fn status_of(body: &str) -> Option<&str> {
    body.lines()
        .find_map(|l| l.strip_prefix("// STATUS:"))
        .map(str::trim)
}

/// A repo-relative path with `/` separators, for display.
fn rel(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// The repo root: `CARGO_MANIFEST_DIR` is `<repo>/src/rust/crates/ck_driver`.
fn repo_root() -> PathBuf {
    let mut p = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for _ in 0..4 {
        p = p.parent().expect("repo root").to_path_buf();
    }
    p
}
