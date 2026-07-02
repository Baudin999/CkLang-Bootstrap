//! The meta-stream wire format — slice F4 (`docs/impl/runtime/03-meta-wire.md`).
//!
//! A closed, per-variant binary codec for [`MetaEvent`](crate::MetaEvent). The
//! running program's lowered CkLang `Meta.ck` writes records bit-compatibly
//! with [`frame`] (the FS6 word-store framing law) and the host reads them
//! with [`read_record`] — the write half here is the **executable
//! specification** the round-trip tests pin the layout with, so the CkLang
//! writer and the Rust reader can never drift silently (the golden-stream
//! gates in `ck_driver/tests/` make a drift a loud failure).
//!
//! Layout (locked stance, 2026-05-28; envelope timestamp added 2026-07-01): each
//! wire record is a 4-byte little-endian body length ([`LEN_PREFIX`]), then an
//! 8-byte little-endian **emit timestamp** ([`TIMESTAMP_WIDTH`]) — nanoseconds
//! since the Unix epoch, captured by the floor at emit time — then exactly that
//! many body bytes. A body is a one-byte variant discriminant followed by the
//! variant's fields, each encoded by a fixed per-type rule (no tags-as-varint,
//! no reflection, no schema embedded in the stream — both sides know the layout
//! at compile time). Reading is read-length-then-read-bytes; a half-written
//! record decodes to `None` so a streaming reader simply waits for the rest.
//!
//! The timestamp is the first field of the deferred common envelope
//! (`wallclock`) noted on [`MetaEvent`](crate::MetaEvent); it lets the host
//! derive an *observed* span (e.g. an actor's lifetime, first `ActorSpawned` →
//! last `ActorDespawned`) from what the floor actually recorded, rather than
//! timing a host-side `docker exec` round-trip.

use ck_span::{BytePos, FileId, Span};

use crate::{ActorId, AssertKind, DespawnReason, FailedAssert, MetaEvent};

/// Width of every record's length prefix: a 4-byte little-endian body byte count.
pub const LEN_PREFIX: usize = 4;

/// Width of every record's emit-timestamp field: an 8-byte little-endian count
/// of nanoseconds since the Unix epoch, written right after the length prefix.
pub const TIMESTAMP_WIDTH: usize = 8;

/// One decoded wire record: the emit [`timestamp_nanos`](Record::timestamp_nanos)
/// carried in the envelope and the [`event`](Record::event) it framed. The host
/// reads these to observe *when* each event happened, not just *what* it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Floor emit time: nanoseconds since the Unix epoch (`0` if the floor's
    /// clock was unavailable). A single floor process stamps every record from
    /// the same clock, so deltas between two records are self-consistent.
    pub timestamp_nanos: u64,
    /// The observation this record framed.
    pub event: MetaEvent,
}

// Variant discriminants — the closed schema both sides know at compile time.
const TAG_ACTOR_SPAWNED: u8 = 0;
const TAG_ACTOR_DESPAWNED: u8 = 1;
const TAG_MESSAGE_SENT: u8 = 2;
const TAG_MESSAGE_RECEIVED: u8 = 3;
const TAG_ASSERT_EVALUATED: u8 = 4;
const TAG_TEST_STARTED: u8 = 5;
const TAG_TEST_PASSED: u8 = 6;
const TAG_TEST_FAILED: u8 = 7;
const TAG_ARENA_HIGH_WATER: u8 = 8;
const TAG_ARENA_RECLAIMED: u8 = 9;
/// Appended 2026-07-02 (LC10) — versioning by appended discriminant, exactly
/// as tags 8/9 were.
const TAG_ACTOR_CRASHED: u8 = 10;

// `DespawnReason` discriminants.
const REASON_NORMAL: u8 = 0;
const REASON_STOPPED: u8 = 1;
const REASON_CRASHED: u8 = 2;
const REASON_SUPERVISOR_KILLED: u8 = 3;
const REASON_PROGRAM_EXIT: u8 = 4;

// `AssertKind` discriminants.
const ASSERT_SOFT: u8 = 0;
const ASSERT_GUARD: u8 = 1;

// `Option<_>` presence flags.
const ABSENT: u8 = 0;
const PRESENT: u8 = 1;

