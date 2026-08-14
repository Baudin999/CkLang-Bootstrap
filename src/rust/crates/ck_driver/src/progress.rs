//! Human-facing run progress for `ck run` — presentation only.
//!
//! `ck run` is a compile-then-execute pipeline; without narration it prints
//! nothing until the program itself does, so a slow compile or container start
//! looks like a hang. This module renders the per-stage progress lines the
//! orchestration in [`crate::run`] calls at each boundary — it owns *wording and
//! formatting*, never sequencing or timing (those belong to the orchestration).
//!
//! Everything here goes to **stderr** so the program's own stdout stays a clean
//! channel for its output (a `ck run … | …` pipe sees only the program's bytes,
//! not this narration). The `0 warnings / 0 errors` summary is honest by
//! construction: a compile that raised any error returns `Err` and prints the
//! diagnostics instead of reaching this success path, and CkLang has no
//! warning severity ([no-warnings-only-errors]) — so a printed run is a clean one.

use std::path::Path;
use std::time::Duration;

use ck_types::{ArenaSize, UnboundedReason};

use crate::container::Attach;

/// Announce the compile phase, before the front-end → codegen work starts, so a
/// slow compile is visibly *compiling* rather than a silent hang.
pub fn compiling() {
    eprintln!("compiling…");
}

/// Close the compile phase: how long the compile-and-link took, where the linked
/// executable landed on the host, and the clean diagnostic summary. `elapsed`
/// spans the whole compile→link span (producing the executable), so it pairs
/// naturally with the `executable at` line.
pub fn compiled(elapsed: Duration, executable: &Path) {
    eprintln!("compiled in {}", format_duration(elapsed));
    eprintln!("executable at: {}", executable.display());
    eprintln!("0 warnings");
    eprintln!("0 errors");
    eprintln!();
}

/// Open the run phase and report the container step: whether a fresh container
/// was started or a running one reused, and how long that step took. `docker
/// run` of a cold image is the slow case this line exists to explain.
pub fn container(attach: Attach, elapsed: Duration) {
    eprintln!("running in alpine container:");
    let verb = match attach {
        Attach::Started => "starting container",
        Attach::Reused => "reusing container",
    };
    eprintln!("{verb} {}", format_duration(elapsed));
}

/// Announce the exec of `binary` inside the container, just before its own
/// output begins streaming to stdout.
pub fn running(binary: &str) {
    eprintln!("running {binary} in container");
    eprintln!();
}

/// How the `finished` report established the program's own execution time.
/// The meta stream is the ONLY source of the unqualified `app execution:` line;
/// every other variant is derived host-side and prints with the `(exec-timed)`
/// marker (or nothing at all), so the two figures can never be confused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTiming {
    /// The floor's *observed* span off the meta stream (first `ActorSpawned` →
    /// last `ActorDespawned`) — the real program runtime, printed unqualified.
    Observed(Duration),
    /// No meta span (a bare `fn main` boots no actor, so nothing stamps the
    /// meta timestamps): the figure is the app exec's wall-clock minus a
    /// measured no-op `docker exec` baseline
    /// ([`crate::container::exec_baseline`]) — an *estimate*, always printed
    /// with the `~` / `(exec-timed)` markers.
    ExecEstimate(Duration),
    /// The exec-timed estimate came out negative or under the noise floor —
    /// two back-to-back `docker exec`s jitter by around a millisecond, so such
    /// a figure would be noise dressed as data. Printed as an honest `< 1ms`.
    BelowNoise,
    /// No meta span *and* no usable baseline (the baseline exec failed): no
    /// app-execution line is printed at all — silence over a fake figure.
    Unmeasured,
}

impl AppTiming {
    /// The exec-timing noise floor: the observed jitter between two
    /// back-to-back `docker exec`s of the same container is on the order of a
    /// millisecond, so an estimate below this is indistinguishable from noise.
    const NOISE_FLOOR: Duration = Duration::from_millis(1);

