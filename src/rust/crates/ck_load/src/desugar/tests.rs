//! The §2a actor-desugar unit tests (`super::desugar_actors`), split out of
//! `desugar.rs` for the R3 file-LoC cap.

use super::*;

fn desugar(src: &str) -> DesugaredModule {
    let parsed = ck_parser::parse(ck_span::FileId(0), ck_lex::lex(ck_span::FileId(0), src));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    desugar_actors(src, &parsed.tree).expect("page declares an actor")
}

#[test]
fn hello_world_actor_expands_to_record_plus_impl_network() {
    let src = "mod Main\n\nactor Main {\n  fn spawn() -> Unit effect Log {\n    Log::info(\"hello, world\")\n  }\n  test {}\n}\n";
    let out = desugar(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    println!("{}", out.src);
    assert!(
        out.src
            .contains("record Main {\n  id: ActorId,\n  sup: usize,\n}")
    );
    assert!(out.src.contains("impl ActorSpawn<Main>"));
    assert!(out.src.contains("fn spawn(c: Main) -> Unit effect Log"));
    assert!(out.src.contains("impl Actor<Main>"));
    // The desugared page parses clean.
    let re = ck_parser::parse(
        ck_span::FileId(0),
        ck_lex::lex(ck_span::FileId(0), &out.src),
    );
    assert!(
        re.diagnostics.is_empty(),
        "desugared parse: {:?}\n{}",
        re.diagnostics,
        out.src
    );
}

/// The shared counter page (two receives, a stateful helper, an ambient
/// `stop`) driven by both the rewrite test and the payload-runtime test.
const COUNTER_SRC: &str = r#"mod Counter

record Inc {}
record Report {}

actor Counter {
  let mut index: u8 = 0::u8;

  fn spawn() -> Unit {}

  fn receive<Inc>(m: Inc) {
    index with mut (index + 1::u8);
  }

  fn receive<Report>(m: Report) -> Unit {
    announce(("counted to: " ++ Show::show(index::u64)) ++ "\n");
  }

  fn announce(line: String) -> Unit effect Log {
    Log::info(line);
    stop();
  }

  test {}
}
"#;

#[test]
fn counter_actor_rewrites_bindings_helpers_and_stop() {
    let out = desugar(COUNTER_SRC);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    println!("{}", out.src);
    let re = ck_parser::parse(
        ck_span::FileId(0),
        ck_lex::lex(ck_span::FileId(0), &out.src),
    );
    assert!(
        re.diagnostics.is_empty(),
        "desugared parse: {:?}\n{}",
        re.diagnostics,
        out.src
    );
    assert!(out.src.contains("index: u8 = 0::u8,"));
    assert!(out.src.contains("c.index with mut (c.index + 1::u8)"));
    assert!(out.src.contains("CounterOps::announce(("));
    assert!(out.src.contains(", c)"));
    assert!(out.src.contains("Actor::stop(c)"));
    assert!(out.src.contains("impl Receive<Counter, Inc>"));
    assert!(out.src.contains("impl Receive<Counter, Report>"));
    // A registered actor: the real body is the free fn `ck_start(sup) ->
    // ActorId` (register uses the passed `sup`, no global cell). ONE uniform
    // shape (owner topology 2026-07-24): the niladic trait `start` is the ROOT
    // doorway (`sup = 0` — nothing above), the generated `impl Spawn<T>` is
    // the one spawn law (`h.id` IS the Supervisor's address), and the killed
    // inverted topology (the registry-acquisition call birthing the parent
    // from the child) never reappears.
    assert!(out.src.contains("fn ck_start(sup: usize) -> ActorId"));
    assert!(out.src.contains("let ckid = ck_start(0::usize);"));
    assert!(out.src.contains("impl Spawn<Counter>"));
    assert!(
        out.src
            .contains("fn spawn(h: ActorRef<Supervisor::Supervisor>) -> ActorRef<Counter>")
    );
    assert!(out.src.contains("let ckid = ck_start(h.id);"));
    // The killed child-births-its-parent call never reappears (arch rule R9
    // scans the emitter source; this asserts the OUTPUT stays clean too —
    // the banned string is assembled to stay outside R9's own scan).
    let banned = format!("Supervisor::{}", "start");
    assert!(!out.src.contains(&banned));
    assert!(out.src.contains("Actor::ActorRef { id: ckid }"));
    assert!(out.src.contains("Supervisor::register(sup, region)"));
    assert!(out.src.contains("c.id with mut (minted);"));
    // stop reaches the registry base through the receiver — no cell.
    assert!(out.src.contains("Supervisor::deregister(c.sup, c.id)"));
    assert!(
        !out.src.contains("0::usize, c.id)"),
        "no cell-seated placeholder survives"
    );
    // The step's dispatch call is release-marked to the `base` binder.
    let step_rel = out
        .releases
        .iter()
        .find(|r| out.src[r.call.0..r.call.1].starts_with("ck_dispatch("))
        .expect("dispatch release mark");
    assert_eq!(
        &out.src[step_rel.receiver_binder.0..step_rel.receiver_binder.1],
        "base"
    );
}

#[test]
fn counter_actor_generates_the_payload_routing_runtime() {
    let out = desugar(COUNTER_SRC);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    // The generated runtime (§4/§8): ring view, drain, tag dispatch, sends.
    assert!(out.src.contains("fn ck_ring(base: usize) -> Region"));
    assert!(out.src.contains("fn ck_drain(cell: usize, id: ActorId)"));
    assert!(out.src.contains("0 -> ck_recv_0(c, mp)"));
    assert!(out.src.contains("1 -> ck_recv_1(c, mp)"));
    // The payload law: delivery hands the block's payload address to the
    // receive row (type-seated at `Inc`), the send fn takes the message VALUE
    // and copies it into the ring block (`ck_put`, width-seated block sizing).
    assert!(out.src.contains("Receive::receive(c, mp)"));
    assert!(
        out.src
            .contains("fn ck_send_Inc(cell: usize, target: ActorId, m: Inc)")
    );
    assert!(
        out.src
            .contains("fn ck_put(src: usize, ring: Region, tag: Int, bytes: usize)")
    );
    assert!(out.src.contains("fn ck_blk() -> Int"));
    assert!(out.src.contains("Ring::peek_addr(ck_ring(base), 0)"));
    // One type seat per send (`m` → usize) + one per receive (`mp` → M); one
    // width seat per send + one per message in `ck_blk`.
    assert_eq!(out.type_seats.len(), 4);
    assert_eq!(out.width_seats.len(), 4);
    let mp_seat = out
        .type_seats
        .iter()
        .find(|t| &out.src[t.expr.0..t.expr.1] == "mp")
        .expect("delivery type seat");
    assert_eq!(&out.src[mp_seat.type_ref.0..mp_seat.type_ref.1], "Inc");
}

#[test]
fn send_sites_rewrite_to_the_registry_route_and_a_receiveless_root_pumps() {
    let src = r"mod Main

actor Main {
  fn spawn() -> Unit {
    let counter: ActorRef<Counter::Counter> = Actor::start::<Counter::Counter>();
    counter.send(Counter::Inc {});
    counter.send(Counter::Report {});
  }
}
";
    let out = desugar(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let re = ck_parser::parse(
        ck_span::FileId(0),
        ck_lex::lex(ck_span::FileId(0), &out.src),
    );
    assert!(
        re.diagnostics.is_empty(),
        "desugared parse: {:?}\n{}",
        re.diagnostics,
        out.src
    );
    // §4 send rewrite: the handle send becomes the target module's generated
    // enqueue primitive, handed the registry base through the receiver (c.sup).
    // The payload rides the rewritten call verbatim (copy-in at enqueue).
    assert!(
        out.src
            .contains("Counter::ck_send_Inc(c.sup, counter.id, Counter::Inc {})")
    );
    assert!(
        out.src
            .contains("Counter::ck_send_Report(c.sup, counter.id, Counter::Report {})")
    );
    assert!(!out.src.contains(".send("), "no direct send survives");
    // §4/§5 child-start rewrite: routes to the target's `ck_start` free fn
    // (handed c.sup), wrapped in an `ActorRef` at this trait-method site.
    assert!(
        out.src
            .contains("{ let ckid = Counter::ck_start(c.sup); Actor::ActorRef { id: ckid } }")
    );
    assert!(
        !out.src.contains("Actor::start::<"),
        "no trait child-start survives in an actor body"
    );
    // §3a: a receive-less root pumps the registry until it empties (base c.sup).
    assert!(
        out.src
            .contains("while<1024> Supervisor::live(c.sup) > 0 {")
    );
    assert!(out.src.contains("Counter::ck_drain(c.sup, counter.id);"));
    // …and settles by topology (`ck_settle`): below a supervisor it is
    // TRANSIENT (never registered — released, id 0); started as the ROOT
    // (`sup == 0`) it persists and its id IS its region address. No register
    // call exists in the receive-less shape — the root "registers into
    // nothing" literally.
    assert!(!out.src.contains("Supervisor::register("));
    assert!(
        out.src
            .contains("fn ck_settle(sup: usize, region: usize) -> ActorId")
    );
    assert!(out.src.contains("true  -> region"));
    assert!(out.src.contains("false -> ck_release(region)"));
    assert!(out.src.contains("let ckid = ck_start(0::usize);"));
    assert!(out.src.contains("Actor::ActorRef { id: ckid }"));
    // No cell-seated registry placeholder survives (the surviving `0::usize`
    // arg-0 is the release-seated transient munmap, not a registry op).
    assert!(!out.src.contains("Supervisor::live(0::usize)"));
    assert!(!out.src.contains("ck_send_Inc(0::usize"));
    assert!(!out.src.contains("ck_drain(0::usize"));
}

/// **The binder-order gate** (owner mandate: "the binaries need to be byte
/// comparable"). [`pattern_binders`] feeds three callers that need *the* binder
/// of a pattern and take the FIRST one, splicing it into GENERATED CkLang SOURCE
/// TEXT — the actor-scope `let mut` field name, a `receive` slot's parameter
/// name, and the handle in a generated `ck_drain` pump call. Collected into a
/// `HashSet`, the "first" one was chosen by `RandomState`, so the same file
/// could compile to two different working programs — naming a different
/// variable, not merely reordering output.
///
/// `Point(a, b): Point` is the reachable shape: a `TypeAssertPattern`, which is
/// exactly what those three callers require, binding two names. (Field *puns* —
/// `Point { x, y }` — do NOT reach it: the grammar makes them bare `Ident`
/// tokens rather than `IdentPattern` nodes, which is why an obvious probe of
/// that form shows nothing.)
///
/// The loop is what makes this a gate rather than a coin flip. `HashSet::new()`
/// takes a fresh `RandomState` per construction, so 64 rebuilds in ONE process
/// sample 64 seeds; a revert to a hash container fails here with overwhelming
/// probability, where a single sample would pass half the time.
#[test]
fn a_patterns_binders_come_back_in_source_order_under_every_hasher_seed() {
    fn first_multi(src: &str, node: &SyntaxNode) -> Option<Vec<String>> {
        if node.kind == SyntaxKind::TypeAssertPattern {
            let mut found = Vec::new();
            pattern_binders(src, node, &mut found);
            if found.len() > 1 {
                return Some(found);
            }
        }
        child_nodes(node).find_map(|c| first_multi(src, c))
    }

    let src = "mod M\n\nfn f() -> Unit {\n  let Point(a, b): Point = p\n}\n";
    let parsed = ck_parser::parse(ck_span::FileId(0), ck_lex::lex(ck_span::FileId(0), src));

    for rebuild in 0..64 {
        let got = first_multi(src, &parsed.tree).expect(
            "`Point(a, b): Point` must still parse as a TypeAssertPattern binding TWO names — \
             if this is None the fixture no longer exercises the multi-binder case and the gate \
             has gone vacuous",
        );
        assert_eq!(
            got,
            vec!["a".to_owned(), "b".to_owned()],
            "rebuild {rebuild}: `pattern_binders` returned its binders out of source order. Its \
             three callers take the FIRST binder and splice it into generated source text, so a \
             hash-ordered container makes the same file compile to a different program run to \
             run. The collector must stay an order-preserving `Vec`, never a `HashSet`."
        );
    }
}
