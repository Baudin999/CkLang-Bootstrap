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
}