    /// Derive the timing figure from what the run measured. The meta stream's
    /// observed span always wins; without one, the estimate is
    /// `round_trip − baseline`, clamped to [`Self::BelowNoise`] when negative
    /// or under [`Self::NOISE_FLOOR`].
    #[must_use]
    pub fn derive(
        observed: Option<Duration>,
        round_trip: Duration,
        baseline: Option<Duration>,
    ) -> Self {
        if let Some(app) = observed {
            return Self::Observed(app);
        }
        let Some(baseline) = baseline else {
            return Self::Unmeasured;
        };
        match round_trip.checked_sub(baseline) {
            Some(estimate) if estimate >= Self::NOISE_FLOOR => Self::ExecEstimate(estimate),
            _ => Self::BelowNoise,
        }
    }
}

/// Close the run phase: the program has exited (its output already streamed
/// above), so report two distinct figures. `app` is the program's execution
/// time — the floor's meta-stream observation when one exists, an exec-timed
/// estimate (clearly marked) when it does not ([`AppTiming`]). `round_trip` is
/// the host-side `docker exec` wall-clock: the same work plus process-spawn,
/// container-I/O, and meta-readback overhead the program never incurred.
/// Labelling them apart keeps the app figure honest and still surfaces the
/// orchestration cost.
pub fn finished(app: AppTiming, round_trip: Duration, binary_bytes: Option<u64>) {
    eprintln!();
    if let Some(line) = app_execution_line(app) {
        eprintln!("{line}");
    }
    eprintln!("container round-trip: {}", format_duration(round_trip));
    // Raw bytes, not MB: the owner wants to *see* the freestanding binary carries
    // no external floor (low KB) versus the ~2.1 MB libc-linked binaries. The
    // contrast is the point, so the count is reported for every link mode.
    if let Some(bytes) = binary_bytes {
        eprintln!("binary size: {bytes} B");
    }
}

/// The `app execution` line of the finished report, or `None` when there is no
/// honest figure to print ([`AppTiming::Unmeasured`]). The meta-observed span
/// prints UNQUALIFIED — byte-for-byte the historical line — while the exec-timed
/// variants always carry the `(exec-timed)` marker (and `~` on a number), so an
/// estimate can never masquerade as the observed span.
fn app_execution_line(app: AppTiming) -> Option<String> {
    match app {
        AppTiming::Observed(app) => Some(format!("app execution: {}", format_duration(app))),
        AppTiming::ExecEstimate(app) => Some(format!(
            "app execution (exec-timed): ~{} — round-trip minus docker-exec baseline; \
             meta-stream timing needs an actor",
            format_duration(app)
        )),
        AppTiming::BelowNoise => Some(
            "app execution (exec-timed): < 1ms (below exec-timing noise) — \
             meta-stream timing needs an actor"
                .to_owned(),
        ),
        AppTiming::Unmeasured => None,
    }
}

/// The `--mem` reconcile-invariant verdict (`docs/impl/memory-model/arenas.md`):
/// for a fully-bounded actor with an observed measurement, the compiler's
/// static `calculated` size must never under-count the runtime-measured
/// `ArenaHighWater` — that is the whole promise of "every size is calculable
/// ahead of time" (`CLAUDE.md`). [`Self::Failed`] is the ONLY verdict a caller
/// treats as a hard failure; the other three are honest non-verdicts (nothing
/// to compare, so nothing to fail on) — never silently rounded up to "held".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconcileVerdict {
    /// `calculated ≥ measured`: the invariant held.
    Held,
    /// The calculated size has an unbounded component (e.g. a bare `String`)
    /// — no single number exists to compare, so the gate does not apply.
    NotApplicableUnbounded,
    /// No `ArenaHighWater` was observed on the meta stream (a bare `fn main`
    /// boots no actor) — nothing measured to compare against.
    NotApplicableUnmeasured,
    /// `calculated < measured`: the compiler under-counted this actor's real
    /// footprint. A hard failure — never a print-only note.
    Failed { calculated: u64, measured: u64 },
}

impl ReconcileVerdict {
    /// Whether this verdict is a **gate failure** — the only case a caller
    /// should turn into a non-zero exit.
    #[must_use]
    pub const fn is_failure(self) -> bool {
        matches!(self, Self::Failed { .. })
    }
}

