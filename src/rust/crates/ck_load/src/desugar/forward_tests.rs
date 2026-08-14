//! The PROVIDER CALL SURFACE unit tests (`super::forward`, owner ruling
//! #37(b)) — the generated forwarder's shape, its two seats, and the receiver
//! marks the call-site insertion rides on.
//!
//! Split from `tests.rs` for the R3 file-LoC cap, the `tier_tests` precedent.

use crate::desugar::{DEFAULT_TICK_INTERVAL_NS, DesugaredModule, desugar_actors};

fn desugar(src: &str) -> DesugaredModule {
    let file = ck_span::FileId(0);
    let parsed = ck_parser::parse(file, ck_lex::lex(file, src));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    desugar_actors(src, &parsed.tree, DEFAULT_TICK_INTERVAL_NS, &[])
        .expect("page declares an actor")
}

/// A provider actor whose handler reaches state, with one `receive` so it
/// registers — the shape every test here starts from.
const COUNTER: &str = "mod Counter\n\n\
     record Ping { n: Int, }\n\n\
     actor Counter provides Tally {\n  \
     let mut hits: Int = 0;\n  \
     fn spawn() -> Unit {}\n  \
     fn receive<Ping>(m: Ping) -> Unit { hits with mut (hits + m.n); }\n  \
     fn bump(n: Int) -> Int { hits with mut (hits + n); hits }\n\
     }\n";

/// THE SHAPE. The handler is still a `CounterOps` trait method — that is the
/// receiver analysis and it does not change — but it is now REACHABLE: a
/// module-scope `ck_op_bump` resolves the instance and an arg-0-shaped
/// `ck_ins_bump` re-presents the receiver in the trailing position E0730
/// requires.
#[test]
fn a_stateful_handler_gets_a_forwarder_pair() {
    let out = desugar(COUNTER);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert!(
        out.src
            .contains("fn ck_op_bump(host: usize, n: Int) -> Int {"),
        "the forwarder takes the caller's receiver plus the op's own params:\n{}",
        out.src
    );
    assert!(
        out.src
            .contains("fn ck_ins_bump(c: Counter, n: Int) -> Int {"),
        "the hop takes the receiver at arg 0:\n{}",
        out.src
    );
    assert!(
        out.src.contains("CounterOps::bump(n, c)"),
        "the hop calls the trait method with the receiver LAST (E0730):\n{}",
        out.src
    );
    // The handler itself is unchanged — this slice adds a door, it does not
    // move the room.
    assert!(out.src.contains("impl CounterOps<Counter> {"));
}

/// THE INSTANCE LOOKUP: the Supervisor cell comes from the CALLER's own record
/// (`ck_sup(host)` — `c.sup` spelled for a receiver whose type this page does
/// not know), and the id is a placeholder the driver settles. Nothing ambient,
/// nothing searched at run time.
///
/// The registry read is the LIVENESS truth and stays exactly where it was; the
/// ADDRESS is the alias below it, placement-seated to a compile-time constant
/// when the roster declares the instance (owner ruling #43) and the registry
/// base itself when it does not.
#[test]
fn the_forwarder_resolves_the_instance_through_the_callers_supervisor() {
    let out = desugar(COUNTER);
    assert!(
        out.src
            .contains("let live = Supervisor::must_base(ck_sup(host), 0::usize)"),
        "{}",
        out.src
    );
    assert!(out.src.contains("fn ck_soff() -> usize = 8::usize"));
    assert!(out.src.contains("fn ck_hdrz() -> usize = 24::usize"));
    // The may-raise `must_base` sits in a `let` initializer — LC10's shape.
    let at = out.src.find("Supervisor::must_base").expect("the lookup");
    assert!(
        out.src[..at].ends_with("let live = "),
        "the may-raise probe must be `let`-bound (LC10)"
    );
}

