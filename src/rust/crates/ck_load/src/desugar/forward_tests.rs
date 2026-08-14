//! The PROVIDER CALL SURFACE unit tests (`super::forward`, owner ruling
//! #37(b)) — the generated forwarder's shape, its two seats, the receiver
//! marks the call-site insertion rides on, and the parameter-name extraction
//! the forwarder passes on by name.
//!
//! Split from `tests.rs` for the R3 file-LoC cap, the `tier_tests` precedent.

use crate::desugar::{
    DEFAULT_TICK_INTERVAL_NS, DesugaredModule, child_nodes, desugar_actors, fn_parts,
};

fn desugar(src: &str) -> DesugaredModule {
    let file = ck_span::FileId(0);
    let parsed = ck_parser::parse(file, ck_lex::lex(file, src));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    desugar_actors(src, &parsed.tree, DEFAULT_TICK_INTERVAL_NS, &[])
        .expect("page declares an actor")
}

// -- The parameter-name extraction -------------------------------------------
//
// These pins came from a second, hand-rolled parameter parser
// (`desugar/params.rs` — a bracket-depth splitter over the raw `params_text`).
// The inputs are kept; the answer comes off the `Param` nodes `ck_parser` had
// already produced, so what WERE the splitter's named unknowns — the comma
// inside `Tuple<u8, usize>`, the colon inside `(| a: u8, b: usize |)` — are
// not decisions this code makes at all.

/// One page holding `decl`, parsed.
fn page(decl: &str) -> (String, ck_parser::ParseOutput) {
    let src = format!("mod P\n\n{decl}\n");
    let file = ck_span::FileId(0);
    let parsed = ck_parser::parse(file, ck_lex::lex(file, &src));
    (src, parsed)
}

/// The names `fn_parts` reads out of one written `fn`, space-joined.
fn param_names(decl: &str) -> String {
    let (src, parsed) = page(decl);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let node = child_nodes(&parsed.tree)
        .find(|n| n.kind == ck_lex::SyntaxKind::FnDecl)
        .expect("the page declares a fn");
    fn_parts(&src, node)
        .expect("a named fn")
        .param_names
        .join(" ")
}

/// ONE `Param` NODE IS ONE NAME — through a generic argument's own commas, a
/// named tuple's own colons, nested generics, spacing, and the empty list.
#[test]
fn a_param_node_is_a_name() {
    for (decl, names) in [
        ("fn f() -> Unit {}", ""),
        ("fn f(n: Int) -> Unit {}", "n"),
        ("fn f(a: Int, b: String<8>) -> Unit {}", "a b"),
        (
            "fn f(n: Int, m: Tuple<u8, usize>, z: List<Int, 4>) -> Unit {}",
            "n m z",
        ),
        ("fn f(x: List<Tuple<Int, Int>, 4>) -> Unit {}", "x"),
        ("fn f(p: (| a: u8, b: usize |), q: Int) -> Unit {}", "p q"),
        ("fn f(  a : Int ,  b : Int  ) -> Unit {}", "a b"),
        // A trailing comma CLOSES its slot (`ck_parser::parse_param` consumes
        // it), so it opens no nameless second one — the splitter's reading.
        ("fn f(n: Int,) -> Unit {}", "n"),
        ("fn f(a: Int, b: Int,) -> Unit {}", "a b"),
    ] {
        assert_eq!(param_names(decl), names, "`{decl}`");
    }
}