/// Compute the [`ReconcileVerdict`] for one `--mem` report (pure — the
/// correctness-critical half, unit-testable without a run or a container).
#[must_use]
pub fn reconcile(calculated: &ArenaSize, measured: Option<u64>) -> ReconcileVerdict {
    if !calculated.is_bounded() {
        return ReconcileVerdict::NotApplicableUnbounded;
    }
    let Some(measured) = measured else {
        return ReconcileVerdict::NotApplicableUnmeasured;
    };
    let calculated_bytes = calculated.bounded_bytes();
    if calculated_bytes >= measured {
        ReconcileVerdict::Held
    } else {
        ReconcileVerdict::Failed {
            calculated: calculated_bytes,
            measured,
        }
    }
}

/// The `--mem` arena report: print the entry actor's **calculated** per-actor
/// arena size (the FS5.0/5.1 static query) beside the **measured** runtime
/// `ArenaHighWater` the run produced, to stderr, with honest labels — then
/// **gate** on [`reconcile`]'s verdict. Returns `true` when the caller should
/// proceed (the gate held, or did not apply), `false` when it must fail the
/// run (`ReconcileVerdict::Failed`) — a check that only warns is not a check
/// (`CLAUDE.md` — quality gates).
///
/// The run path lowers typed (LC1), so a bounded allocation sizes from its
/// real type — but a bare-`String` allocation is still honestly **unbounded**
/// (`StringContent`) until `String<N>` lands, so those actors are reported
/// AS unbounded (every component's region-tagged path + reason, never a
/// fabricated number) and the gate does not apply to them
/// (`docs/stdlib.md` §9.4/§9.5).
#[must_use]
pub fn arena_report(calculated: &ArenaSize, measured: Option<u64>) -> bool {
    eprint!("{}", format_arena_report(calculated, measured));
    !reconcile(calculated, measured).is_failure()
}

/// Combine a program's own exit code with [`arena_report`]'s `--mem` gate
/// verdict: a program that exited `0` but understated its own arena footprint
/// still fails the run — `1`, never a silent `0` (`CLAUDE.md` — a check that
/// only warns is not a check). A program that already exited non-zero keeps
/// ITS code; the gate never masks the program's own failure, and never
/// invents a second one on top of it.
#[must_use]
pub const fn mem_gate_exit_code(program_exit: i32, gate_held: bool) -> i32 {
    if program_exit != 0 {
        program_exit
    } else if gate_held {
        0
    } else {
        1
    }
}

/// Build the `--mem` report text (pure, so it is unit-testable without a run).
/// Prints the calculated bounded total + its per-region breakdown, then either
/// `(fully bounded)` or the verbatim list of unbounded components, then the
/// measured high-water, then the [`reconcile`] verdict — held, not
/// applicable, or a loud `GATE FAILED` line naming both numbers.
///
/// **Every byte number carries an explicit `B`** — owner ruling 2026-08-13
/// (`questions.md` #10): "diagnostics and queries always print sizes with an
/// explicit B suffix, never a bare number", the reporting half of the §1.2
/// units law that rides ahead of `.size -> DataSize`. Before it, this report's
/// three bracketed regions were the only wholly unit-less byte numbers the
/// compiler printed; the `sizes` query next door already rendered `B`, so the
/// suffix is now uniform across both size surfaces.
fn format_arena_report(calculated: &ArenaSize, measured: Option<u64>) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    out.push('\n');
    // `call_stack` reports NOT COMPOSED, never a number — ruling #40. Nothing
    // composes an actor's call-stack region yet, and printing the `0` the empty
    // frames slice yields would claim a bound nobody computed. The same string
    // the `ckc sizes` tree prints, from the same constant.
    let _ = write!(
        out,
        "arena (calculated): {} B bounded  [state {} B, call_stack {}, mailbox {} B]",
        calculated.bounded_bytes(),
        calculated.state_bytes,
        crate::compile::NOT_COMPOSED,
        calculated.mailbox.bytes(),
    );
    if calculated.is_bounded() {
        // NOT "(fully bounded)" — one region above is NOT COMPOSED, so this
        // total is bounded over the regions that WERE composed, and saying more
        // would be the false proof ruling #40 forbids. `is_bounded()` answers
        // "no unbounded components among what was folded", which is a narrower
        // claim than the phrase it used to print.
        out.push_str("  (bounded where composed; call stack pending plan_call_stack)\n");
    } else {
        out.push('\n');
        let _ = writeln!(
            out,
            "  unbounded ({}): this actor allocates through a type with no static size — reported, never guessed:",
            calculated.unbounded.len()
        );
        for c in &calculated.unbounded {
            let path = if c.path.is_empty() {
                "<root>"
            } else {
                c.path.as_str()
            };
            let _ = writeln!(out, "    {path}  {} ({})", c.ty, reason_label(c.reason));
        }
    }
    match measured {
        Some(bytes) => {
            let _ = writeln!(out, "arena (measured high-water): {bytes} B");
        }
        None => out.push_str("arena (measured high-water): not observed on the meta stream\n"),
    }
    match reconcile(calculated, measured) {
        ReconcileVerdict::Held => {
            out.push_str("gate: calculated >= measured — held\n");
        }
        ReconcileVerdict::NotApplicableUnbounded => {
            out.push_str(
                "gate: not applicable — calculated size is unbounded (a bare-String actor \
                 sizes unbounded until String<N> lands — docs/stdlib.md §9.4/§9.5)\n",
            );
        }
        ReconcileVerdict::NotApplicableUnmeasured => {
            out.push_str("gate: not applicable — no measured high-water observed\n");
        }
        ReconcileVerdict::Failed {
            calculated,
            measured,
        } => {
            let _ = writeln!(
                out,
                "GATE FAILED: calculated {calculated} B < measured {measured} B — \
                 the compiler under-counted this actor's real footprint \
                 (docs/impl/memory-model/arenas.md — the reconcile invariant)"
            );
        }
    }
    out
}