/// THE ADDRESS SEAT (owner ruling #43): every forwarder's `base` is a marked
/// alias, so a DECLARED instance's address settles to its field in the program
/// plex — and un-seated the text says exactly what it did before placement,
/// which is what makes the change fail-safe rather than a second lowering.
#[test]
fn every_forwarder_address_is_recorded_as_a_placement_seat() {
    let out = desugar(COUNTER);
    let row = &out.actor_provides[0];
    assert_eq!(row.placement_seats.len(), row.instance_seats.len());
    for &(lo, hi) in &row.placement_seats {
        assert_eq!(&out.src[lo..hi], "live");
        assert!(out.src[..lo].ends_with("let base = "));
    }
}

/// THE ID SEAT: every `0::usize` id placeholder this actor's forwarders wrote
/// is recorded, so the driver can settle all of them to the ONE roster
/// position the actor has (owner ruling #38).
#[test]
fn every_id_placeholder_is_recorded_as_a_seat() {
    let two_ops = COUNTER.replace(
        "fn bump(n: Int) -> Int { hits with mut (hits + n); hits }",
        "fn bump(n: Int) -> Int { hits with mut (hits + n); hits }\n  \
         fn halt() -> Unit { stop(); }",
    );
    let out = desugar(&two_ops);
    let row = &out.actor_provides[0];
    assert_eq!(row.instance_seats.len(), 2, "one per forwarder");
    for &(lo, hi) in &row.instance_seats {
        assert_eq!(&out.src[lo..hi], "0::usize");
    }
    let mut ops: Vec<(&str, &str)> = row
        .receiver_ops
        .iter()
        .map(|r| (r.op.as_str(), r.forwarder.as_str()))
        .collect();
    ops.sort_unstable();
    assert_eq!(ops, [("bump", "ck_op_bump"), ("halt", "ck_op_halt")]);
    assert!(row.registered, "this actor declares a `receive`");
}

/// THE DECOY. The receiver the forwarder hands over is a full record literal
/// the lowering NEVER evaluates: the release seat rewrites arg 0 to the `base`
/// local before any of it is lowered, so the `sup: 0::usize` it carries is
/// inert — exactly the `ck_step` → `ck_dispatch` decoy, and the reason a
/// REGION seat (which would run the field initializers over the live region
/// and wipe the state) is not used here.
#[test]
fn the_decoy_receiver_is_release_seated_to_the_resolved_base() {
    let out = desugar(COUNTER);
    let call = out
        .releases
        .iter()
        .find(|r| out.src[r.call.0..r.call.1].starts_with("ck_ins_bump("))
        .expect("the forwarder's hop is release-marked");
    let text = &out.src[call.call.0..call.call.1];
    assert!(
        text.starts_with(
            "ck_ins_bump(Counter { id: 0::usize, sup: 0::usize, tick: TickHandle(0::usize)"
        ),
        "arg 0 is the FE-clean decoy: {text}"
    );
    assert_eq!(
        &out.src[call.receiver_binder.0..call.receiver_binder.1],
        "base",
        "the seat's binder is the local the address `let` bound"
    );
    // The binder is the address `let`, not some other `base`.
    assert!(out.src[..call.receiver_binder.0].ends_with("  let "));
    // No REGION seat was written for it: a seated literal would store the
    // field defaults into the instance's live region.
    assert!(
        !out.seats
            .iter()
            .any(|s| s.literal.0 >= call.call.0 && s.literal.1 <= call.call.1),
        "the decoy must never be region-seated"
    );
}

/// A handler that reaches NO actor state is already a module-scope `fn` — the
/// provider table finds it by name and there is nothing to forward.
#[test]
fn a_stateless_handler_gets_no_forwarder() {
    let src = "mod Sink\n\nactor Sink provides Tally {\n  \
               fn spawn() -> Unit {}\n  fn value() -> Int { 42 }\n}\n";
    let out = desugar(src);
    assert!(out.src.contains("fn value() -> Int"));
    assert!(!out.src.contains("ck_op_value"), "{}", out.src);
    assert!(out.actor_provides[0].receiver_ops.is_empty());
    assert!(out.actor_provides[0].instance_seats.is_empty());
    assert!(!out.actor_provides[0].registered, "no `receive` slot");
}

