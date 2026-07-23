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
}
