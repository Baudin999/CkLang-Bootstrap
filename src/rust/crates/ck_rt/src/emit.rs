//! The floor's meta-stream emit primitive — slice F4
//! (`docs/impl/runtime/03-meta-wire.md`).
//!
//! [`emit_meta_event`] is the floor lowering of the user-level `Meta::emit`
//! (the surface lands later; F4 only provides the primitive plus the stub boot
//! emit in `entry.rs`). It serializes one event through [`crate::wire`] and
//! appends the length-prefixed record to the meta-stream file in the F3
//! bind-mount.
//!
//! **Best-effort by contract.** The meta channel is *observational* — it must
//! never crash or stall the program it observes. So emit is infallible: if the
//! path env var is unset, or the file cannot be opened/written, the event is
//! dropped silently. That is also what keeps F2's host-side codegen fixtures
//! green — they run the binary with no [`META_STREAM_ENV`] set, so the boot emit
//! no-ops and the process still exits with the program's value.

use std::ffi::OsStr;
use std::fs::OpenOptions;
use std::io::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::MetaEvent;
use crate::wire;

/// Environment variable naming the meta-stream file the floor appends to. The
/// `ck` driver sets it to `/work/meta.stream` inside the container; unset (a
/// binary run host-side) makes [`emit_meta_event`] a silent no-op.
pub const META_STREAM_ENV: &str = "CK_META_STREAM";

/// Environment variable holding a millisecond count the boot path sleeps for
/// *after* emitting, so a host streaming test can observe the event while the
/// binary is still running (slice F4's honest streaming proof). Unset — the
/// production, F2, and F3 case — means no hold.
pub const BOOT_HOLD_ENV: &str = "CK_BOOT_HOLD_MS";

/// Append one observation to the meta-stream file as a length-prefixed wire
/// record, flushing immediately for minimal host latency.
///
/// Infallible best-effort: a missing env var or an unwritable path drops the
/// event rather than failing — see the module docs.
pub fn emit_meta_event(event: &MetaEvent) {
    let Some(path) = std::env::var_os(META_STREAM_ENV) else {
        return;
    };
    // `drop` names the intent: the write is best-effort and its outcome is
    // deliberately unobserved, because the meta channel must never crash the
    // program it observes.
    drop(append_record(&path, &wire::frame(event, now_nanos())));
}

/// The floor's emit-time wall clock: nanoseconds since the Unix epoch, stamped
/// into every wire record's envelope. A single floor process reads this one
/// clock for every event, so the host can subtract two records' timestamps to
/// recover an *observed* span (an actor's lifetime) that the floor genuinely
/// measured — not a host-side `docker exec` round-trip. A clock that predates
/// the epoch or overflows `u64` degrades to `0`, matching emit's best-effort
/// stance (a missing timestamp costs an observed span, never the program).
fn now_nanos() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX)
        })
}

/// Open-append-flush one record. Opening per call keeps the floor stateless and
/// holds no file handle across the program's lifetime; F4 emits a single event,
/// so the per-call open cost is irrelevant.
fn append_record(path: &OsStr, record: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(record)?;
    file.flush()
}

/// Deliberate, env-gated boot hold (slice F4). After the boot emit, sleep for
/// [`BOOT_HOLD_ENV`] milliseconds so a host streaming test can prove it read the
/// event *while the binary was still running*. No env var, no sleep — so the
/// hold is invisible to every non-test run.
pub fn hold_for_streaming_proof() {
    let Some(raw) = std::env::var_os(BOOT_HOLD_ENV) else {
        return;
    };
    let Some(ms) = raw.to_str().and_then(|text| text.parse::<u64>().ok()) else {
        return;
    };
    std::thread::sleep(Duration::from_millis(ms));
}
