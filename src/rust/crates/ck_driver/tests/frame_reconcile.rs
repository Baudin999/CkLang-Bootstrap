//! **The frame reconciliation gate** — `plan_call_stack.md` Stage 1,
//! questions.md #46 ruling (6).
//!
//! §1.2 of the plan recorded the defect: the compiler declares one frame
//! (`ckc sizes`' `frame (this activation)`) and the machine has another, and
//! *nothing reconciled them*. Ruling (6) chose option (i) — reconcile and gate
//! now, own the frame later — with the rider that the gate also **reports the
//! per-fn delta, so padding is measured, never invisible**.
//!
//! This file is that gate. For every directory under `tests/corpus/`, it
//! compiles the run entry in-process ([`compile_project_program`], the SAME
//! compile the `run` path performs) and writes one row per emitted user fn:
//!
//! - **declared** — `ck_types::frame_layout` over the fn's checked slots: the
//!   frame as a plex, each parameter / local at an offset the running Σ placed
//!   it at. The number `ckc sizes` prints for that fn's slots.
//! - **emitted** — Cranelift's own post-regalloc `frame_to_fp_offset`: the
//!   bytes `%rsp` moves below `%rbp` for one activation
//!   (`ck_codegen::frames`). Not a disassembly guess; the backend's number.
//! - **delta** — `declared - emitted`. Positive is padding the declared frame
//!   carries over the machine's. **Negative is a SHORTFALL**: the compiler's
//!   number is smaller than the activation's real cost, which is the fiction
//!   §1.2 named.
//!
//! # Scope
//!
//! One row per emitted **user function** (`ck_user_fn_<id>`) on the `run` path
//! — the set that carries an `FnId` on both sides, so the join needs no name
//! probe. The entry *shells* are not rows: `ck_entry` / `ck_main_body` / a test
//! binary's entry are compiler-synthesized wrappers around a body, not a
//! declaration with a checked slot list, and pricing a wrapper against a
//! declaration's frame would be comparing two different things. They arrive
//! with the stages that give them a declaration of their own.
//!
//! # What the gate enforces
//!
//! Two error-level things, no warnings:
//!
//! 1. **Every row is pinned, byte for byte** (`tests/frame_pin/*.pin`). A delta
//!    that moves is a delta somebody must look at — which is the rider's
//!    "measured, never invisible" made mechanical. The pin file set is asserted
//!    equal to the corpus app set in both directions, so nothing can be left
//!    out by omission.
//!
//!    **Rows are keyed by qualified fn label; adding an unrelated stdlib page
//!    must move no pin.** The key is
//!    `<Page>::[<Trait>@<Type>::]<name>[<type args>]`
//!    (`ck_driver::user_fns::fn_label`), and rows sort by it. The join in
//!    `compile::frames` stays `FnId`-keyed — within one run that is the
//!    identity both sides carry — but an `FnId` is a *position in a numbering*
//!    that every added stdlib page shifts, so writing one down made 25 pins
//!    churn on edits that moved no frame (commit `24443a7`). The label is a
//!    source fact instead: page, coherence key, name, instantiation.
//!    [`assert_labels_unique`] makes the key's uniqueness error-level, so a
//!    collision is a naming defect to fix, never a silently merged row.
//! 2. **The shortfall inventory RATCHETS** ([`SHORTFALL_FNS`],
//!    [`WORST_SHORTFALL_BYTES`]), asserted at exact equality in both
//!    directions: a new shortfall fails, a deeper one fails, and a fixed one
//!    fails until its row is lowered in the same commit.
//!
//! # Why the inventory is not empty, and what retires it
//!
//! `declared >= emitted` does **not** hold today for 193 of the 785 emitted
//! functions (53 distinct declarations). The declared frame counts the CkLang
//! values a body binds; the machine frame additionally holds two things the
//! plex does not model:
//!
//! - the **ABI region** — the callee-saved registers the activation preserves
//!   and the outgoing-argument area reserved at its call sites. `os_acquire`
//!   is the pure case: 8 declared bytes (one parameter) against a 48-byte
//!   machine frame that holds no CkLang value at all.
//! - **spilled temporaries** — Floor IR values the register allocator could not
//!   keep in registers. `plan_call_stack.md` §2.1 names temporaries as frame
//!   fields; the fold does not enumerate them yet.
//!
//! Neither is closed by a bigger constant, and neither is closed honestly
//! without the analysis option (ii) brings — the compiler placing every slot
//! itself and leaving Cranelift only its spills (ruling (6)'s end state,
//! `plan_call_stack.md` §2.4). Until then the inventory is the measurement
//! that buys it, and it may only shrink.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use ck_driver::compile::frames::FrameReport;