/// A short human label for why a component is unbounded (presentation only; the
/// classification itself is owned by `ck_types::arena_size`).
pub(crate) const fn reason_label(reason: UnboundedReason) -> &'static str {
    match reason {
        UnboundedReason::StringContent => "bare String content",
        UnboundedReason::ListWithoutBound => "List<T> without a static bound",
        UnboundedReason::NamedPayloadVariant => "named-payload variant (field types not collected)",
        UnboundedReason::UnknownType => "unresolved type",
        UnboundedReason::GenericParam => "un-instantiated generic parameter",
        UnboundedReason::Opaque => "opaque value (Fn / Error existential)",
        UnboundedReason::Recursive => "recursive type without a declared depth",
        UnboundedReason::UntypedAllocation => {
            // Post-LC1 this fires only for a body the A1 pass does not check
            // (a mock op / seed / state initializer) — the run path is typed.
            "UntypedAllocation (body lowered without a computed type)"
        }
        UnboundedReason::UnlowerableBody => {
            "the body did not lower, so its allocations are unknown"
        }
        UnboundedReason::IndirectTargetUnknown => {
            "an indirect call whose targets no producer enumerated"
        }
    }
}

/// Render a duration the way a person reads a build time: sub-millisecond and
/// millisecond spans in `ms` (two figures of precision where it matters, fewer
/// once the integer part dominates), and anything past a second in `s`.
fn format_duration(d: Duration) -> String {
    let ms = d.as_secs_f64() * 1000.0;
    if ms >= 1000.0 {
        format!("{:.2}s", ms / 1000.0)
    } else if ms >= 10.0 {
        format!("{ms:.1}ms")
    } else {
        format!("{ms:.2}ms")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_pick_a_human_unit() {
        assert_eq!(format_duration(Duration::from_micros(120)), "0.12ms");
        assert_eq!(format_duration(Duration::from_micros(1_500)), "1.50ms");
        assert_eq!(format_duration(Duration::from_millis(234)), "234.0ms");
        assert_eq!(format_duration(Duration::from_millis(1_200)), "1.20s");
    }

    #[test]
    fn observed_span_always_wins_and_prints_the_unqualified_line() {
        // Even with a baseline in hand, the meta-observed span is THE figure —
        // and its line is byte-for-byte the historical one (no marker).
        let timing = AppTiming::derive(
            Some(Duration::from_micros(420)),
            Duration::from_millis(33),
            Some(Duration::from_millis(28)),
        );
        assert_eq!(timing, AppTiming::Observed(Duration::from_micros(420)));
        let line = app_execution_line(timing).expect("observed span prints");
        assert_eq!(line, "app execution: 0.42ms");
        assert!(
            !line.contains("exec-timed") && !line.contains('~'),
            "the meta-derived line carries no estimate marker: {line}"
        );
    }

    #[test]
    fn no_meta_span_derives_a_marked_estimate_from_round_trip_minus_baseline() {
        // The bare-`fn main` case: 33ms round-trip, 28ms measured exec baseline
        // ⇒ a ~5ms estimate, unmistakably marked as exec-timed.
        let timing = AppTiming::derive(
            None,
            Duration::from_millis(33),
            Some(Duration::from_millis(28)),
        );
        assert_eq!(timing, AppTiming::ExecEstimate(Duration::from_millis(5)));
        let line = app_execution_line(timing).expect("estimate prints");
        assert!(
            line.starts_with("app execution (exec-timed): ~5.00ms"),
            "estimate is marked and derived: {line}"
        );
        assert!(
            !line.contains("app execution: "),
            "the estimate line can never be read as the unqualified span: {line}"
        );
    }

    #[test]
    fn a_negative_or_sub_noise_estimate_clamps_to_an_honest_floor() {
        // Negative (baseline jitter exceeded the round-trip) …
        let negative = AppTiming::derive(
            None,
            Duration::from_millis(28),
            Some(Duration::from_millis(30)),
        );
        assert_eq!(negative, AppTiming::BelowNoise);
        // … and positive-but-under-the-noise-floor both clamp: printing 0.4ms
        // of docker-exec jitter as the program's runtime would be fake precision.
        let sub_noise = AppTiming::derive(
            None,
            Duration::from_micros(28_400),
            Some(Duration::from_millis(28)),
        );
        assert_eq!(sub_noise, AppTiming::BelowNoise);
        let line = app_execution_line(sub_noise).expect("the clamp still reports");
        assert!(
            line.starts_with("app execution (exec-timed): < 1ms (below exec-timing noise)"),
            "the clamp names its floor honestly: {line}"
        );
    }

    #[test]
    fn no_span_and_no_baseline_prints_nothing_rather_than_a_fake_figure() {
        let timing = AppTiming::derive(None, Duration::from_millis(33), None);
        assert_eq!(timing, AppTiming::Unmeasured);
        assert_eq!(app_execution_line(timing), None);
    }

    use ck_types::{CallStack, Mailbox, UnboundedComponent};

    fn arena(unbounded: Vec<UnboundedComponent>) -> ArenaSize {
        ArenaSize {
            state_bytes: 0,
            call_stack: CallStack {
                frame_bytes: 0,
                recursion_depth: 1,
            },
            mailbox: Mailbox::default(),
            unbounded,
        }
    }

    #[test]
    fn bounded_actor_prints_calculated_and_measured_with_composed_note() {
        // The helloWorld shape: bounded where composed, zero bytes, measured
        // high-water 0. The note is "(bounded where composed; …)" — never
        // "(fully bounded)" — because the call-stack region is NOT COMPOSED
        // until plan_call_stack lands (#40: a positive claim about a region
        // the analysis did not compute is a false proof in miniature).
        let report = format_arena_report(&arena(vec![]), Some(0));
        assert!(
            report.contains("arena (calculated): 0 B bounded"),
            "calculated line present: {report}"
        );
        assert!(
            report.contains("(bounded where composed; call stack pending plan_call_stack)"),
            "bounded note: {report}"
        );
        assert!(
            report.contains("arena (measured high-water): 0 B"),
            "measured line present: {report}"
        );
        // Held, not merely printed: 0 >= 0.
        assert!(
            report.contains("gate: calculated >= measured — held"),
            "the gate verdict is reported: {report}"
        );
        assert_eq!(reconcile(&arena(vec![]), Some(0)), ReconcileVerdict::Held);
        assert!(arena_report(&arena(vec![]), Some(0)), "a held gate passes");
    }

    #[test]
    fn a_deliberately_undersized_actor_fails_the_gate() {
        // T6's proof the gate is real: a fully-bounded calculated size that
        // understates what the runtime actually touched must FAIL, loudly —
        // never a print-only note (CLAUDE.md — a check that only warns is not
        // a check).
        let undersized = arena(vec![]); // calculated: 0 B bounded
        let measured = Some(104); // e.g. `counter`'s real 104-byte ring
        assert_eq!(
            reconcile(&undersized, measured),
            ReconcileVerdict::Failed {
                calculated: 0,
                measured: 104,
            }
        );
        assert!(
            reconcile(&undersized, measured).is_failure(),
            "0 < 104 is a gate failure"
        );
        assert!(
            !arena_report(&undersized, measured),
            "arena_report returns false on a gate failure"
        );
        let report = format_arena_report(&undersized, measured);
        assert!(
            report.contains("GATE FAILED: calculated 0 B < measured 104 B"),
            "the failure names both numbers: {report}"
        );
    }

    #[test]
    fn unbounded_actor_prints_the_component_path_and_reason_never_a_number() {
        // The post-LC1 greeter shape: the typed run path sizes the `greet`
        // concat's bounded 16-byte `String` handle exactly, PLUS an honest
        // unbounded `StringContent` component region-tagged under `stack`. The
        // report must surface it AS unbounded — its path and its type-derived
        // reason — never collapse it to a fabricated size (the locked honesty
        // rule). No `UntypedAllocation` appears: the allocation HAS a type now.
        let report = format_arena_report(
            &arena(vec![UnboundedComponent {
                path: "stack.call.1".to_owned(),
                ty: "String".to_owned(),
                reason: UnboundedReason::StringContent,
            }]),
            Some(9),
        );
        assert!(
            report.contains("arena (calculated): 0 B bounded"),
            "still reports the bounded part honestly: {report}"
        );
        assert!(
            report.contains("stack.call.1"),
            "the unbounded component's region-tagged path is listed: {report}"
        );
        assert!(
            report.contains("bare String content"),
            "the honest type-derived unbounded reason is named: {report}"
        );
        assert!(
            !report.contains("UntypedAllocation"),
            "a typed allocation never reports UntypedAllocation: {report}"
        );
        assert!(
            !report.contains("(fully bounded)"),
            "an unbounded actor is not labelled fully bounded: {report}"
        );
        assert!(
            report.contains("arena (measured high-water): 9 B"),
            "measured figure surfaced beside the calculated one: {report}"
        );
    }

    #[test]
    fn an_untyped_allocation_still_reports_its_reason_honestly() {
        // The remaining LC1 sliver: a mock op / seed / state-initializer body
        // is unchecked by the A1 pass, so its allocation carries no computed
        // type — the renderer must keep naming that honestly, never a number.
        let report = format_arena_report(
            &arena(vec![UnboundedComponent {
                path: "stack.call.1.concat".to_owned(),
                ty: "String".to_owned(),
                reason: UnboundedReason::UntypedAllocation,
            }]),
            None,
        );
        assert!(
            report.contains("UntypedAllocation (body lowered without a computed type)"),
            "the untyped-sliver reason is surfaced verbatim: {report}"
        );
    }

    #[test]
    fn a_missing_high_water_is_reported_honestly_not_as_zero() {
        let report = format_arena_report(&arena(vec![]), None);
        assert!(
            report.contains("arena (measured high-water): not observed"),
            "no ArenaHighWater record ⇒ honest 'not observed', not a faked 0: {report}"
        );
        // Nothing measured ⇒ nothing to gate — not a failure.
        assert_eq!(
            reconcile(&arena(vec![]), None),
            ReconcileVerdict::NotApplicableUnmeasured
        );
        assert!(arena_report(&arena(vec![]), None));
    }

    #[test]
    fn an_unbounded_calculated_size_is_not_gated() {
        // No single number exists to compare — the gate is honestly N/A, never
        // a failure and never a fabricated "held".
        let unbounded = arena(vec![UnboundedComponent {
            path: "state.0".to_owned(),
            ty: "String".to_owned(),
            reason: UnboundedReason::StringContent,
        }]);
        assert_eq!(
            reconcile(&unbounded, Some(9_999)),
            ReconcileVerdict::NotApplicableUnbounded
        );
        assert!(arena_report(&unbounded, Some(9_999)));
    }

    #[test]
    fn a_held_gate_keeps_a_clean_exit() {
        assert_eq!(mem_gate_exit_code(0, true), 0);
    }

    #[test]
    fn a_failed_gate_turns_a_clean_exit_into_a_failure() {
        assert_eq!(mem_gate_exit_code(0, false), 1);
    }

    #[test]
    fn the_programs_own_failure_always_wins() {
        // The gate never masks a real program failure, and never invents a
        // second failure code on top of one that already exists.
        assert_eq!(mem_gate_exit_code(7, false), 7);
        assert_eq!(mem_gate_exit_code(7, true), 7);
    }
}
