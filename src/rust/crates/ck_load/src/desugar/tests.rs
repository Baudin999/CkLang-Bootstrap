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
    assert!(out.src.contains("record Main {\n  id: ActorId,\n}"));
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

#[test]
fn counter_actor_rewrites_bindings_helpers_and_stop() {
    let src = r#"mod Counter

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
    let out = desugar(src);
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
    // The routing slice's generated runtime (plan_actor_state.md §4/§8): the
    // per-actor ring view, drain, static tag dispatch, and per-message sends.
    assert!(out.src.contains("fn ck_ring(base: usize) -> Region"));
    assert!(out.src.contains("fn ck_drain(cell: usize, id: u8)"));
    assert!(out.src.contains("0 -> ck_recv_0(c)"));
    assert!(out.src.contains("1 -> ck_recv_1(c)"));
    assert!(out.src.contains("Receive::receive(c, Inc {})"));
    assert!(out.src.contains("fn ck_send_Inc(cell: usize, target: u8)"));
    // A registered (receive-carrying) actor: register + id stamp + munmap of
    // record + ring; the dispatch decoy is release-marked to the base local.
    assert!(out.src.contains("Supervisor::register(0::usize, region)"));
    assert!(out.src.contains("c.id with mut (minted);"));
    assert!(out.src.contains("Supervisor::deregister(0::usize, c.id)"));
    assert!(!out.cells.is_empty(), "registry-cell marks recorded");
    // Every cell mark covers a call ending in `)`.
    for c in &out.cells {
        assert_eq!(&out.src[c.call.1 - 1..c.call.1], ")");
    }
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
    // enqueue primitive, cell-seated at arg 0.
    assert!(
        out.src
            .contains("Counter::ck_send_Inc(0::usize, counter.id)")
    );
    assert!(
        out.src
            .contains("Counter::ck_send_Report(0::usize, counter.id)")
    );
    assert!(!out.src.contains(".send("), "no direct send survives");
    // §3a: a receive-less root pumps the registry until it empties, draining
    // each page-spawned typed ref.
    assert!(
        out.src
            .contains("while<1024> Supervisor::live(0::usize) > 0 {")
    );
    assert!(out.src.contains("Counter::ck_drain(0::usize, counter.id);"));
    // …and is TRANSIENT: never registered, region released at start's end.
    assert!(!out.src.contains("Supervisor::register("));
    assert!(out.src.contains("Actor::ActorRef { id: 0::u8 }"));
    // The pump condition + each drain + each send carry a cell mark.
    assert!(out.cells.len() >= 5, "cells: {:?}", out.cells);
}