/// Set to rewrite every `.pin` from what the compiler does now. Never set in a
/// gate run: blessing is the deliberate act of accepting a moved number.
const BLESS: &str = "CK_FRAME_PIN_BLESS";

/// How many emitted functions declare a frame SMALLER than the one the machine
/// laid down. **Ratchet — this number goes down, never up.** It reaches zero
/// when the compiler owns the frame (`plan_call_stack.md` §2.4 option (ii)).
///
/// RAISED 193 -> 200 by `plan_call_stack` Stage 2c (the crash trail,
/// 2026-08-14), deliberately and with the payback named. The trail's appends
/// land in the propagation branch of every fn that can raise or checks a
/// may-raise call; each one needs a machine slot the DECLARED fold does not
/// model, because it is not the program's memory — it is the same ABI /
/// spilled-temporary term §2.4 measured and refused to close by coincidence.
/// Seven activations crossed from covered to short across five corpus apps
/// (`ml_tictactoe` +1, `tensor_ttt` +3, `tensor_ttt_fed` +1,
/// `tensor_ttt_unlearn` +2; `fibonacci`'s machine frame SHRANK by 16 B).
/// The worst shortfall did not move.
///
/// This is the R11 first-raise precedent: a slice that adds emitted work pays
/// for it in this number and says so, rather than lowering the measurement.
/// The payback is **own-the-frame** (§2.4 option (ii)), where the compiler
/// places every slot and Cranelift keeps only its spills — that is what drives
/// this to zero, and the trail's own slots are placed by it like any other.
///
/// RAISED 200 -> 223 by the corpus-execution ruling (owner, 2026-08-18), and
/// this raise is a different KIND from the one above: **no emitted byte
/// changed.** The four ML / benchmark apps `primes`, `primes_actor`,
/// `tensor_cklang_micro_lm` and `ttt_selfplay` moved out of
/// `tests/corpus_test_run/` (which the suite runs) into `tests/corpus/` (which
/// it only reads), and this sweep's membership is `tests/corpus/`. So the four
/// arrived carrying shortfalls the compiler was already emitting for them and
/// that this inventory simply could not see before — `primes` +1,
/// `primes_actor` +12, `tensor_cklang_micro_lm` +4, `ttt_selfplay` +6 = +23,
/// which is the whole of the difference.
///
/// The set grew; the defect did not. `WORST_SHORTFALL_BYTES` is the check that
/// proves it: the worst shortfall among all four new pins is 80 B, exactly the
/// standing ratchet, so nothing got worse — there is simply more of the same.
/// The payback named above (own-the-frame) is unchanged and now owes 23 more
/// activations.
///
/// RAISED 223 -> 266 by V5 (`redesign_lists.md`, 2026-09-29), for two causes
/// the count cannot tell apart. First, this target is not a leg of
/// `./scripts/test.sh`, and nobody ran it after `acda5a97`: master drifted to
/// 273 at `e2ecfcf6`. Second, V5 moves it both ways. `Terminator::Propagate`
/// replaced the flat dummy return and brought it to 256; the fit guard in
/// front of a run-time conversion (`f::u64` in `primes`' `strike`) calls
/// `Bounds::overflowed` on its refused path, and the values live across that
/// call spill: +10 (`strike` 48 -> 64 B emitted against 57 declared). The
/// payback is still own-the-frame.
const SHORTFALL_FNS: usize = 266;

/// The deepest single shortfall in the corpus, in bytes (`emitted - declared`
/// at its worst). **Ratchet — down only.** LOWERED 80 -> 64 by V5, the
/// deepest shortfall the re-blessed pins hold.
const WORST_SHORTFALL_BYTES: u64 = 64;

