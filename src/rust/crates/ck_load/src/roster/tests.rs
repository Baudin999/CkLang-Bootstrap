//! Unit gates for the roster's closure-wide obligations.
//!
//! The spawn-surface scan is tested against real parsed text (never a hand-built
//! tree), because what it must recognize is what the author WRITES.

use ck_lex::lex;
use ck_parser::parse;
use ck_span::FileId;

use super::{SPAWN_SURFACES, collect_spawn_sites};

fn sites(src: &str) -> Vec<(String, &'static str)> {
    let tree = parse(FileId(0), lex(FileId(0), src)).tree;
    collect_spawn_sites(src, &tree)
        .into_iter()
        .map(|s| (s.target, s.surface))
        .collect()
}

/// Both dynamic surfaces are seen, and the pin is the actor path.
#[test]
fn both_spawn_surfaces_are_collected() {
    let src = "mod M\n\nfn main() -> Unit {\n  \
               let s: ActorRef<Sup::Sup> = Actor::start::<Sup::Sup>();\n  \
               Spawn::spawn::<Main::Main>(s);\n}\n";
    assert_eq!(
        sites(src),
        vec![
            ("Sup::Sup".to_owned(), "Actor::start"),
            ("Main::Main".to_owned(), "Spawn::spawn"),
        ]
    );
}

/// The scan reaches a spawn nested inside an actor's `receive` body — the
/// position the deleted page-local scan could not see (`actor_grandchild`), and
/// the reason this runs on the WRITTEN tree at ingest.
#[test]
fn a_spawn_inside_a_receive_body_is_collected() {
    let src = "mod Child\n\nrecord Go {}\n\nactor Child {\n  \
               fn receive<Go>(m: Go) -> Unit {\n    \
               let g: ActorRef<Grand::Grand> = Actor::start::<Grand::Grand>();\n  }\n}\n";
    assert_eq!(
        sites(src),
        vec![("Grand::Grand".to_owned(), "Actor::start")]
    );
}

/// The DECLARED start is not a spawn. `Mod::ck_start_at` is handed a placed
/// field; only the two pinned surfaces ACQUIRE — and an ordinary call that
/// merely mentions an actor type is not one either.
#[test]
fn a_non_spawn_call_is_not_a_site() {
    let src = "mod M\n\nfn main() -> Unit {\n  \
               Worker::ck_start_at(0::usize, 0::usize);\n  \
               Meta::spawned(1, 0);\n  \
               List::empty::<Worker::Worker>();\n}\n";
    assert!(sites(src).is_empty());
}

/// A pin written with spaces is the same path a roster line spells — the two
/// are compared as strings, so the normalization has to happen at the source.
#[test]
fn a_spaced_pin_normalizes_to_the_roster_spelling() {
    let src = "mod M\n\nfn main() -> Unit {\n  Spawn::spawn::< Main :: Main >(s);\n}\n";
    assert_eq!(sites(src), vec![("Main::Main".to_owned(), "Spawn::spawn")]);
}

/// The surface set is closed at two, and each is a written call — the guard
/// against a third being added without the ruling that admits it.
#[test]
fn the_spawn_surface_set_is_the_two_written_calls() {
    assert_eq!(SPAWN_SURFACES, ["Actor::start", "Spawn::spawn"]);
}
