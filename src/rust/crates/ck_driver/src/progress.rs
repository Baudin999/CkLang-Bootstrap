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

/// Close the run phase: the program has exited (its output already streamed
/// above), so report two distinct figures. `app` is the program's *actual*
/// execution time as the floor observed it on the meta stream (first spawn →
/// last despawn) — sub-millisecond for a trivial program — shown only when a
/// span was observed. `round_trip` is the host-side `docker exec` wall-clock:
/// the same work plus process-spawn, container-I/O, and meta-readback overhead
/// the program never incurred. Labelling them apart keeps the app figure honest
/// and still surfaces the orchestration cost.
pub fn finished(app: Option<Duration>, round_trip: Duration, binary_bytes: Option<u64>) {
    eprintln!();
    if let Some(app) = app {
        eprintln!("app execution: {}", format_duration(app));
    }
    eprintln!("container round-trip: {}", format_duration(round_trip));
    // Raw bytes, not MB: the owner wants to *see* the freestanding binary carries
    // no external floor (low KB) versus the ~2.1 MB libc-linked binaries. The
    // contrast is the point, so the count is reported for every link mode.
    if let Some(bytes) = binary_bytes {
        eprintln!("binary size: {bytes} bytes");
    }
}

/// The `--mem` arena report: print the entry actor's **calculated** per-actor
/// arena size (the FS5.0/5.1 static query) beside the **measured** runtime
/// `ArenaHighWater` the run produced, to stderr, with honest labels.
///
/// This is a **print only** (`stdlib.md` §9.4/§9.5): the run path lowers typed
/// (LC1), so an allocation sizes from its real type — but a bare-`String`
/// allocation is still honestly **unbounded** (`StringContent`) until
/// `String<N>` lands, so the report deliberately does **NOT** assert or gate on
/// the `calculated ≥ measured` reconcile invariant. When the calculated size is
/// unbounded it is printed AS unbounded (every component's region-tagged path +
/// reason), never collapsed to a fabricated number.
pub fn arena_report(calculated: &ArenaSize, measured: Option<u64>) {
    eprint!("{}", format_arena_report(calculated, measured));
}

/// Build the `--mem` report text (pure, so it is unit-testable without a run).
/// Prints the calculated bounded total + its per-region breakdown, then either
/// `(fully bounded)` or the verbatim list of unbounded components, then the
/// measured high-water, then the explicit "print only, not reconcile-gated" note.
fn format_arena_report(calculated: &ArenaSize, measured: Option<u64>) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    out.push('\n');
    let _ = write!(
        out,
        "arena (calculated): {} bytes bounded  [state {}, call_stack {}, mailbox {}]",
        calculated.bounded_bytes(),
        calculated.state_bytes,
        calculated.call_stack.bytes(),
        calculated.mailbox.bytes(),
    );
    if calculated.is_bounded() {
        out.push_str("  (fully bounded)\n");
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
            let _ = writeln!(out, "arena (measured high-water): {bytes} bytes");
        }
        None => out.push_str("arena (measured high-water): not observed on the meta stream\n"),
    }
    out.push_str(
        "(print only — NOT gated on calculated >= measured; a bare-String actor sizes unbounded \
         until String<N> lands — stdlib.md §9.4/§9.5)\n",
    );
    out
}

/// A short human label for why a component is unbounded (presentation only; the
/// classification itself is owned by `ck_types::arena_size`).
const fn reason_label(reason: UnboundedReason) -> &'static str {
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

    use ck_types::{CallStack, Mailbox, UnboundedComponent};

    fn arena(unbounded: Vec<UnboundedComponent>) -> ArenaSize {
        ArenaSize {
            state_bytes: 0,
            call_stack: CallStack {
                frame_bytes: 0,
                recursion_depth: 1,
            },
            mailbox: Mailbox {
                max_messages: 0,
                message_size: 0,
            },
            unbounded,
        }
    }

    #[test]
    fn bounded_actor_prints_calculated_and_measured_with_fully_bounded_note() {
        // The helloWorld shape: fully bounded, zero bytes, measured high-water 0.
        let report = format_arena_report(&arena(vec![]), Some(0));
        assert!(
            report.contains("arena (calculated): 0 bytes bounded"),
            "calculated line present: {report}"
        );
        assert!(report.contains("(fully bounded)"), "bounded note: {report}");
        assert!(
            report.contains("arena (measured high-water): 0 bytes"),
            "measured line present: {report}"
        );
        // A print, never a reconcile gate.
        assert!(
            report.contains("NOT gated on calculated >= measured"),
            "honesty note present: {report}"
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
            report.contains("arena (calculated): 0 bytes bounded"),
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
            report.contains("arena (measured high-water): 9 bytes"),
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
    }
}