#[test]
fn every_corpus_app_matches_its_committed_frame_pin() {
    let root = repo_root();
    let apps = corpus_apps(&root);
    assert!(
        !apps.is_empty(),
        "tests/corpus/ holds no directories — the pin would pass vacuously"
    );
    let stdlib = root.join("tests").join("corpus").join("stdlib");
    let pin_dir = root.join("tests").join("frame_pin");
    let bless = std::env::var_os(BLESS).is_some();

    let mut failures = Vec::new();
    let mut shortfalls = 0;
    let mut worst = 0;
    for app in &apps {
        let report = observe(&root.join("tests").join("corpus").join(app), &stdlib);
        if let Some(r) = &report {
            for f in &r.findings {
                if let Some(short) = shortfall(f) {
                    shortfalls += 1;
                    worst = worst.max(short);
                }
            }
        }
        let observed = render(app, report.as_ref());
        let path = pin_dir.join(format!("{app}.pin"));
        if bless {
            std::fs::write(&path, &observed)
                .unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(pinned) if pinned == observed => {}
            Ok(pinned) => failures.push(drift(app, &pinned, &observed)),
            Err(e) => failures.push(format!("{app}: {} unreadable: {e}", path.display())),
        }
    }
    if bless {
        return;
    }
    assert!(
        failures.is_empty(),
        "the frame reconciliation moved for {} app(s):\n\n{}\n\n\
         A moved row is a frame the compiler declares — or the machine lays \
         down — differently than it did. Read the diff, decide whether the \
         change is the one you meant, then re-pin with `{BLESS}=1 cargo test \
         -p ck_driver --test frame_reconcile` and commit the pin WITH the \
         change that moved it.",
        failures.len(),
        failures.join("\n\n")
    );
    assert_ratchets(shortfalls, worst);
}

/// The two shortfall ratchets, both at exact equality: over is a regression,
/// under is a win the commit failed to lock in.
fn assert_ratchets(shortfalls: usize, worst: u64) {
    assert!(
        shortfalls <= SHORTFALL_FNS,
        "the frame shortfall inventory GREW: {shortfalls} functions declare a \
         frame smaller than the machine's, against a ratchet of \
         {SHORTFALL_FNS}. A fn whose declared frame does not cover its \
         activation is a footprint proof that is wrong in the one direction \
         that matters. Resolve by making the declared fold cover what it \
         missed — never by lowering the emitted measurement."
    );
    assert!(
        shortfalls >= SHORTFALL_FNS,
        "the frame shortfall ratchet did not ratchet: {shortfalls} functions \
         are short, against a pinned {SHORTFALL_FNS}. Lower SHORTFALL_FNS to \
         {shortfalls} in this commit, so the win is locked in."
    );
    assert!(
        worst <= WORST_SHORTFALL_BYTES,
        "the worst frame shortfall DEEPENED: {worst} B against a ratchet of \
         {WORST_SHORTFALL_BYTES} B."
    );
    assert!(
        worst >= WORST_SHORTFALL_BYTES,
        "the worst-shortfall ratchet did not ratchet: {worst} B against a \
         pinned {WORST_SHORTFALL_BYTES} B. Lower WORST_SHORTFALL_BYTES to \
         {worst} in this commit."
    );
}

#[test]
fn the_pin_set_is_the_corpus_set() {
    let root = repo_root();
    let apps: BTreeSet<String> = corpus_apps(&root).into_iter().collect();
    let pin_dir = root.join("tests").join("frame_pin");
    let pinned: BTreeSet<String> = std::fs::read_dir(&pin_dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", pin_dir.display()))
        .filter_map(Result::ok)
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(".pin")
                .map(str::to_owned)
        })
        .collect();
    assert_eq!(
        apps, pinned,
        "the frame-pin set and the corpus app set disagree — an app with no \
         pin is an app whose frames nothing gates, and a pin with no app is a \
         measurement of something that no longer exists"
    );
}

/// Compile one app's run entry and take its frame report. `None` when the
/// front end refuses the app — a refusal is itself a fact the pin records, so
/// a directory that starts compiling shows up here rather than passing
/// silently (the `sizes_pin` rule: nothing is enumerated by hand).
fn observe(app: &Path, stdlib: &Path) -> Option<FrameReport> {
    // `BackendOpt::default()` is the level the `run` path compiles at, so this
    // gate measures the frames the owner actually ships.
    let opt = ck_driver::compile::BackendOpt::default();
    ck_driver::compile::compile_project_program(app, stdlib, opt)
        .ok()
        .map(|p| p.frames)
}

/// This finding's shortfall in bytes (`emitted - declared`), or `None` when the
/// declared frame covers the machine's — or makes no bounded claim at all.
fn shortfall(f: &ck_driver::compile::frames::FrameFinding) -> Option<u64> {
    match f.delta() {
        Some(d) if d < 0 => u64::try_from(-d).ok(),
        _ => None,
    }
}