/// Serialize one event into its body bytes (the variant tag + fields), without
/// the length prefix. [`frame`] wraps this with the prefix for the wire.
#[must_use]
pub fn serialize(event: &MetaEvent) -> Vec<u8> {
    let mut writer = Writer::new();
    write_event(&mut writer, event);
    writer.into_bytes()
}

/// Decode one event from a complete body (as produced by [`serialize`]).
/// Returns `None` for a truncated body or an unknown discriminant.
#[must_use]
pub fn deserialize(bytes: &[u8]) -> Option<MetaEvent> {
    read_event(&mut Reader::new(bytes))
}

/// Frame one event as a length-prefixed wire record: a 4-byte little-endian body
/// length, an 8-byte little-endian emit timestamp (nanoseconds since the Unix
/// epoch), then the serialized body. This is the exact byte sequence the floor
/// appends to the meta-stream file.
#[must_use]
pub fn frame(event: &MetaEvent, timestamp_nanos: u64) -> Vec<u8> {
    let body = serialize(event);
    let len = u32::try_from(body.len()).unwrap_or(u32::MAX);
    let mut record = Vec::with_capacity(LEN_PREFIX + TIMESTAMP_WIDTH + body.len());
    record.extend_from_slice(&len.to_le_bytes());
    record.extend_from_slice(&timestamp_nanos.to_le_bytes());
    record.extend_from_slice(&body);
    record
}

/// Parse one length-prefixed record out of `buf` starting at byte `from`.
/// Returns the decoded [`Record`] (timestamp + event) and the offset just past
/// it, or `None` if `buf` does not yet hold a complete record — the host poller
/// retries as more bytes of the file arrive.
#[must_use]
pub fn read_record(buf: &[u8], from: usize) -> Option<(Record, usize)> {
    let len_end = from.checked_add(LEN_PREFIX)?;
    let header: [u8; LEN_PREFIX] = buf.get(from..len_end)?.try_into().ok()?;
    let len = usize::try_from(u32::from_le_bytes(header)).ok()?;
    let ts_end = len_end.checked_add(TIMESTAMP_WIDTH)?;
    let ts_bytes: [u8; TIMESTAMP_WIDTH] = buf.get(len_end..ts_end)?.try_into().ok()?;
    let timestamp_nanos = u64::from_le_bytes(ts_bytes);
    let body_end = ts_end.checked_add(len)?;
    let body = buf.get(ts_end..body_end)?;
    let event = deserialize(body)?;
    Some((
        Record {
            timestamp_nanos,
            event,
        },
        body_end,
    ))
}

// -- writer ------------------------------------------------------------------

