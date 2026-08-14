//! The §2a actor-desugar unit tests (`super::desugar_actors`), split out of
//! `desugar.rs` for the R3 file-LoC cap.

use super::*;

/// The deleted pump's loop head, assembled at runtime so this file stays
/// outside architectural-rule R10's own scan (the R9 precedent).
fn pump_probe() -> String {
    format!("Supervisor::{}(", "live")
}

fn desugar(src: &str) -> DesugaredModule {
    let parsed = ck_parser::parse(ck_span::FileId(0), ck_lex::lex(ck_span::FileId(0), src));
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    desugar_actors(src, &parsed.tree, DEFAULT_TICK_INTERVAL_NS, &[])
        .expect("page declares an actor")
}

#[test]
fn hello_world_actor_expands_to_record_plus_impl_network() {
    let src = "mod Main\n\nactor Main {\n  fn spawn() -> Unit effect Log {\n    Log::info(\"hello, world\")\n  }\n  test {}\n}\n";
    let out = desugar(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    println!("{}", out.src);
    assert!(
        out.src
            .contains("record Main {\n  id: ActorId,\n  sup: usize,\n  tick: TickHandle,\n}")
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
    assert!(out.src.contains("Actor::ActorRef::<Counter> { id: ckid }"));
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
    assert!(out.src.contains(
        "{ let ckid = Counter::ck_start(c.sup); \
                 Actor::ActorRef::<Counter::Counter> { id: ckid } }"
    ));
    assert!(
        !out.src.contains("Actor::start::<"),
        "no trait child-start survives in an actor body"
    );
    // §3a, D4: NOTHING is appended to the user's `spawn` body. The receive-less
    // root's registry pump — a `while<1024>` loop over the registry's live
    // count, built from a page-local scan of this very function's text — is
    // deleted; every actor drives itself off its own `Floor::tick`, which is
    // why a grandchild is dispatched exactly like a child.
    assert!(
        !out.src.contains(&pump_probe()),
        "the root pump is deleted: nothing generated reads the registry's live count"
    );
    assert!(
        !out.src.contains("Counter::ck_drain("),
        "a spawner never drains its target — the target's own tick does"
    );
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
    assert!(out.src.contains("Actor::ActorRef::<Main> { id: ckid }"));
    // No cell-seated registry placeholder survives (the surviving `0::usize`
    // arg-0 is the release-seated transient munmap, not a registry op).
    assert!(!out.src.contains(&format!("{}0::usize)", pump_probe())));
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

/// A child start binds an ordinary `let`, and the desugar has nothing to say
/// about its pattern.
///
/// This was E0312's **site 3**: the deleted root pump spliced the binder's name
/// into the target module's drain, called through the SPAWNER's own receiver,
/// so a destructuring pattern
/// there either drained through a component (`let Point(a, b)` → `a.id`) or,
/// for the zero-binder pun, silently dropped the whole pump block. Both were
/// probed on the pre-change binary. The pump is gone and with it the splice, so
/// the pattern is nobody's business but the ordinary `let` law's — and the
/// three-site E0312 becomes a two-site one.
#[test]
fn a_child_start_let_may_destructure_freely() {
    for (why, pattern) in BAD_PATTERNS {
        let src = format!(
            "mod M\n\nactor M {{\n  fn spawn() -> Unit {{\n    let {pattern}: ActorRef<C::C> = Actor::start::<C::C>();\n  }}\n}}\n"
        );
        assert!(
            codes(&src).is_empty(),
            "`let {pattern} = Actor::start::<C::C>()` ({why}) is an ordinary `let` now — \
             nothing splices its binder into generated text"
        );
    }
    // …and the start itself still rewrites to the one spawn law.
    let ok = "mod M\n\nactor M {\n  fn spawn() -> Unit {\n    let h: ActorRef<C::C> = Actor::start::<C::C>();\n  }\n}\n";
    assert!(codes(ok).is_empty());
    assert!(desugar(ok).src.contains("C::ck_start(c.sup)"));
}

/// The pair E0313 refused — a receive-less actor that starts children AND stops
/// itself — composes now, because nothing is appended to the `spawn` body for
/// the freed receiver to be read by. The refusal existed only for the pump's
/// splice; deleting the splice deletes its whole reason to exist.
///
/// Reachability was transitive over the helper call graph, so all three depths
/// are checked: the shape that crashed named `stop` nowhere in `spawn`.
#[test]
fn a_child_starting_root_may_stop_itself() {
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
        assert!(
            codes(&src).is_empty(),
            "a receive-less actor that starts a child and {why} is legal under the \
             per-actor drive"
        );
        let out = desugar(&src).src;
        assert!(
            !out.contains(&pump_probe()),
            "no pump is appended, so nothing reads the receiver after the author's \
             last statement:\n{out}"
        );
    }
}

/// The drive (D4): an actor with a receive set registers ONE tick in its own
/// `ck_start`, as the LAST thing that happens there — after `ActorSpawn::spawn`
/// has returned, so no fire can land in half-built state — and it carries no
/// loop of its own. A receive-less actor registers nothing: it has no mailbox,
/// so there is nothing to drain and nothing to hold the program open.
#[test]
fn an_actor_with_receives_arms_its_own_tick_last() {
    let src = "mod M\n\nrecord Inc {}\n\nactor M {\n  let mut n: u8 = 0::u8;\n  \
               fn spawn() -> Unit {}\n  fn receive<Inc>(m: Inc) -> Unit {}\n}\n";
    let out = desugar(src).src;
    assert!(
        out.contains("fn ck_beat(cell: Region, id: Int) -> Int"),
        "{out}"
    );
    assert!(
        out.contains("Floor::tick(ck_beat, ckcell, id::Int, 1000000)"),
        "{out}"
    );
    // The arm is the last statement before `ck_start` yields the minted id.
    assert!(
        out.contains("ActorSpawn::spawn(c);\n  ck_arm(sup, minted);\n  minted\n"),
        "the tick is armed after `spawn` returns and before nothing else:\n{out}"
    );
    // The drive is the one unbounded recurrence — it declares no loop itself.
    let drive = out
        .split("fn ck_beat(")
        .nth(1)
        .and_then(|t| t.split("\nfn ck_wind(").next())
        .expect("the drive block");
    assert!(
        !drive.contains("while<"),
        "the per-actor drive carries no iteration bound of its own — the recurrence \
         in the entry shell is the one unboundedness:\n{drive}"
    );
    let recvless = desugar("mod W\n\nactor W {\n  fn spawn() -> Unit {}\n}\n").src;
    assert!(
        !recvless.contains("Floor::tick("),
        "a receive-less actor has no mailbox, so it registers no tick:\n{recvless}"
    );
}

/// The reentrancy guard: the handler makes its OWN registration one-shot for
/// the span of its body, so the recurrence cannot select the row again while
/// the previous call is on the stack — and the re-arm is skipped when the drain
/// stopped the actor, which is what lets the program end.
#[test]
fn a_drain_disarms_its_own_registration_and_re_arms_only_if_it_survived() {
    let src = "mod M\n\nrecord Inc {}\n\nactor M {\n  let mut n: u8 = 0::u8;\n  \
               fn spawn() -> Unit {}\n  fn receive<Inc>(m: Inc) -> Unit {}\n}\n";
    let out = desugar(src).src;
    assert!(
        out.contains(
            "let h = ck_hnd(base);\n  Tick::stop(h);\n  ck_drain(cell, id);\n  \
             let live = Supervisor::peek_base(cell, id);\n  if live > 0 {\n    Tick::arm(h);\n  }"
        ),
        "disarm → drain → guarded re-arm:\n{out}"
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

    // An actor WITH receives keeps the real drain, and its condition fn.
    let receiver = desugar(COUNTER_SRC).src;
    assert!(receiver.contains("fn ck_drain(cell: usize, id: ActorId) -> Int {\n  let n ="));
    assert!(receiver.contains("fn ck_more(cell: usize, id: ActorId, i: Int, n: Int) -> Int"));
}

/// **One drain services the messages RESIDENT when it began.** The count is read
/// ONCE into `n` and the loop steps exactly that many times, so a message a
/// handler enqueues mid-pass waits for the next tick and a tick's duration is
/// `resident × worst handler` rather than a function of runtime data.
///
/// The loop's static bound is `Σ over the receive fns of concurrency N` — the
/// ring's own capacity, written as an integer literal. `Counter` declares two
/// receives at the default depth 4, so it is 8; raising one clause moves the
/// literal with it. Nothing here is a guess: a mailbox holds at most the slots
/// it declared, `ck_filled` therefore never exceeds Σ, and the counted loop
/// cannot reach the bound. The magic `1024` it replaced was derived from nothing.
///
/// The condition also carries LIVENESS: `ck_more` probes `ck_pending` (0 for a
/// stopped instance) before it looks at the count, because a handler may
/// lawfully `stop()` its own actor and `stop` munmaps the region.
#[test]
fn the_drain_pass_is_counted_and_bounded_by_the_declared_ring() {
    let two_defaults = desugar(COUNTER_SRC).src;
    assert!(
        two_defaults.contains(
            "fn ck_drain(cell: usize, id: ActorId) -> Int {\n  \
             let n = ck_pending(cell, id);\n  \
             let mut i: Int = 0;\n  \
             while<8> ck_more(cell, id, i, n) > 0 {\n    \
             ck_step(cell, id);\n    \
             i with mut i + 1;\n  \
             }\n  \
             0\n}"
        ),
        "two receives at the default `concurrency 4` fold to a ring of 8:\n{two_defaults}"
    );
    assert!(
        !two_defaults.contains("while<1024>"),
        "the magic 1024 is deleted, not re-homed:\n{two_defaults}"
    );
    // The liveness half: the condition asks the registry before it asks the
    // count, and the may-raise probe sits in a `let` initializer (LC10).
    assert!(two_defaults.contains(
        "fn ck_more(cell: usize, id: ActorId, i: Int, n: Int) -> Int {\n  \
         let p = ck_pending(cell, id);\n  \
         match i < n {\n    true  -> p\n    false -> 0\n  }\n}"
    ));

    // The literal IS the declared Σ, not a constant: one receive at 12 slots.
    let declared = desugar(
        "mod D\n\nrecord Inc {}\n\nactor D {\n  fn spawn() -> Unit {}\n  \
         fn receive<Inc>(m: Inc) -> Unit concurrency 12 {}\n}\n",
    )
    .src;
    assert!(
        declared.contains("while<12> ck_more(cell, id, i, n) > 0"),
        "the drain's bound follows the declared `concurrency`:\n{declared}"
    );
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

/// `fn despawn` has a home: the generated `Actor::stop` runs it FIRST, while
/// the region is still mapped and the state still readable, and only then
/// releases the tick registration, deregisters and frees. `plan_actor.md` §1b
/// names exactly this — the tick handle lives in `state` and is cleaned up in
/// `despawn`. Before this it was refused (E0314), which was the honest interim
/// answer to "nothing calls it"; the refusal loses its trigger here.
#[test]
fn a_despawn_slot_runs_from_the_generated_stop() {
    let src = "mod M\n\nactor M {\n  let mut n: u8 = 0::u8;\n  fn spawn() -> Unit {}\n  \
               fn despawn() -> Unit { n with mut (n + 1::u8); }\n}\n";
    assert!(codes(src).is_empty(), "`despawn` is an ordinary slot now");
    let out = desugar(src).src;
    // The body is carried through the §2a receiver rewrite, like every slot.
    assert!(
        out.contains("fn ck_despawn(c: M) -> Unit  { c.n with mut (c.n + 1::u8); }"),
        "{out}"
    );
    // …and `stop` runs it before anything is released.
    assert!(
        out.contains("ck_despawn(c);   // the author's `despawn` slot"),
        "{out}"
    );
    // An actor that writes no `despawn` still gets the empty one, so `stop` is
    // one uniform text with no branch on whether the slot was written.
    let none = desugar("mod W\n\nactor W {\n  fn spawn() -> Unit {}\n}\n").src;
    assert!(none.contains("fn ck_despawn(c: W) -> Unit {}"), "{none}");
}

/// `despawn` is recognized by NAME (`plan_actor.md` §2), so it is a slot and
/// not a helper: it must not also land in the per-actor `Ops` trait, and a
/// `despawn`-shaped name that is not the slot stays an ordinary helper.
/// A duplicate is E0306, the same law `spawn` has.
#[test]
fn despawn_is_a_slot_not_a_helper() {
    let out = desugar(
        "mod M\n\nactor M {\n  let mut n: u8 = 0::u8;\n  fn spawn() -> Unit {}\n  \
         fn despawn() -> Unit { n with mut (n + 1::u8); }\n}\n",
    )
    .src;
    assert!(
        !out.contains("MOps::despawn") && !out.contains("fn despawn(n"),
        "the slot is not a trait method:\n{out}"
    );
    let later = "mod M\n\nactor M {\n  fn spawn() -> Unit {}\n  fn despawn_later() -> Unit {}\n}\n";
    assert!(codes(later).is_empty());
    assert!(desugar(later).src.contains("fn despawn_later()"));
    let dup = "mod M\n\nactor M {\n  fn spawn() -> Unit {}\n  fn despawn() -> Unit {}\n  \
               fn despawn() -> Unit {}\n}\n";
    assert_eq!(codes(dup), ["E0306"]);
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
