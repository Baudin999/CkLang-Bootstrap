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
    // The generated runtime (§4/§8, T9/T11): ONE MAILBOX PER RECEIVE, each
    // with its own view and its own slot width, the drain, the tag dispatch
    // and the sends.
    assert!(out.src.contains("fn ck_mb_0(base: usize) -> Region"));
    assert!(out.src.contains("fn ck_mb_1(base: usize) -> Region"));
    assert!(out.src.contains("fn ck_drain(cell: usize, id: ActorId)"));
    assert!(out.src.contains("0 -> ck_recv_0(c, mp)"));
    assert!(out.src.contains("1 -> ck_recv_1(c, mp)"));
    // Mailbox 1 sits behind mailbox 0 in the SAME region — one mmap, one
    // munmap, the split costing no extra syscall.
    assert!(out.src.contains("let ahead = ck_mbb_0();"));
    assert!(
        out.src
            .contains("fn ck_mbbytes() -> Int {\n  (ck_mbb_0() + ck_mbb_1())\n}")
    );
    // The payload law: delivery hands the slot's payload address to the
    // receive row (type-seated at `Inc`), the send fn takes the message VALUE
    // and copies it into a claimed slot (`ck_put`, width-seated slot sizing).
    assert!(out.src.contains("Receive::receive(c, mp)"));
    assert!(
        out.src
            .contains("fn ck_send_Inc(cell: usize, target: ActorId, m: Inc)")
    );
    assert!(
        out.src
            .contains("fn ck_put(src: usize, mb: Region, slot: Int, stamp: Int, bytes: usize)")
    );
    assert!(out.src.contains("fn ck_blk_0() -> Int"));
    assert!(out.src.contains("fn ck_blk_1() -> Int"));
    // Selection is by ARRIVAL STAMP across the mailboxes, not by ring order.
    assert!(out.src.contains("let stamp = ck_low(base);"));
    assert!(out.src.contains("let tag = ck_tag(base, stamp);"));
    // Each mailbox reports its own depth to the sizing path, from the same
    // number the emitted text was written with.
    let shape: Vec<(&str, u64)> = out
        .mailboxes
        .iter()
        .map(|m| (m.message.as_str(), m.concurrency))
        .collect();
    assert_eq!(shape, [("Inc", 4), ("Report", 4)]);
    // One type seat per send (`m` → usize) + one per receive (`mp` → M); one
    // width seat per send + one per mailbox in `ck_blk_i`.
    assert_eq!(out.type_seats.len(), 4);
    assert_eq!(out.width_seats.len(), 4);
    let mp_seat = out
        .type_seats
        .iter()
        .find(|t| &out.src[t.expr.0..t.expr.1] == "mp")
        .expect("delivery type seat");
    assert_eq!(&out.src[mp_seat.type_ref.0..mp_seat.type_ref.1], "Inc");
}