/// An append-only byte sink with the per-type field encoders. Every field rule
/// lives here exactly once, so the per-variant `write_*` functions are a flat
/// sequence of field writes with no layout decisions of their own.
struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    fn put_u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    fn put_u32(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn put_u64(&mut self, value: u64) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn put_bool(&mut self, value: bool) {
        self.put_u8(u8::from(value));
    }

    fn put_str(&mut self, value: &str) {
        self.put_u32(u32::try_from(value.len()).unwrap_or(u32::MAX));
        self.bytes.extend_from_slice(value.as_bytes());
    }

    fn put_opt_str(&mut self, value: Option<&str>) {
        match value {
            Some(text) => {
                self.put_u8(PRESENT);
                self.put_str(text);
            }
            None => self.put_u8(ABSENT),
        }
    }

    fn put_actor(&mut self, actor: ActorId) {
        self.put_u32(actor.0);
    }

    fn put_opt_actor(&mut self, actor: Option<ActorId>) {
        match actor {
            Some(id) => {
                self.put_u8(PRESENT);
                self.put_actor(id);
            }
            None => self.put_u8(ABSENT),
        }
    }

    fn put_span(&mut self, span: Span) {
        self.put_u32(span.file.0);
        self.put_u32(span.start.0);
        self.put_u32(span.end.0);
    }

    fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

// -- reader ------------------------------------------------------------------

/// A cursor over a body's bytes with the symmetric per-type field decoders.
/// Every decoder returns `None` rather than panicking on a short read, so a
/// corrupt or partial record can never crash the floor or the host.
struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(count)?;
        let slice = self.bytes.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }

    fn get_u8(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    fn get_u32(&mut self) -> Option<u32> {
        let array: [u8; LEN_PREFIX] = self.take(LEN_PREFIX)?.try_into().ok()?;
        Some(u32::from_le_bytes(array))
    }

    fn get_u64(&mut self) -> Option<u64> {
        let array: [u8; TIMESTAMP_WIDTH] = self.take(TIMESTAMP_WIDTH)?.try_into().ok()?;
        Some(u64::from_le_bytes(array))
    }

    fn get_bool(&mut self) -> Option<bool> {
        self.get_u8().map(|byte| byte != ABSENT)
    }

    fn get_str(&mut self) -> Option<String> {
        let len = usize::try_from(self.get_u32()?).ok()?;
        let slice = self.take(len)?;
        String::from_utf8(slice.to_vec()).ok()
    }

    /// Read an `Option<_>` presence flag: `true` for [`PRESENT`], `false` for
    /// [`ABSENT`], `None` for any other byte (a corrupt record). The caller then
    /// reads the payload itself, so no `Option<Option<_>>` is ever needed.
    fn get_present(&mut self) -> Option<bool> {
        match self.get_u8()? {
            PRESENT => Some(true),
            ABSENT => Some(false),
            _ => None,
        }
    }

    fn get_actor(&mut self) -> Option<ActorId> {
        self.get_u32().map(ActorId)
    }

    fn get_span(&mut self) -> Option<Span> {
        let file = FileId(self.get_u32()?);
        let start = BytePos(self.get_u32()?);
        let end = BytePos(self.get_u32()?);
        Some(Span { file, start, end })
    }
}

// -- enum tags ---------------------------------------------------------------

fn reason_tag(reason: DespawnReason) -> u8 {
    match reason {
        DespawnReason::Normal => REASON_NORMAL,
        DespawnReason::Stopped => REASON_STOPPED,
        DespawnReason::Crashed => REASON_CRASHED,
        DespawnReason::SupervisorKilled => REASON_SUPERVISOR_KILLED,
        DespawnReason::ProgramExit => REASON_PROGRAM_EXIT,
    }
}

fn reason_from_tag(tag: u8) -> Option<DespawnReason> {
    match tag {
        REASON_NORMAL => Some(DespawnReason::Normal),
        REASON_STOPPED => Some(DespawnReason::Stopped),
        REASON_CRASHED => Some(DespawnReason::Crashed),
        REASON_SUPERVISOR_KILLED => Some(DespawnReason::SupervisorKilled),
        REASON_PROGRAM_EXIT => Some(DespawnReason::ProgramExit),
        _ => None,
    }
}

fn assert_tag(kind: AssertKind) -> u8 {
    match kind {
        AssertKind::Soft => ASSERT_SOFT,
        AssertKind::Guard => ASSERT_GUARD,
    }
}

fn assert_from_tag(tag: u8) -> Option<AssertKind> {
    match tag {
        ASSERT_SOFT => Some(AssertKind::Soft),
        ASSERT_GUARD => Some(AssertKind::Guard),
        _ => None,
    }
}

// -- per-variant serialize ---------------------------------------------------

