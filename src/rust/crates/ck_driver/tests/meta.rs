//! F4 gating goldens for the meta-stream wire + the host-side reader.
//!
//! Two fixtures:
//!
//! - `meta_event_shape` serializes one of each current `MetaEvent` variant
//!   through the `ck_wire` codec — the executable wire specification the
//!   lowered CkLang `Meta.ck` writer is gated bit-compatible with — and
//!   asserts each round-trips, body and framed.
//!
//! - `stream_reader_decodes_incrementally` proves the host `StreamReader` is a
//!   real streaming reader: a record whose bytes arrive in two halves is not
//!   misparsed — the first poll yields nothing, the completing poll yields the
//!   event. (The pre-FS8 twin exec'd a libc binary whose `ck_rt` boot hook
//!   emitted mid-run; the emitter is lowered CkLang now, and the container
//!   streams are gated end-to-end by the freestanding event gates.)

use ck_wire::wire;
use ck_wire::{ActorId, AssertKind, DespawnReason, FailedAssert, MetaEvent};

use ck_driver::meta::StreamReader;

// -- meta_event_shape --------------------------------------------------------

/// Serialize one of each current `MetaEvent` variant (stub values) through the
/// shared wire codec and assert both the body and the framed record round-trip.
#[test]
fn meta_event_shape() {
    for event in shape_samples() {
        let body = wire::serialize(&event);
        assert_eq!(
            wire::deserialize(&body),
            Some(event.clone()),
            "body round-trip for {event:?}"
        );

        let stamp = 4_242u64;
        let framed = wire::frame(&event, stamp);
        let (record, next) = wire::read_record(&framed, 0)
            .unwrap_or_else(|| panic!("framed round-trip for {event:?}"));
        assert_eq!(record.event, event, "framed event round-trip for {event:?}");
        assert_eq!(
            record.timestamp_nanos, stamp,
            "framed timestamp round-trip for {event:?}"
        );
        assert_eq!(next, framed.len(), "record consumes the whole frame");
    }
}

fn site() -> ck_span::Span {
    ck_span::Span {
        file: ck_span::FileId(0),
        start: ck_span::BytePos(4),
        end: ck_span::BytePos(9),
    }
}

fn shape_samples() -> Vec<MetaEvent> {
    let mut samples = vec![
        MetaEvent::ActorSpawned {
            actor: ActorId(1),
            kind: "RootSupervisor".to_owned(),
            parent: None,
        },
        MetaEvent::ActorDespawned {
            actor: ActorId(1),
            reason: DespawnReason::Normal,
        },
        MetaEvent::MessageSent {
            from: ActorId(1),
            to: ActorId(2),
            type_name: "Ping".to_owned(),
        },
        MetaEvent::MessageReceived {
            by: ActorId(2),
            type_name: "Ping".to_owned(),
        },
    ];
    samples.extend(shape_samples_with_payloads());
    samples
}

fn shape_samples_with_payloads() -> Vec<MetaEvent> {
    vec![
        MetaEvent::AssertEvaluated {
            actor: ActorId(1),
            kind: AssertKind::Guard,
            predicate: "x == 1".to_owned(),
            passed: false,
            hint: Some("must hold".to_owned()),
            site: site(),
        },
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
        MetaEvent::ActorCrashed {
            actor: ActorId(1),
            error: "CrashErr::Boom".to_owned(),
            hint: "the behavior crashed on purpose".to_owned(),
            site: site(),
        },
    ]
}

// -- stream_reader_decodes_incrementally --------------------------------------

/// A half-written record decodes to nothing; the completing bytes decode to
/// exactly the framed event — the reader waits, never misparses.
#[test]
fn stream_reader_decodes_incrementally() {
    let dir = std::env::temp_dir().join(format!("ck-f4-reader-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let path = dir.join("meta.stream");
    let _ = std::fs::remove_file(&path);

    let event = MetaEvent::TestStarted {
        actor: ActorId(1),
        test_name: "greet_uses_the_name".to_owned(),
    };
    let framed = wire::frame(&event, 0);
    let split = framed.len() - 3;

    let mut reader = StreamReader::new(&path);
    assert!(reader.poll().is_empty(), "absent file yields nothing");

    std::fs::write(&path, &framed[..split]).expect("write first half");
    assert!(
        reader.poll().is_empty(),
        "a half-written record must wait, not misparse"
    );

    std::fs::write(&path, &framed).expect("complete the record");
    assert_eq!(
        reader.poll(),
        vec![event],
        "the completed record decodes to the framed event"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
