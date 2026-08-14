//! The D6 purity-tier classification, cell by cell (`super::receive_tier`).
//!
//! Each case is one actor page with one `receive` slot, desugared, and the tier
//! read back off the row the sizing path reports it on
//! (`super::super::MailboxSpec::tier`) — the same value `ckc sizes` prints, so a
//! green test here and a wrong report line cannot coexist.

use super::ReceiveTier;
use crate::desugar::{DEFAULT_TICK_INTERVAL_NS, desugar_actors};

/// Desugar `body` as the sole `receive<Msg>` of an actor holding one binding
/// `n`, with `helpers` appended, and return the classified tier.
fn tier_of(body: &str, helpers: &str) -> ReceiveTier {
    let src = format!(
        "mod Probe\n\n\
         record Msg {{}}\n\n\
         actor Probe {{\n\
         \x20 let mut n: u8 = 0::u8;\n\n\
         \x20 fn spawn() -> Unit {{}}\n\n\
         \x20 fn receive<Msg>(m: Msg){body}\n\n{helpers}\
         }}\n"
    );
    let parsed = ck_parser::parse(ck_span::FileId(0), ck_lex::lex(ck_span::FileId(0), &src));
    assert!(
        parsed.diagnostics.is_empty(),
        "{:?}\n{src}",
        parsed.diagnostics
    );
    let out = desugar_actors(&src, &parsed.tree, DEFAULT_TICK_INTERVAL_NS, &[])
        .expect("the page declares an actor");
    assert!(out.diagnostics.is_empty(), "{:?}\n{src}", out.diagnostics);
    let [mb] = out.mailboxes.as_slice() else {
        panic!("expected exactly one mailbox, got {:?}", out.mailboxes);
    };
    mb.tier
}

#[test]
fn a_with_mut_on_an_actor_binding_is_mutating() {
    assert_eq!(
        tier_of(" -> Unit {\n    n with mut (n + 1::u8);\n  }", ""),
        ReceiveTier::Mutating
    );
}

/// The write is one hop away, so the fixpoint over the helper call graph is
/// what finds it — the same closure `takes_c` runs.
#[test]
fn a_write_through_a_helper_is_mutating() {
    assert_eq!(
        tier_of(
            " -> Unit {\n    bump();\n  }",
            "  fn bump() -> Unit {\n    n with mut (n + 1::u8);\n  }\n"
        ),
        ReceiveTier::Mutating
    );
}

/// `stop()` is the TERMINAL write: `Actor::stop(c)` deregisters the instance and
/// munmaps the region the state IS. Nothing may overlap it.
#[test]
fn stop_is_mutating_even_though_it_names_no_binding() {
    assert_eq!(
        tier_of(" -> Unit {\n    stop();\n  }", ""),
        ReceiveTier::Mutating
    );
}

#[test]
fn reading_a_binding_without_writing_it_is_reading() {
    assert_eq!(
        tier_of(" -> Unit {\n    let v = n;\n  }", ""),
        ReceiveTier::Reading
    );
}

#[test]
fn a_read_through_a_helper_is_reading() {
    assert_eq!(
        tier_of(
            " -> Unit {\n    let v = seen();\n  }",
            "  fn seen() -> u8 {\n    n\n  }\n"
        ),
        ReceiveTier::Reading
    );
}

/// A send reaches the Supervisor registry through `c.sup` — an actor-scope
/// READ, not a write of this actor's state.
#[test]
fn a_self_send_is_reading() {
    assert_eq!(
        tier_of(" -> Unit {\n    self.send(Probe::Msg {});\n  }", ""),
        ReceiveTier::Reading
    );
}

#[test]
fn touching_no_actor_scope_binding_with_no_effect_row_is_pure() {
    assert_eq!(
        tier_of(
            " -> Unit {\n    let x = double(2::u8);\n  }",
            "  fn double(v: u8) -> u8 {\n    v + v\n  }\n"
        ),
        ReceiveTier::Pure
    );
}

/// A LOCAL `let mut` is not actor state, so writing one is not a state write.
/// The binding it shares a page with is untouched.
#[test]
fn a_with_mut_on_a_local_is_not_an_actor_state_write() {
    assert_eq!(
        tier_of(
            " -> Unit {\n    let mut k: u8 = 1::u8;\n    k with mut (k + 1::u8);\n  }",
            ""
        ),
        ReceiveTier::Pure
    );
}

/// The effect half of the pure test, direct: no state anywhere, but the
/// handler's OWN row is non-empty, so its output is observable and it is not
/// order-free.
#[test]
fn no_state_but_its_own_effect_row_is_not_pure() {
    assert_eq!(
        tier_of(" -> Unit effect Log {\n    Log::info(\"x\\n\");\n  }", ""),
        ReceiveTier::Reading
    );
}

/// The effect half, TRANSITIVE — and the reason it cannot read the receive's
/// own row alone. A written `effect` row names only the effects a body incurs
/// DIRECTLY; transitive effects are inferred, never restated
/// (`docs/effect-rows.md`), which is why this handler legally writes no row at
/// all while reaching one. Probed at `receive_recurs`: stripping `effect Log`
/// from the handler and its intermediate helper, leaving it only where
/// `Log::info` is called, still checks clean.
#[test]
fn no_state_but_an_effect_reached_through_a_helper_is_not_pure() {
    assert_eq!(
        tier_of(
            " -> Unit {\n    shout(\"x\\n\");\n  }",
            "  fn shout(line: String) -> Unit effect Log {\n    Log::info(line);\n  }\n"
        ),
        ReceiveTier::Reading
    );
}

/// The tier is METADATA: whatever it is, the handler is still emitted as a
/// trait method taking the receiver, because `c: T` IS the dispatch ABI.
#[test]
fn a_pure_handler_is_still_emitted_with_the_receiver() {
    let src = "mod Probe\n\nrecord Msg {}\n\nactor Probe {\n  let mut n: u8 = 0::u8;\n\n  \
               fn spawn() -> Unit {}\n\n  fn receive<Msg>(m: Msg) -> Unit {}\n}\n";
    let parsed = ck_parser::parse(ck_span::FileId(0), ck_lex::lex(ck_span::FileId(0), src));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let out = desugar_actors(src, &parsed.tree, DEFAULT_TICK_INTERVAL_NS, &[]).expect("an actor");
    assert_eq!(out.mailboxes[0].tier, ReceiveTier::Pure);
    assert!(out.src.contains("impl Receive<Probe, Msg>"));
    assert!(out.src.contains("fn receive(c: Probe, m: Msg) -> Unit"));
}