/// Every `Σ over receive fns` the desugar writes is an EXPLICITLY
/// PARENTHESISED left fold — `((a + b) + c)`, never `a + b + c`.
///
/// CkLang refuses unparenthesised same-precedence chaining (E0146, "no
/// associativity is universal"), so a bare `join(" + ")` capped an actor at TWO
/// receive fns: the third made the compiler reject source it had generated
/// itself. Three sums are folded, and they trip at DIFFERENT arities — the
/// per-mailbox `ahead` offset sums `0..i` terms and so needs a FOURTH receive
/// to reach three of them, while `ck_mbbytes` and `ck_filled` sum the whole
/// receive set and trip at the third. Four receives is therefore the smallest
/// source that pins all three at once.
#[test]
fn every_generated_sum_is_a_parenthesised_left_fold() {
    let src = r"mod Sink

record A {}
record B {}
record C {}
record D {}

actor Sink {
  fn spawn() -> Unit {}
  fn receive<A>(m: A) -> Unit {}
  fn receive<B>(m: B) -> Unit {}
  fn receive<C>(m: C) -> Unit {}
  fn receive<D>(m: D) -> Unit {}
}
";
    let out = desugar(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    // Site 1 — the per-mailbox `ahead` offset, one fold per mailbox after the
    // first: one term stands alone, two and three nest.
    assert!(out.src.contains("let ahead = ck_mbb_0();"));
    assert!(out.src.contains("let ahead = (ck_mbb_0() + ck_mbb_1());"));
    assert!(
        out.src
            .contains("let ahead = ((ck_mbb_0() + ck_mbb_1()) + ck_mbb_2());")
    );
    // Site 2 — the actor's whole mailbox area (what `ck_start` reserves and
    // `Actor::stop` frees).
    assert!(out.src.contains(
        "fn ck_mbbytes() -> Int {\n  (((ck_mbb_0() + ck_mbb_1()) + ck_mbb_2()) + ck_mbb_3())\n}"
    ));
    // Site 3 — the drain's pending count across the split mailboxes.
    assert!(out.src.contains(
        "fn ck_filled(base: usize) -> Int {\n  (((Slots::filled(ck_mb_0(base)) + \
         Slots::filled(ck_mb_1(base))) + Slots::filled(ck_mb_2(base))) + \
         Slots::filled(ck_mb_3(base)))\n}"
    ));
    // Nothing anywhere in the generated page chains two `+` without a paren
    // between them: that shape IS the defect, so it is checked as an absence
    // and not only at the three known sites.
    for line in out.src.lines() {
        assert!(
            line.matches(" + ").count() <= 1 || line.contains(") + "),
            "generated line chains `+` without parentheses (E0146): {line}"
        );
    }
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
/// comparable"). [`pattern_binders`] once fed three callers that took the FIRST
/// binder and spliced it into GENERATED CkLang SOURCE TEXT — the actor-scope
/// `let mut` field name, a `receive` slot's parameter name, and the handle in a
/// generated `ck_drain` pump call. Collected into a `HashSet`, that "first" one
/// was chosen by `RandomState`, so the same file could compile to two different
/// working programs — naming a different variable, not merely reordering output.
///
/// **Those three callers are gone**: taking the first of several was
/// deterministic but still wrong, so they now ask `sole_binder` for the pattern's
/// own binder and raise E0312 when there is not exactly one (see the E0312 tests
/// below). Byte comparability no longer *rests* on this ordering — nothing picks
/// one name out of several anywhere.
///
/// The gate stays regardless. It is cheap, and it keeps the container from
/// silently re-acquiring the hazard before the next caller that needs a
/// deterministic sequence arrives. `Point(a, b): Point` remains the reachable
/// multi-binder shape: a `TypeAssertPattern` binding two names. (Field *puns* —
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

// ---------------------------------------------------------------------------
// E0312 — a destructuring pattern where the desugar consumes ONE name
// ---------------------------------------------------------------------------

/// The E0312 codes a source page raises, in order.
fn codes(src: &str) -> Vec<&'static str> {
    desugar(src).diagnostics.iter().map(|d| d.code).collect()
}

/// The three directions a binding pattern can fail the "exactly one written
/// name" law, as CkLang source fragments — each spliced into a site fixture by
/// the tests below. The one-binder-but-nested row is why the check is structural
/// (`sole_binder`) rather than a count: `pattern_binders` returns `["a"]` for it,
/// so a `len() != 1` test would wave it through into the same broken splice.
const BAD_PATTERNS: [(&str, &str); 3] = [
    ("two binders", "Point(a, b)"),
    ("one binder, but the pattern is not it", "Point(a)"),
    ("no binders (field puns are bare idents)", "Point { x, y }"),
];

/// **Site 1** — the actor-scope `let mut`, whose binder becomes a FIELD of the
/// desugared state record.
///
/// Before E0312 the whole pattern text was spliced into the generated `record`,
/// so `Point(a, b): Point` surfaced as 21 parse errors (E0018/E0019/E0017) whose
/// carets pointed into generated source the author never wrote — and the
/// zero-binder pun `Point { x, y }: Point` was worse: `collect_bindings` simply
/// `continue`d, so the actor's ENTIRE state field vanished and the page checked
/// **clean**. Both probed on the pre-change binary.
#[test]
fn an_actor_scope_let_mut_needs_a_plain_binder_e0312() {
    for (why, pattern) in BAD_PATTERNS {
        let src = format!(
            "mod M\n\nactor M {{\n  let mut {pattern}: Point = p;\n  fn spawn() -> Unit {{}}\n}}\n"
        );
        assert_eq!(
            codes(&src),
            ["E0312"],
            "`let mut {pattern}: Point` ({why}) must raise exactly one E0312"
        );
    }
    // The legal form stays silent, and still becomes the record's field.
    let ok = "mod M\n\nactor M {\n  let mut p: Point = q;\n  fn spawn() -> Unit {}\n}\n";
    assert!(codes(ok).is_empty(), "the plain binder must not diagnose");
    assert!(desugar(ok).src.contains("p: Point = q,"));
}

/// **Site 2** — the `receive` slot's message binder, which becomes the generated
/// `fn receive` PARAMETER. The spliced pattern used to yield ~20 parse errors on
/// generated source; the slot now survives with the fresh-`m` fallback so ONE
/// diagnostic is all the author sees.
#[test]
fn a_receive_slot_binder_needs_a_plain_binder_e0312() {
    for (why, pattern) in BAD_PATTERNS {
        let src = format!(
            "mod M\n\nrecord Inc {{}}\n\nactor M {{\n  fn spawn() -> Unit {{}}\n  fn receive<Inc>({pattern}: Inc) -> Unit {{}}\n}}\n"
        );
        assert_eq!(
            codes(&src),
            ["E0312"],
            "`fn receive<Inc>({pattern}: Inc)` ({why}) must raise exactly one E0312"
        );
        assert!(
            desugar(&src).src.contains("fn receive(c: M, m: Inc)"),
            "the errored slot must fall back to a fresh `m` parameter, so the spliced \
             pattern cannot re-open the parse cascade E0312 exists to replace"
        );
    }
    // Both legal binder forms stay silent: written type, and bare (typed by `<M>`).
    for ok in [
        "mod M\n\nrecord Inc {}\n\nactor M {\n  fn spawn() -> Unit {}\n  fn receive<Inc>(m: Inc) -> Unit {}\n}\n",
        "mod M\n\nrecord Inc {}\n\nactor M {\n  fn spawn() -> Unit {}\n  fn receive<Inc>(m) -> Unit {}\n}\n",
    ] {
        assert!(
            codes(ok).is_empty(),
            "a plain receive binder must not diagnose"
        );
        assert!(desugar(ok).src.contains("fn receive(c: M, m: Inc)"));
    }
}

/// **Site 3** — the binder of a `let … = Actor::start::<Mod::Ty>()`, which the
/// generated root pump reads as `<binder>.id`.
///
/// This is the site where the silent pick produced a silently WRONG program:
/// `let Point(a, b): ActorRef<…> = Actor::start::<…>()` generated
/// `Counter::ck_drain(c.sup, a.id)` — draining through a destructured component
/// instead of the handle. The zero-binder pun was worse again: the whole
/// `while<1024> …` pump block disappeared, so the spawned child was never
/// drained and the page checked clean. Both probed on the pre-change binary.
#[test]
fn a_spawn_lets_binder_needs_a_plain_binder_e0312() {
    for (why, pattern) in BAD_PATTERNS {
        let src = format!(
            "mod M\n\nactor M {{\n  fn spawn() -> Unit {{\n    let {pattern}: ActorRef<C::C> = Actor::start::<C::C>();\n  }}\n}}\n"
        );
        assert_eq!(
            codes(&src),
            ["E0312"],
            "`let {pattern} = Actor::start::<C::C>()` ({why}) must raise exactly one E0312"
        );
        assert!(
            !desugar(&src).src.contains("::ck_drain("),
            "with no handle name to splice, the pump must not be generated at all — \
             never guessed from one arm of the pattern"
        );
    }
    // The legal form stays silent and pumps through the handle.
    let ok = "mod M\n\nactor M {\n  fn spawn() -> Unit {\n    let h: ActorRef<C::C> = Actor::start::<C::C>();\n  }\n}\n";
    assert!(codes(ok).is_empty());
    assert!(desugar(ok).src.contains("C::ck_drain(c.sup, h.id);"));
}

/// The ordering half of site 3: `spawn_target_of_let` sees EVERY `let` in the
/// body, so the binder check must run only after the `Actor::start::<…>` shape is
/// established. A destructuring `let` that starts no actor is none of the pump's
/// business — diagnosing it would make E0312 fire on ordinary CkLang.
#[test]
fn a_non_spawn_let_may_destructure_freely() {
    let src = "mod M\n\nactor M {\n  fn spawn() -> Unit {\n    let Point(a, b): Point = q;\n    let h: ActorRef<C::C> = Actor::start::<C::C>();\n  }\n}\n";
    assert!(
        codes(src).is_empty(),
        "E0312 must not reach a `let` that is not a child-start"
    );
    assert!(desugar(src).src.contains("C::ck_drain(c.sup, h.id);"));
}

/// The pump and the hard kill do not compose (E0313). The pump is spliced in at
/// the END of the receive-less actor's `spawn`, and it opens by reading the
/// receiver — `Supervisor::live(c.sup)`. `stop()` `munmap`s the region `c` IS.
/// A receive-less actor has exactly one entry, so a `stop` it reaches always
/// runs first: emitting the pump anyway is a use-after-free by construction,
/// which is what made the probe exit 139 (SIGSEGV) on the first `c.sup` read.
///
/// The refusal must see through a HELPER — the shape the crash actually took,
/// where nothing in the `spawn` body itself names `stop`.
#[test]
fn a_root_pump_and_a_self_stop_do_not_compose_e0313() {
    for (why, body) in [
        ("stopped directly in `spawn`", "stop();"),
        ("stopped through a helper", "done();"),
        ("stopped two helpers deep", "outer();"),
    ] {
        let src = format!(
            "mod M\n\nactor M {{\n  fn spawn() -> Unit {{\n    \
             let h: ActorRef<C::C> = Actor::start::<C::C>();\n    {body}\n  }}\n  \
             fn outer() -> Unit {{ done(); }}\n  fn done() -> Unit {{ stop(); }}\n}}\n"
        );
        assert_eq!(
            codes(&src),
            ["E0313"],
            "a receive-less actor that starts a child and {why} must raise exactly one E0313"
        );
        assert!(
            !desugar(&src).src.contains("::ck_drain("),
            "the pump must not be emitted once it has been refused — the whole point \
             is that the appended text would read a freed receiver"
        );
    }
}

/// E0313's two escapes, each of which removes one half of the unsafe pair, and
/// the one shape it must never reach. The triple is what isolates the law: one
/// line is the whole difference between a segfault and a clean exit.
#[test]
fn e0313_leaves_each_half_of_the_pair_alone() {
    // No child start → no pump appended → nothing reads the freed receiver.
    let no_child = "mod M\n\nactor M {\n  fn spawn() -> Unit {\n    done();\n  }\n  fn done() -> Unit { stop(); }\n}\n";
    assert!(codes(no_child).is_empty());
    assert!(!desugar(no_child).src.contains("::ck_drain("));

    // No self-stop → the receiver outlives the pump → the pump is emitted.
    let no_stop = "mod M\n\nactor M {\n  fn spawn() -> Unit {\n    let h: ActorRef<C::C> = Actor::start::<C::C>();\n  }\n}\n";
    assert!(codes(no_stop).is_empty());
    assert!(desugar(no_stop).src.contains("C::ck_drain(c.sup, h.id);"));

    // An actor WITH receives gets no pump at all, so `stop` anywhere in it —
    // including a helper both `spawn` and a `receive` call — stays legal. This
    // is the `counter` corpus shape; E0313 reaching it would be a regression.
    let receiver = "mod M\n\nrecord Inc {}\n\nactor M {\n  let mut n: u8 = 0::u8;\n  \
                    fn spawn() -> Unit { done(); }\n  \
                    fn receive<Inc>(m: Inc) -> Unit { done(); }\n  \
                    fn done() -> Unit { stop(); }\n}\n";
    assert!(
        codes(receiver).is_empty(),
        "E0313 is the PUMP's law — an actor that carries no pump may stop itself freely"
    );
}

/// A **receive-less** actor still declares `ck_drain` — the empty one. The pump
/// is built page-locally from `let h = Actor::start::<Mod::Ty>()` and `Mod` is a
/// different page, so the caller cannot know whether the target has receives;
/// the target's own expansion is the only place that fact lives, and it answers
/// with the honest nothing (no mailbox, so nothing to drain). Without it,
/// starting a receive-less child was `E0301 cannot find ck_drain in module Mod`.
#[test]
fn a_receive_less_actor_declares_the_empty_drain() {
    let recvless = desugar("mod W\n\nactor W {\n  fn spawn() -> Unit {}\n}\n").src;
    assert!(
        recvless.contains("fn ck_drain(cell: usize, id: ActorId) -> Int {\n  0\n}"),
        "a receive-less actor's drain is the empty one:\n{recvless}"
    );
    // ...and NONE of the mailbox that would have no terms in it: no mailbox
    // view, no slot sizing, no dispatch table, no send fn.
    for absent in ["ck_mb_", "ck_blk_", "ck_dispatch", "ck_send_", "ck_step"] {
        assert!(
            !recvless.contains(absent),
            "`{absent}` is mailbox text — a receive-less actor has no mailbox at all"
        );
    }

    // An actor WITH receives keeps the real drain, unchanged.
    let receiver = desugar(COUNTER_SRC).src;
    assert!(receiver.contains("fn ck_drain(cell: usize, id: ActorId) -> Int {\n  while<1024>"));
}

/// A helper that touches NOTHING of the actor is not a method on it — it is a
/// plain fn, and is emitted as one. The trait row it used to land in carried no
/// `T` anywhere (`fn shout(line: String) -> Unit` inside `trait MainOps<T>`), so
/// coherence had nothing to select on: the call never settled, lowering emitted
/// `Unsupported`, and codegen refused it — `unsupported Floor IR form` out of a
/// page that `ckc check` called clean.
///
/// The receiver rule is not weakened to fix it: `bump` still takes `c`, still
/// through the per-actor trait. The helper set is SPLIT by the same analysis
/// that was already computing the answer.
#[test]
fn a_helper_that_reaches_nothing_is_a_plain_fn_not_a_trait_method() {
    let src = "mod M\n\nactor M {\n  let mut n: u8 = 0::u8;\n  \
               fn spawn() -> Unit effect Log {\n    shout(\"hi\");\n    bump();\n  }\n  \
               fn shout(line: String) -> Unit effect Log { Log::info(line); }\n  \
               fn bump() -> Unit { n with mut (n + 1::u8); }\n}\n";
    let out = desugar(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);

    // The receiver-less helper: a free fn, effect row carried, called bare.
    assert!(
        out.src
            .contains("\nfn shout(line: String) -> Unit effect Log"),
        "the receiver-less helper is emitted at module scope:\n{}",
        out.src
    );
    assert!(out.src.contains("shout(\"hi\");"));
    assert!(
        !out.src.contains("MOps::shout"),
        "qualifying it was the bug — the row it named had no `T` to select on"
    );

    // The receiver-taking one is untouched: trait row, impl row, receiver last.
    assert!(out.src.contains("trait MOps<T> {"));
    assert!(out.src.contains("fn bump(c: T)"));
    assert!(out.src.contains("fn bump(c: M) -> Unit"));
    assert!(out.src.contains("MOps::bump(c)"));

    // An actor whose helpers ALL reach nothing declares no trait at all — an
    // empty `trait MOps<T> { }` would be a row with no method in it.
    let all_free = desugar(
        "mod M\n\nactor M {\n  fn spawn() -> Unit { let x: u8 = seven(); }\n  \
         fn seven() -> u8 { 7::u8 }\n}\n",
    )
    .src;
    assert!(all_free.contains("fn seven() -> u8"));
    assert!(!all_free.contains("trait MOps"), "{all_free}");
}

/// `fn despawn` has no §2a target — nothing generated calls it — so it is
/// refused (E0314) instead of expanded into a helper nobody reaches. Probed
/// before the refusal: a `despawn` printing its cleanup ran nothing and the
/// program exited 0 with only `spawn`'s line on stdout.
#[test]
fn a_despawn_slot_has_no_desugar_target_e0314() {
    let src = "mod M\n\nactor M {\n  fn spawn() -> Unit {}\n  fn despawn() -> Unit {}\n}\n";
    assert_eq!(codes(src), ["E0314"]);
    assert!(
        !desugar(src).src.contains("despawn"),
        "a refused slot must not also be emitted — that is the silent helper the code exists \
         to stop"
    );
}

/// E0314 is keyed on the SLOT name alone. An ordinary helper is untouched, and
/// so is a `despawn`-shaped name that is not the slot.
#[test]
fn e0314_is_the_slot_name_only() {
    for ok in [
        "mod M\n\nactor M {\n  fn spawn() -> Unit { teardown(); }\n  fn teardown() -> Unit {}\n}\n",
        "mod M\n\nactor M {\n  fn spawn() -> Unit {}\n  fn despawn_later() -> Unit {}\n}\n",
    ] {
        assert!(codes(ok).is_empty(), "E0314 must not reach `{ok}`");
    }
}

/// The expansion carries in the author's fns and adds its own; the two lists
/// are what lets a later stage tell them apart on a page where the `actor`
/// keyword no longer exists. `Counter` writes four (`spawn`, two `receive`s,
/// `announce`) and the expansion adds the lifecycle + the `ck_*` runtime.
#[test]
fn the_authored_fns_of_an_expansion_are_recorded_apart_from_the_generated_ones() {
    let out = desugar(COUNTER_SRC);
    let (lo, hi) = *out
        .expansions
        .blocks
        .first()
        .expect("the one actor block expanded");
    assert_eq!(out.expansions.blocks.len(), 1);

    let named: Vec<&str> = out
        .expansions
        .authored_fns
        .iter()
        .map(|&(a, b)| &out.src[a..b])
        .collect();
    assert_eq!(
        named,
        ["spawn", "announce", "receive", "receive"],
        "exactly the fns the author wrote, in the order the expansion emits them"
    );
    assert!(
        out.expansions
            .authored_fns
            .iter()
            .all(|&(a, b)| a >= lo && b <= hi),
        "each lands inside the expansion it came from"
    );

    // ...and the generated ones are NOT in the list, though the text declares
    // them right beside the authored ones.
    for generated in ["fn ck_start", "fn ck_drain", "fn start(", "fn stop("] {
        let at = out
            .src
            .find(generated)
            .unwrap_or_else(|| panic!("the expansion declares `{generated}`"))
            + "fn ".len();
        assert!(
            !out.expansions.authored_fns.iter().any(|&(a, _)| a == at),
            "`{generated}` is the compiler's, not the author's"
        );
    }
}