fn write_event(w: &mut Writer, event: &MetaEvent) {
    match event {
        MetaEvent::ActorSpawned {
            actor,
            kind,
            parent,
        } => {
            w.put_u8(TAG_ACTOR_SPAWNED);
            w.put_actor(*actor);
            w.put_str(kind);
            w.put_opt_actor(*parent);
        }
        MetaEvent::ActorDespawned { actor, reason } => {
            w.put_u8(TAG_ACTOR_DESPAWNED);
            w.put_actor(*actor);
            w.put_u8(reason_tag(*reason));
        }
        MetaEvent::MessageSent {
            from,
            to,
            type_name,
        } => {
            w.put_u8(TAG_MESSAGE_SENT);
            w.put_actor(*from);
            w.put_actor(*to);
            w.put_str(type_name);
        }
        MetaEvent::MessageReceived { by, type_name } => {
            w.put_u8(TAG_MESSAGE_RECEIVED);
            w.put_actor(*by);
            w.put_str(type_name);
        }
        MetaEvent::AssertEvaluated {
            actor,
            kind,
            predicate,
            passed,
            hint,
            site,
        } => {
            w.put_u8(TAG_ASSERT_EVALUATED);
            w.put_actor(*actor);
            w.put_u8(assert_tag(*kind));
            w.put_str(predicate);
            w.put_bool(*passed);
            w.put_opt_str(hint.as_deref());
            w.put_span(*site);
        }
        MetaEvent::TestStarted { actor, test_name } => {
            w.put_u8(TAG_TEST_STARTED);
            w.put_actor(*actor);
            w.put_str(test_name);
        }
        MetaEvent::TestPassed { actor, test_name } => {
            w.put_u8(TAG_TEST_PASSED);
            w.put_actor(*actor);
            w.put_str(test_name);
        }
        MetaEvent::TestFailed {
            actor,
            test_name,
            failed,
        } => {
            w.put_u8(TAG_TEST_FAILED);
            w.put_actor(*actor);
            w.put_str(test_name);
            write_failed(w, failed);
        }
        MetaEvent::ArenaHighWater { actor, bytes } => {
            w.put_u8(TAG_ARENA_HIGH_WATER);
            w.put_actor(*actor);
            w.put_u64(*bytes);
        }
        MetaEvent::ArenaReclaimed { actor } => {
            w.put_u8(TAG_ARENA_RECLAIMED);
            w.put_actor(*actor);
        }
        MetaEvent::ActorCrashed { .. } => write_actor_crashed(w, event),
    }
}

/// Serialize [`MetaEvent::ActorCrashed`] — split out of [`write_event`] so it
/// stays under the R4 per-function line cap.
fn write_actor_crashed(w: &mut Writer, event: &MetaEvent) {
    let MetaEvent::ActorCrashed {
        actor,
        error,
        hint,
        site,
    } = event
    else {
        return;
    };
    w.put_u8(TAG_ACTOR_CRASHED);
    w.put_actor(*actor);
    w.put_str(error);
    w.put_str(hint);
    w.put_span(*site);
}

fn write_failed(w: &mut Writer, failed: &[FailedAssert]) {
    w.put_u32(u32::try_from(failed.len()).unwrap_or(u32::MAX));
    for entry in failed {
        w.put_u8(assert_tag(entry.kind));
        w.put_str(&entry.predicate);
        w.put_opt_str(entry.hint.as_deref());
        w.put_span(entry.site);
    }
}

// -- per-variant deserialize -------------------------------------------------

fn read_event(r: &mut Reader) -> Option<MetaEvent> {
    match r.get_u8()? {
        TAG_ACTOR_SPAWNED => read_actor_spawned(r),
        TAG_ACTOR_DESPAWNED => read_actor_despawned(r),
        TAG_MESSAGE_SENT => read_message_sent(r),
        TAG_MESSAGE_RECEIVED => read_message_received(r),
        TAG_ASSERT_EVALUATED => read_assert_evaluated(r),
        TAG_TEST_STARTED => read_test_started(r),
        TAG_TEST_PASSED => read_test_passed(r),
        TAG_TEST_FAILED => read_test_failed(r),
        TAG_ARENA_HIGH_WATER => read_arena_high_water(r),
        TAG_ARENA_RECLAIMED => read_arena_reclaimed(r),
        TAG_ACTOR_CRASHED => read_actor_crashed(r),
        _ => None,
    }
}

fn read_actor_spawned(r: &mut Reader) -> Option<MetaEvent> {
    let actor = r.get_actor()?;
    let kind = r.get_str()?;
    let parent = if r.get_present()? {
        Some(r.get_actor()?)
    } else {
        None
    };
    Some(MetaEvent::ActorSpawned {
        actor,
        kind,
        parent,
    })
}

fn read_actor_despawned(r: &mut Reader) -> Option<MetaEvent> {
    let actor = r.get_actor()?;
    let reason = reason_from_tag(r.get_u8()?)?;
    Some(MetaEvent::ActorDespawned { actor, reason })
}

fn read_message_sent(r: &mut Reader) -> Option<MetaEvent> {
    let from = r.get_actor()?;
    let to = r.get_actor()?;
    let type_name = r.get_str()?;
    Some(MetaEvent::MessageSent {
        from,
        to,
        type_name,
    })
}