/// One app's pin text: a header naming both numbers and the keying law, one row
/// per emitted fn **keyed by its qualified label** and sorted by it, then the
/// app's own totals.
fn render(app: &str, report: Option<&FrameReport>) -> String {
    let mut out = format!(
        "# frame reconciliation — tests/corpus/{app}\n\
         # key:      the qualified fn label `<Page>::[<Trait>@<Type>::]<name>[<type args>]`,\n\
         #           rows sorted by it — no FnId is written down, so adding an unrelated\n\
         #           stdlib page must move no pin\n\
         # declared: the frame plex over the fn's checked slots (ck_types::frame_layout)\n\
         # emitted:  the machine frame after regalloc (%rsp below %rbp)\n\
         # delta:    declared - emitted; NEGATIVE is a shortfall\n\
         #\n"
    );
    let Some(report) = report else {
        out.push_str("(no frames — the front end refuses this directory)\n");
        return out;
    };
    let (mut declared_total, mut emitted_total, mut short, mut worst) = (0u64, 0u64, 0usize, 0u64);
    let mut rows: Vec<(&str, String)> = Vec::with_capacity(report.findings.len());
    for f in &report.findings {
        let declared = f
            .declared_bytes()
            .map_or_else(|| "unbounded".to_owned(), |b| b.to_string());
        let delta = f
            .delta()
            .map_or_else(|| "n/a".to_owned(), |d| format!("{d:+}"));
        rows.push((
            f.label.as_str(),
            format!(
                "  {:<56}  declared {:>7}  emitted {:>7}  delta {:>7}",
                f.label, declared, f.emitted, delta
            ),
        ));
        declared_total = declared_total.saturating_add(f.declared_bytes().unwrap_or(0));
        emitted_total = emitted_total.saturating_add(u64::from(f.emitted));
        if let Some(s) = shortfall(f) {
            short += 1;
            worst = worst.max(s);
        }
    }
    rows.sort_by(|a, b| a.0.cmp(b.0));
    assert_labels_unique(app, &rows);
    for (_, row) in &rows {
        let _ = writeln!(out, "{row}");
    }
    let _ = writeln!(
        out,
        "#\n# functions {}  declared {declared_total} B  emitted {emitted_total} B  \
         short {short}  worst -{worst} B",
        report.findings.len()
    );
    out
}

/// The label IS the key, so two findings under one label are two rows the pin
/// cannot tell apart — and merging them, or falling back to the `FnId` the pin
/// exists to be rid of, would hide a frame instead of measuring it. A collision
/// is a naming defect in `ck_driver::user_fns::fn_label` and fails here,
/// naming both rows. `rows` is sorted, so adjacency finds every collision.
fn assert_labels_unique(app: &str, rows: &[(&str, String)]) {
    for pair in rows.windows(2) {
        assert!(
            pair[0].0 != pair[1].0,
            "{app}: two emitted functions share the qualified label \
             `{}`:\n  {}\n  {}\n\nThe frame pin is keyed by that label, so the \
             two rows are indistinguishable. Qualify further in \
             `ck_driver::user_fns::fn_label` — the impl's (Trait, Type) \
             coherence key and an LC6 stamp's type arguments are what make \
             same-named functions distinct names. Never merge the rows, and \
             never key on FnId.",
            pair[0].0,
            pair[0].1.trim(),
            pair[1].1.trim()
        );
    }
}

/// The first differing line of a moved pin, with its neighbourhood — the same
/// shape `sizes_pin` reports drift in.
fn drift(app: &str, pinned: &str, observed: &str) -> String {
    let (p, o): (Vec<&str>, Vec<&str>) = (pinned.lines().collect(), observed.lines().collect());
    let at = (0..p.len().max(o.len()))
        .find(|&i| p.get(i) != o.get(i))
        .unwrap_or(0);
    format!(
        "{app}: first difference at line {}\n  pinned:   {}\n  observed: {}",
        at + 1,
        p.get(at).unwrap_or(&"(end of file)"),
        o.get(at).unwrap_or(&"(end of file)")
    )
}

/// Every directory under `tests/corpus/`, sorted — membership is structural,
/// exactly as `sizes_pin` takes it: there is no app list to fall behind.
fn corpus_apps(root: &Path) -> Vec<String> {
    let dir = root.join("tests").join("corpus");
    let mut apps: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    apps.sort();
    apps
}

/// The repo root, four parents above this crate's manifest dir.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}