/// An actor with no `provides` clause has no operations, so it gets no
/// forwarders however much state its helpers reach.
#[test]
fn a_non_provider_actor_gets_no_forwarders() {
    let src = "mod Plain\n\nactor Plain {\n  let mut n: Int = 0;\n  \
               fn spawn() -> Unit {}\n  fn bump() -> Unit { n with mut (n + 1); }\n}\n";
    let out = desugar(src);
    assert!(!out.src.contains("ck_op_"), "{}", out.src);
    assert!(out.actor_provides.is_empty());
}

/// A niladic operation forwards with no parameters at all — the empty-list
/// edge of the name extraction.
#[test]
fn a_niladic_operation_forwards() {
    let src = "mod Gate\n\nactor Gate provides Tally {\n  let mut n: Int = 0;\n  \
               fn spawn() -> Unit {}\n  fn halt() -> Unit { stop(); }\n}\n";
    let out = desugar(src);
    assert!(
        out.src.contains("fn ck_op_halt(host: usize) -> Unit {"),
        "{}",
        out.src
    );
    assert!(
        out.src.contains("fn ck_ins_halt(c: Gate) -> Unit {"),
        "{}",
        out.src
    );
    assert!(out.src.contains("GateOps::halt(c)"), "{}", out.src);
}

/// A parameter list carrying a generic type argument survives: the extraction
/// is depth-aware, so `Tuple<u8, usize>` is one parameter, not two.
#[test]
fn a_generic_parameter_forwards_by_name() {
    let src = "mod Box\n\nactor Box provides Tally {\n  let mut n: Int = 0;\n  \
               fn spawn() -> Unit {}\n  \
               fn put(k: Int, v: Tuple<u8, usize>) -> Unit { n with mut (n + k); }\n}\n";
    let out = desugar(src);
    assert!(
        out.src
            .contains("fn ck_op_put(host: usize, k: Int, v: Tuple<u8, usize>) -> Unit {"),
        "{}",
        out.src
    );
    assert!(out.src.contains("BoxOps::put(k, v, c)"), "{}", out.src);
}

/// THE RECEIVER MARKS: every body an author's own code runs inside carries
/// one, and only those do. This is what a stateful provider call is threaded
/// through (E0508 where there is none).
#[test]
fn every_authored_body_marks_its_receiver() {
    let src = "mod M\n\nrecord Ping { n: Int, }\n\n\
               actor M {\n  let mut n: Int = 0;\n  \
               fn spawn() -> Unit { n with mut (n + 1); }\n  \
               fn despawn() -> Unit { n with mut (n - 1); }\n  \
               fn receive<Ping>(m: Ping) -> Unit { n with mut (n + m.n); }\n  \
               fn tally() -> Int { n }\n}\n";
    let out = desugar(src);
    for (lo, hi) in &out.receiver_binders {
        assert_eq!(&out.src[*lo..*hi], "c");
    }
    // `spawn`, `despawn`, the `receive` slot, and the `Ops` helper — four
    // bodies the author wrote, four marks.
    assert_eq!(out.receiver_binders.len(), 4, "{}", out.src);
    // Each mark is the token immediately before its own `: M` annotation.
    for (_, hi) in &out.receiver_binders {
        assert!(
            out.src[*hi..].starts_with(": M"),
            "{}",
            &out.src[*hi..*hi + 8]
        );
    }
}

/// The whole page — forwarders included — is ordinary CkLang that parses.
#[test]
fn the_generated_page_parses() {
    let out = desugar(COUNTER);
    let file = ck_span::FileId(0);
    let re = ck_parser::parse(file, ck_lex::lex(file, &out.src));
    assert!(
        re.diagnostics.is_empty(),
        "generated page must parse: {:?}\n{}",
        re.diagnostics,
        out.src
    );
}