fn read_message_received(r: &mut Reader) -> Option<MetaEvent> {
    let by = r.get_actor()?;
    let type_name = r.get_str()?;
    Some(MetaEvent::MessageReceived { by, type_name })
}

fn read_assert_evaluated(r: &mut Reader) -> Option<MetaEvent> {
    let actor = r.get_actor()?;
    let kind = assert_from_tag(r.get_u8()?)?;
    let predicate = r.get_str()?;
    let passed = r.get_bool()?;
    let hint = if r.get_present()? {
        Some(r.get_str()?)
    } else {
        None
    };
    let site = r.get_span()?;
    Some(MetaEvent::AssertEvaluated {
        actor,
        kind,
        predicate,
        passed,
        hint,
        site,
    })
}

fn read_test_started(r: &mut Reader) -> Option<MetaEvent> {
    let actor = r.get_actor()?;
    let test_name = r.get_str()?;
    Some(MetaEvent::TestStarted { actor, test_name })
}

fn read_test_passed(r: &mut Reader) -> Option<MetaEvent> {
    let actor = r.get_actor()?;
    let test_name = r.get_str()?;
    Some(MetaEvent::TestPassed { actor, test_name })
}

fn read_test_failed(r: &mut Reader) -> Option<MetaEvent> {
    let actor = r.get_actor()?;
    let test_name = r.get_str()?;
    let failed = read_failed(r)?;
    Some(MetaEvent::TestFailed {
        actor,
        test_name,
        failed,
    })
}

fn read_arena_high_water(r: &mut Reader) -> Option<MetaEvent> {
    let actor = r.get_actor()?;
    let bytes = r.get_u64()?;
    Some(MetaEvent::ArenaHighWater { actor, bytes })
}

fn read_arena_reclaimed(r: &mut Reader) -> Option<MetaEvent> {
    let actor = r.get_actor()?;
    Some(MetaEvent::ArenaReclaimed { actor })
}

fn read_actor_crashed(r: &mut Reader) -> Option<MetaEvent> {
    let actor = r.get_actor()?;
    let error = r.get_str()?;
    let hint = r.get_str()?;
    let site = r.get_span()?;
    Some(MetaEvent::ActorCrashed {
        actor,
        error,
        hint,
        site,
    })
}

fn read_failed(r: &mut Reader) -> Option<Vec<FailedAssert>> {
    let count = usize::try_from(r.get_u32()?).ok()?;
    let mut failed = Vec::new();
    for _ in 0..count {
        failed.push(read_failed_entry(r)?);
    }
    Some(failed)
}

fn read_failed_entry(r: &mut Reader) -> Option<FailedAssert> {
    let kind = assert_from_tag(r.get_u8()?)?;
    let predicate = r.get_str()?;
    let hint = if r.get_present()? {
        Some(r.get_str()?)
    } else {
        None
    };
    let site = r.get_span()?;
    Some(FailedAssert {
        kind,
        predicate,
        hint,
        site,
    })
}

#[cfg(test)]
mod tests {
    use super::{deserialize, frame, read_record, serialize};
    use crate::{ActorId, AssertKind, DespawnReason, FailedAssert, MetaEvent};
    use ck_span::{BytePos, FileId, Span};

    fn site() -> Span {
        Span {
            file: FileId(7),
            start: BytePos(3),
            end: BytePos(11),
        }
    }

    fn lifecycle_samples() -> Vec<MetaEvent> {
        vec![
            MetaEvent::ActorSpawned {
                actor: ActorId(2),
                kind: "Worker".to_owned(),
                parent: Some(ActorId(0)),
            },
            MetaEvent::ActorSpawned {
                actor: ActorId(0),
                kind: "RootSupervisor".to_owned(),
                parent: None,
            },
            MetaEvent::ActorDespawned {
                actor: ActorId(2),
                reason: DespawnReason::Crashed,
            },
        ]
    }

    fn message_samples() -> Vec<MetaEvent> {
        vec![
            MetaEvent::MessageSent {
                from: ActorId(1),
                to: ActorId(2),
                type_name: "Ping".to_owned(),
            },
            MetaEvent::MessageReceived {
                by: ActorId(2),
                type_name: "Ping".to_owned(),
            },
        ]
    }