/// THE REFUSAL MOVED, it did not vanish. Every list the deleted splitter
/// answered `None` for is a list `ck_parser` REFUSES — and the desugar runs
/// only over a cleanly parsed page (`loader.rs`), so no malformed parameter
/// list ever reaches the extraction to be guessed at. Each row is the
/// diagnostic the AUTHOR reads instead.
#[test]
fn a_list_the_extraction_could_not_read_is_a_parse_error_first() {
    for (decl, code) in [
        // No type — manifest typing is the grammar, not a desugar convention.
        ("fn f(n) -> Unit {}", "E0032"),
        ("fn f(a: Int, b) -> Unit {}", "E0032"),
        // An unbalanced type-argument list.
        ("fn f(n: Tuple<u8, usize) -> Unit {}", "E0020"),
        // A binder that is not one plain name.
        ("fn f({ a, b }: Pair) -> Unit {}", "E0031"),
        ("fn f(: Int) -> Unit {}", "E0031"),
    ] {
        let d = page(decl).1.diagnostics;
        assert_eq!(d.first().map(|d| d.code), Some(code), "`{decl}` -> {d:?}");
    }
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
        out.src.contains("fn ck_op_bump(n: Int) -> Int {"),
        "the forwarder takes the operation's OWN params and nothing else (#47):\n{}",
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

/// THE INSTANCE LOOKUP, with NO caller context (owner ruling #47): both words
/// `must_base` takes are placeholders the driver settles — the cell to the root
/// Supervisor's field in the program plex, the id to the actor's roster
/// position. The page reads nothing off a frame, so the `ck_sup` header reader
/// and its two offset fns are gone with the `host` parameter.
///
/// The registry read is the LIVENESS truth and stays exactly where it was; the
/// ADDRESS is the alias below it, placement-seated to a compile-time constant
/// (owner ruling #43).
#[test]
fn the_forwarder_resolves_the_instance_from_two_placeholders() {
    let out = desugar(COUNTER);
    assert!(
        out.src
            .contains("let live = Supervisor::must_base(0::usize, 0::usize)"),
        "{}",
        out.src
    );
    assert!(
        !out.src.contains("ck_sup("),
        "no caller cell is read:\n{}",
        out.src
    );
    assert!(
        !out.src.contains("ck_soff"),
        "no header offsets survive:\n{}",
        out.src
    );
    assert!(
        !out.src.contains("ck_hdrz"),
        "no header offsets survive:\n{}",
        out.src
    );
    // The may-raise `must_base` sits in a `let` initializer — LC10's shape.
    let at = out.src.find("Supervisor::must_base").expect("the lookup");
    assert!(
        out.src[..at].ends_with("let live = "),
        "the may-raise probe must be `let`-bound (LC10)"
    );
}

/// THE SUP SEAT (owner ruling #47): every forwarder's `must_base` CELL is a
/// recorded placement placeholder, one per forwarder, so the driver settles all
/// of them to the ROOT's field — the same fold, one level up.
#[test]
fn every_forwarder_cell_is_recorded_as_a_sup_seat() {
    let out = desugar(COUNTER);
    let row = &out.actor_provides[0];
    assert_eq!(row.sup_seats.len(), row.instance_seats.len());
    for &(lo, hi) in &row.sup_seats {
        assert_eq!(&out.src[lo..hi], "0::usize");
        assert!(out.src[..lo].ends_with("Supervisor::must_base("));
    }
}

/// THE ADDRESS SEAT (owner ruling #43): every forwarder's `base` is a marked
/// alias, so a DECLARED instance's address settles to its field in the program
/// plex.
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
    assert!(out.src.contains("fn ck_op_halt() -> Unit {"), "{}", out.src);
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
            .contains("fn ck_op_put(k: Int, v: Tuple<u8, usize>) -> Unit {"),
        "{}",
        out.src
    );
    assert!(out.src.contains("BoxOps::put(k, v, c)"), "{}", out.src);
}

/// THE ONE BEHAVIOUR THAT MOVED. A trailing comma is grammar, but the deleted
/// splitter read past it as a second, nameless parameter and refused the whole
/// list, so the handler silently lost its forwarder. One slot is one name now,
/// and the pair emits correctly.
///
/// The PAGE still does not parse for this shape, for a reason that is not
/// here: the verbatim splice `join_trailing_receiver("c: T", "n: Int,")`
/// writes `n: Int,, c: T` onto the `Ops` method and its trait header — a
/// pre-existing defect of the splicing path (probed on the pre-slice `ckc`),
/// untouched by this slice. So this asserts only the text this module emits,
/// and needs no revisiting when that splice is fixed.
#[test]
fn a_trailing_comma_handler_forwards() {
    let out = desugar(&COUNTER.replace("fn bump(n: Int)", "fn bump(n: Int,)"));
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert!(
        out.src.contains("fn ck_op_bump(n: Int,) -> Int {"),
        "{}",
        out.src
    );
    assert!(
        out.src
            .contains("fn ck_ins_bump(c: Counter, n: Int,) -> Int {"),
        "{}",
        out.src
    );
    assert!(out.src.contains("CounterOps::bump(n, c)"), "{}", out.src);
}

/// THE RECEIVER PARAMETER: every body an author's own code runs inside takes
/// one, and only those do — the `c` the §2a rewrite reads state through.
#[test]
fn every_authored_body_takes_its_receiver() {
    let src = "mod M\n\nrecord Ping { n: Int, }\n\n\
               actor M {\n  let mut n: Int = 0;\n  \
               fn spawn() -> Unit { n with mut (n + 1); }\n  \
               fn despawn() -> Unit { n with mut (n - 1); }\n  \
               fn receive<Ping>(m: Ping) -> Unit { n with mut (n + m.n); }\n  \
               fn tally() -> Int { n }\n}\n";
    let out = desugar(src);
    // `spawn`, `despawn`, the `receive` slot, and the `Ops` helper — the four
    // bodies the author wrote, each handed its own receiver.
    for sig in [
        "fn spawn(c: M)",
        "fn ck_despawn(c: M)",
        "fn tally(c: M)",
        "fn receive(c: M, m: Ping)",
    ] {
        assert!(out.src.contains(sig), "missing `{sig}`:\n{}", out.src);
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