    fn assert_samples() -> Vec<MetaEvent> {
        vec![
            MetaEvent::AssertEvaluated {
                actor: ActorId(3),
                kind: AssertKind::Guard,
                predicate: "x == 1".to_owned(),
                passed: false,
                hint: Some("must hold".to_owned()),
                site: site(),
            },
            MetaEvent::AssertEvaluated {
                actor: ActorId(3),
                kind: AssertKind::Soft,
                predicate: "y".to_owned(),
                passed: true,
                hint: None,
                site: site(),
            },
        ]
    }

    fn test_samples() -> Vec<MetaEvent> {
        vec![
            MetaEvent::TestStarted {
                actor: ActorId(0),
                test_name: "main".to_owned(),
            },
            MetaEvent::TestPassed {
                actor: ActorId(0),
                test_name: "main".to_owned(),
            },
            MetaEvent::TestFailed {
                actor: ActorId(0),
                test_name: "checks".to_owned(),
                failed: vec![FailedAssert {
                    kind: AssertKind::Soft,
                    predicate: "p".to_owned(),
                    hint: None,
                    site: site(),
                }],
            },
        ]
    }

    fn arena_samples() -> Vec<MetaEvent> {
        vec![
            MetaEvent::ArenaHighWater {
                actor: ActorId(1),
                bytes: 9,
            },
            MetaEvent::ArenaReclaimed { actor: ActorId(1) },
        ]
    }

    fn crash_samples() -> Vec<MetaEvent> {
        vec![MetaEvent::ActorCrashed {
            actor: ActorId(1),
            error: "CrashErr::Boom".to_owned(),
            hint: "the behavior crashed on purpose".to_owned(),
            site: site(),
        }]
    }

    fn samples() -> Vec<MetaEvent> {
        let mut all = lifecycle_samples();
        all.extend(message_samples());
        all.extend(assert_samples());
        all.extend(test_samples());
        all.extend(arena_samples());
        all.extend(crash_samples());
        all
    }

    #[test]
    fn body_round_trips_every_variant() {
        for event in samples() {
            let bytes = serialize(&event);
            assert_eq!(deserialize(&bytes), Some(event));
        }
    }

    /// A distinct per-record emit timestamp, so the sequence test proves each
    /// record's envelope timestamp survives the round-trip independently.
    fn stamp(index: usize) -> u64 {
        1_000 + index as u64
    }

    #[test]
    fn framed_records_round_trip_in_sequence() {
        let events = samples();
        let mut stream = Vec::new();
        for (index, event) in events.iter().enumerate() {
            stream.extend(frame(event, stamp(index)));
        }
        let mut at = 0;
        let mut decoded = Vec::new();
        while let Some((record, next)) = read_record(&stream, at) {
            at = next;
            decoded.push(record);
        }
        // Both the event payload and its envelope timestamp round-trip, in order.
        let decoded_events: Vec<_> = decoded.iter().map(|r| r.event.clone()).collect();
        let decoded_stamps: Vec<_> = decoded.iter().map(|r| r.timestamp_nanos).collect();
        let expected_stamps: Vec<_> = (0..events.len()).map(stamp).collect();
        assert_eq!(decoded_events, events);
        assert_eq!(decoded_stamps, expected_stamps);
        assert_eq!(at, stream.len());
    }

    #[test]
    fn partial_record_waits_rather_than_misparses() {
        let framed = frame(
            &MetaEvent::TestStarted {
                actor: ActorId(0),
                test_name: "main".to_owned(),
            },
            stamp(0),
        );
        // One byte short of complete: the poller must yield `None`, not misread.
        assert_eq!(read_record(&framed[..framed.len() - 1], 0), None);
        // The full record then decodes cleanly once the byte arrives, carrying
        // the emit timestamp it was framed with.
        let (record, _) = read_record(&framed, 0).expect("full record decodes");
        assert_eq!(record.timestamp_nanos, stamp(0));
    }

    #[test]
    fn unknown_discriminant_is_none() {
        assert_eq!(deserialize(&[255]), None);
    }
}
