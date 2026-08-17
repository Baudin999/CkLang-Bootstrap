//! The `ckc sizes` query, end to end over real corpus stones — front-end only
//! (no container, no run), so this is a fast gate.
//!
//! What it pins:
//!
//! 1. **The actor number agrees with `--mem`.** `actor_state`'s region is
//!    `17 bytes bounded [state 17, call_stack 0, mailbox 0]`; the query reports
//!    the same regions, because it folds the same `ck_types::arena_size` law
//!    over the same §2a record. If the two ever diverge, one of them invented a
//!    number.
//! 2. **Determinism.** Identical input ⇒ byte-identical output, the commitment
//!    the emit path already carries (`reproducible_emit.rs`).
//! 3. **Honesty.** Every reported number is composed from written bounds — a
//!    bare `String` is priced by the `String<64>` its locked alias denotes, not
//!    given a fabricated count and not shrugged off as unbounded — and a `fn`'s
//!    numbers say what they measured, so "uses nothing" is never confusable
//!    with "we did not look". What genuinely has no written bound still reports
//!    a reason and no byte count.
//! 4. **The front-end precondition.** A project whose names do not resolve gets
//!    the diagnostics and a non-zero exit, never a partial tree.

use std::path::PathBuf;
use std::process::Command;

use ck_driver::compile::{SIZES_GENERATOR, actor_arena_size, app_sizes};
use ck_driver::query::{Node, to_json};

mod common;

use common::ck_binary;

/// `<repo>/`, four parents up from this crate's `CARGO_MANIFEST_DIR`
/// (`<repo>/src/rust/crates/ck_driver`). Mirrors the sibling test files.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

fn stdlib_root() -> PathBuf {
    repo_root().join("tests").join("corpus").join("stdlib")
}

/// Resolve the app by NAME across both corpus roots (`ck_cktest::corpus_app_dir`),
/// so moving an app between `tests/corpus/` and `tests/corpus_test_run/` does not
/// break this gate.
fn corpus(stone: &str) -> PathBuf {
    ck_cktest::corpus_app_dir(&repo_root(), stone)
}

/// A purpose-built app under this crate's `tests/fixtures`.
fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

/// The first node anywhere under `root` whose label is exactly `label`.
fn find<'a>(root: &'a Node, label: &str) -> Option<&'a Node> {
    if root.label == label {
        return Some(root);
    }
    root.children.iter().find_map(|c| find(c, label))
}

/// The value of the first node labelled `label`, for a terse assertion.
fn value_of(root: &Node, label: &str) -> String {
    find(root, label)
        .unwrap_or_else(|| panic!("no node labelled `{label}` in the report"))
        .value
        .clone()
        .unwrap_or_else(|| panic!("node `{label}` carries no value"))
}

#[test]
fn actor_state_region_matches_the_mem_query_exactly() {
    let tree = app_sizes(&corpus("actor_state"), &stdlib_root()).expect("actor_state is clean");
    let actor = find(&tree, "actor Main").expect("the entry actor is reported");
    // `--mem`: `arena (calculated): 25 B bounded
    //           [state 25 B, call_stack NOT COMPOSED (→ plan_call_stack), mailbox 0 B]`.
    assert_eq!(actor.value.as_deref(), Some("25 B"));
    assert_eq!(value_of(actor, "state"), "25 B");
    // NOT `0 B` — ruling #40, binding. Nothing composes an actor's call-stack
    // region yet (`actor_arena_size` passes an empty frames slice, and the
    // arena-root marker is plan_call_stack's), so a `0` here would be a bound
    // nobody computed. The two surfaces print the ONE constant
    // (`compile::NOT_COMPOSED`), which is what this assertion pins: they cannot
    // drift into telling different stories about the same missing number.
    assert_eq!(
        value_of(actor, "call stack"),
        ck_driver::compile::NOT_COMPOSED
    );
    assert_eq!(value_of(actor, "mailbox"), "0 B");

    // The state region breaks down into the record's fields — the actor's own
    // `let mut total: u8` plus the three header fields the §2a desugar prepends.
    let state = find(actor, "state").expect("state region");
    let fields: Vec<(&str, &str)> = state
        .children
        .iter()
        .map(|c| (c.label.as_str(), c.value.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(
        fields,
        [
            ("id: u64", "8 B"),
            ("sup: u64", "8 B"),
            ("tick: TickHandle", "8 B"),
            ("total: u8", "1 B")
        ],
        "the region IS the record: 8 + 8 + 8 + 1 = 25"
    );
}

/// T6 — the mailbox region is the §2a desugar's REAL ring shape
/// (`ck_blk_i`/`ck_mbb_i`, `ck_load::desugar::lifecycle`), not the honest-
/// but-wrong `0` FS5.0 shipped with — and after T9 it is ONE MAILBOX PER
/// RECEIVE, each reported as its own term. `counter`'s `Counter` accepts two
/// ZERO-FIELD messages (`Inc {}`, `Report {}`), so every slot is
/// `8 (stamp) + 0 = 8` bytes wide; `receive<Inc>` declares `concurrency 5`
/// (its sender's burst) and `receive<Report>` takes the default 4, so the
/// region is `(16 + 5*8) + (16 + 4*8) = 56 + 48 = 104` — the exact number
/// `--mem`'s `actor_arena_size` and this query must agree on (parity, like
/// `actor_state_region_matches_the_mem_query_exactly` above).
#[test]
fn counter_reports_its_real_mailbox_bytes_per_receive() {
    let tree = app_sizes(&corpus("counter"), &stdlib_root()).expect("counter is clean");
    let actor = find(&tree, "actor Counter").expect("the receiving actor is reported");
    assert_eq!(value_of(actor, "mailbox"), "104 B");
    assert_eq!(
        actor.value.as_deref(),
        Some("129 B"),
        "25 B state + 104 B mailbox"
    );

    // The breakdown is per `receive`, and the two terms differ ONLY by the
    // depth their slots declared — that is the whole point of D1 + D2. Both are
    // `mutating` (T15/D6): `Inc` writes `index` with `with mut`, and `Report`
    // reaches `stop()` through `announce`.
    let mb = find(actor, "mailbox").expect("the mailbox region");
    let terms: Vec<(&str, &str)> = mb
        .children
        .iter()
        .map(|c| (c.label.as_str(), c.value.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(
        terms,
        [
            ("receive<Inc> x 5 slots of 8 B · mutating", "56 B"),
            ("receive<Report> x 4 slots of 8 B · mutating", "48 B"),
        ]
    );

    let arena = actor_arena_size(&corpus("counter"), &stdlib_root()).expect("counter is clean");
    assert_eq!(
        arena.mailbox.bytes(),
        104,
        "`ckc sizes` and `--mem` must not disagree about one actor's mailboxes"
    );
    let shape: Vec<(&str, u64, u64)> = arena
        .mailbox
        .terms
        .iter()
        .map(|t| (t.message.as_str(), t.concurrency, t.message_size))
        .collect();
    assert_eq!(shape, [("Inc", 5, 8), ("Report", 4, 8)]);
}

/// The same law over `records_04`'s two receiving actors, whose messages
/// differ in width: `Requester`'s `Reply { p: Person }` carries ONLY the
/// 88-byte `Person` (slot `8 + 88 = 96`, mailbox `16 + 4 * 96 = 400`);
/// `Mutator`'s `Update { p: Person, newAddress: Address, replyTo:
/// ActorRef<Requester> }` carries the Person PLUS a whole extra `Address`
/// (56 B) PLUS the reply handle (8 B) — its message is 152 B, not 88, so its
/// slots are wider: `8 + 152 = 160`, mailbox `16 + 4 * 160 = 656`. Both
/// numbers are the SAME formula; they differ only because the two receive
/// slots' message types genuinely differ in width — reported honestly, never
/// approximated from "the biggest embedded record".
///
/// The slot COUNT is 4 on both because each actor declares ONE `receive` and
/// neither writes a `concurrency` clause (T8/D2: the count is the declared
/// depth, defaulting to 4 — never a constant the driver keeps its own copy of).
#[test]
fn records_04_mailboxes_are_sized_off_each_receives_real_message_width() {
    let tree = app_sizes(&corpus("records_04"), &stdlib_root()).expect("records_04 is clean");

    let requester = find(&tree, "actor Requester").expect("Requester is reported");
    assert_eq!(value_of(requester, "mailbox"), "400 B");
    assert_eq!(
        requester.value.as_deref(),
        Some("424 B"),
        "24 B state + 400 B mailbox"
    );

    let mutator = find(&tree, "actor Mutator").expect("Mutator is reported");
    assert_eq!(value_of(mutator, "mailbox"), "656 B");
    assert_eq!(
        mutator.value.as_deref(),
        Some("680 B"),
        "24 B state + 656 B mailbox — `Update` is wider than the `Person` it carries"
    );
}

/// A size slot may be spelled as **arithmetic**, and the number that lands is
/// the folded one — `List<byte, 64 + 0>` is a 64-element list, not a field with
/// no bound.
///
/// This is Law 1 at its narrowest: a bound written where it is used, derived
/// from `const`s, has to be worth exactly what the same derivation written as a
/// `const` name is worth. Before the type-level value expression was folded, the
/// argument was not merely unsupported — it was DROPPED. The slot absorbed to an
/// unresolved type, every field here reported `0 B + unbounded`, and no
/// diagnostic said so. A size the compiler cannot compute must be a refusal; one
/// it can compute must be the number.
///
/// Each field is `16 B` of declared `(position, len)` descriptor + `bound x 1`,
/// so the three bounds (`64 + 0`, `PAGE * 2`, `(PAGE - 1) + 1` over
/// `const PAGE: Int = 32`) are readable straight off the byte counts — a build
/// that lost the parenthesised arithmetic reports 47 or 49 for the last one.
#[test]
fn a_size_slot_spelled_as_arithmetic_sizes_to_the_folded_number() {
    let tree = app_sizes(&fixture("sizes_value_expr"), &stdlib_root())
        .expect("the value-expression fixture is clean");
    let window = find(&tree, "record Window").expect("the record is reported");
    assert_eq!(value_of(window, "raw: List<byte, 64>"), "80 B", "16 + 64");
    assert_eq!(
        value_of(window, "paged: List<byte, 64>"),
        "80 B",
        "16 + 32*2"
    );
    assert_eq!(
        value_of(window, "slice: List<byte, 32>"),
        "48 B",
        "16 + (32 - 1) + 1 — the parenthesised half is not lost"
    );
    assert_eq!(
        window.value.as_deref(),
        Some("208 B"),
        "80 + 80 + 48, with nothing unbounded"
    );
}

/// The `List` handle is a **project-global** nominal, not a module-scope name:
/// `List` is declared in the stdlib's `Types` and an app module imports
/// nothing, so a per-module `scope.lookup("List")` misses it and every `List`
/// field sizes OPAQUE instead of `descriptor + N x stride`. Both size queries
/// must resolve it the one way the type lift does, so the fixture's bounded
/// `List<Int, 4>` state field is worth its 48 bytes on both.
#[test]
fn a_bounded_list_field_sizes_concretely_on_every_query_that_sizes_it() {
    let dir = fixture("sizes_list_state");
    let tree = app_sizes(&dir, &stdlib_root()).expect("the fixture is clean");
    let actor = find(&tree, "actor Main").expect("the entry actor is reported");
    assert_eq!(
        value_of(actor, "xs: List<i64, 4>"),
        "48 B",
        "the DECLARED `(position, len)` descriptor (16) + 4 x stride (8) — \
         never opaque, and never the one buffer-pointer word a stale \
         `LIST_HANDLE_BYTES` constant claimed after `ValueRepr::ListPtr` was \
         deleted"
    );
    assert_eq!(actor.value.as_deref(), Some("72 B"), "8 + 8 + 8 + 48");

    // ...and `--mem`, which folds the same law over the same record, agrees.
    let arena = actor_arena_size(&dir, &stdlib_root()).expect("the fixture is clean");
    assert!(arena.is_bounded(), "nothing here is unsizable: {arena:?}");
    assert_eq!(
        arena.state_bytes, 72,
        "the two queries must not disagree about one record"
    );
}

/// **T15 / owner decision D6 — the purity tier is reported per `receive`.**
///
/// The tier is DERIVED, never declared: nothing in the fixture writes one, and
/// no generated signature changes with it (`ck_load::desugar::tier`). It rides
/// the mailbox line because that line already IS the per-`receive` report, and
/// this language is built so an AI author can read back what the compiler
/// concluded rather than guess it.
///
/// All four cells of the classification, on one actor:
///
/// - `Bump` **mutating** — `with mut`, the one mutation operator, on a binding;
/// - `Peek` **reading** — reaches the binding through a helper, never writes it;
/// - `Free` **pure** — no actor-scope access and nothing effectful in reach;
/// - `Noisy` **reading** — the half D6's prose does not name. It touches no
///   state at all, yet it is not pure: it reaches an `effect` row through a
///   helper, so its output is observable. It declares no row of its own,
///   because a written row names only the effects a body incurs DIRECTLY
///   (docs/effect-rows.md) — which is exactly why the effect half of the test
///   is closed over the call graph and not read off the handler's own row.
#[test]
fn each_receive_reports_its_derived_purity_tier() {
    let tree = app_sizes(&fixture("sizes_receive_tiers"), &stdlib_root())
        .expect("the tier fixture is clean");
    let actor = find(&tree, "actor Main").expect("the receiving actor is reported");
    let mb = find(actor, "mailbox").expect("the mailbox region");
    let terms: Vec<&str> = mb.children.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        terms,
        [
            "receive<Bump> x 4 slots of 8 B · mutating",
            "receive<Peek> x 4 slots of 8 B · reading",
            "receive<Free> x 4 slots of 8 B · pure",
            "receive<Noisy> x 4 slots of 8 B · reading",
        ]
    );
}

#[test]
fn every_declaration_kind_carries_a_span_for_click_to_jump() {
    let tree = app_sizes(&corpus("algorithms_DFS"), &stdlib_root()).expect("DFS is clean");
    for label in ["data Colour", "record Walk", "fn visit", "fn main"] {
        let node = find(&tree, label).unwrap_or_else(|| panic!("`{label}` is reported"));
        let span = node
            .span
            .as_ref()
            .unwrap_or_else(|| panic!("`{label}` carries a span"));
        assert!(span.line >= 1 && span.col >= 1, "1-based: {span:?}");
        assert!(span.file.ends_with("Main.ck"), "names its file: {span:?}");
    }
}

#[test]
fn a_recursive_fn_is_sized_through_its_declared_rec_bound() {
    let tree = app_sizes(&corpus("algorithms_DFS"), &stdlib_root()).expect("DFS is clean");
    let visit = find(&tree, "fn visit").expect("`visit` is reported");
    // `fn rec<13> visit` — a bounded cycle reserves frame x (N+1), so the chain
    // is far larger than the single activation. Both numbers are reported.
    let frame = value_of(visit, "frame (this activation)");
    let stack = value_of(visit, "stack (deepest call chain)");
    assert_eq!(
        frame, "144 B (frame slots + body allocations)",
        "112 B of slots (3 `Walk`s + 2 `Int`s) + a 32 B `Walk` construction"
    );
    assert_eq!(
        stack, "2104 B (frame slots + body allocations)",
        "144 x (13+1) = 2016, plus the deepest callee"
    );
    assert!(
        visit
            .children
            .iter()
            .any(|c| c.label.starts_with("rec<13>")),
        "the declared bound is stated, not left implicit"
    );

    // A parameter IS a local, so widening the frame to the body's slots must
    // never LOSE one: `fn cycle(w: Walk)` binds nothing else and still reports
    // its single 32-byte parameter.
    let cycle = find(&tree, "fn cycle").expect("`cycle` is reported");
    assert_eq!(
        value_of(cycle, "frame (this activation)"),
        "64 B (frame slots + body allocations)",
        "its one 32 B `Walk` parameter, plus the 32 B `Walk` its body builds"
    );
}

#[test]
fn a_bare_string_is_priced_by_the_bound_its_alias_carries() {
    // `type String = String<64>` is the LOCKED same-name alias (docs/values.md),
    // so a bare `String` is not an unbounded type — it is a 16-byte
    // `(position, len)` descriptor plus a written 64-byte content maximum, and
    // the query reports the composed number. This used to read
    // `41 B + unbounded` with a `bare String content` child; U1-pre made the
    // fold read the bound it was already being handed (plan_determinism §3).
    let tree = app_sizes(&corpus("counter"), &stdlib_root()).expect("counter is clean");
    let announce = find(&tree, "fn CounterOps::announce").expect("`announce` is reported");
    assert_eq!(
        announce.value.as_deref(),
        Some("105 B (frame slots + body allocations)"),
        "41 B of non-String frame + the String's own 64 B content bound"
    );
    assert!(
        announce
            .children
            .iter()
            .all(|c| !c.label.contains("bare String content")),
        "nothing is left unproven: {:?}",
        announce.children
    );
}

/// A frame is every slot the body binds — parameters included — plus what the
/// body allocates. `arena_oom`'s `main` takes NO parameters and binds two
/// locals (the `for` binder and a `List<Int, 8>`), so a signature-only frame
/// reported `0 B`, indistinguishable from a fn that uses nothing.
///
/// **The allocation term is FULLY BOUNDED (values-determinism).** It used to read
/// `88 B + unbounded`, and this test's docstring used to explain why: "the checker
/// records that list literal's expression as `Ty::Unknown`". That was a defect
/// recorded as a specification. `list_literal_nominal` reached `List` through a
/// per-module `scope.lookup`, which — as `compile::sizing::list_type_id`'s own
/// doc comment already said out loud — "always misses", so every list literal in
/// the language degraded to `Ty::Unknown` and every list allocation was
/// unpriceable. A list literal now self-types like a string literal does, so the
/// site prices exactly.
///
/// The number is the whole point of the language: `i: Int` (8) + the `List<Int, 8>`
/// local (80 = the declared 16-byte descriptor + 8 × 8) = 88 B of frame slots,
/// plus the loop-scaled allocation term — the literal's buffer is allocated once
/// per iteration and the `for 0..2000` bound prices it ×2000 (MA1.2), so
/// 2000 × 80 = `160_000` B. Total `160_088` B, computed before the program runs.
///
/// That total is also the standing argument for gating it: `Arena.ck` installs a
/// fixed 65_536-byte region, so the compiler now KNOWS this program cannot fit —
/// and still links it, leaving `arena_oom` to discover it at runtime as
/// `OutOfMemory::Exhausted`. The number exists; nothing compares it yet.
#[test]
fn a_frame_counts_every_slot_the_body_binds_and_what_the_body_allocates() {
    let tree = app_sizes(&corpus("arena_oom"), &stdlib_root()).expect("arena_oom is clean");
    let main = find(&tree, "fn main").expect("`main` is reported");
    for value in [
        main.value.clone().expect("the fn node carries a value"),
        value_of(main, "frame (this activation)"),
        value_of(main, "stack (deepest call chain)"),
    ] {
        assert_eq!(
            value, "160088 B (frame slots + body allocations)",
            "`i: Int` (8) + `block: List<Int, 8>` (80 = the declared 16-byte \
             descriptor + 8 x 8) = 88 B, plus the ×2000 loop-scaled buffer \
             (2000 x 80 = 160000 B) — bounded, never `unbounded`, never a bare 0"
        );
    }
    assert!(
        !main
            .children
            .iter()
            .any(|c| c.label.contains("UntypedAllocation")),
        "every allocation in this body is priced — an `UntypedAllocation` here \
         would mean a list literal had lost its type again"
    );
}

/// The body-allocation term is the whole point of the third law: `fn fresh()`
/// takes nothing, binds nothing, and builds one 32-byte `Walk` — a frame that
/// is ENTIRELY allocation. It used to report `0 B`.
#[test]
fn a_body_that_only_allocates_still_has_a_frame() {
    let tree = app_sizes(&corpus("algorithms_DFS"), &stdlib_root()).expect("DFS is clean");
    let fresh = find(&tree, "fn fresh").expect("`fresh` is reported");
    assert_eq!(
        value_of(fresh, "frame (this activation)"),
        "32 B (frame slots + body allocations)"
    );
}

/// A file page is the AUTHOR's page. `actor_state` declares one actor with
/// three fns; the §2a expansion adds seven more, which are real code with real
/// bytes — so they are grouped and reported, never dropped and never listed as
/// if the author had written them.
#[test]
fn the_desugars_own_functions_are_grouped_apart_from_the_authors() {
    let tree = app_sizes(&corpus("actor_state"), &stdlib_root()).expect("actor_state is clean");
    let file = tree.children.first().expect("the one app file");
    let top: Vec<&str> = file
        .children
        .iter()
        .filter(|c| c.kind != Some("note"))
        .map(|c| c.label.as_str())
        .collect();
    assert_eq!(
        top,
        [
            "actor Main",
            "fn ActorSpawn::spawn",
            "fn MainOps::add",
            "fn MainOps::report",
            "generated by the actor desugar (not declared in this file)",
        ],
        "`Main.ck` declares an actor and three fns; nothing else is the author's"
    );

    let generated = file.children.last().expect("the generated group");
    assert_eq!(generated.kind, Some("generated"));
    let inside: Vec<&str> = generated
        .children
        .iter()
        .map(|c| c.label.as_str())
        .collect();
    assert_eq!(
        inside,
        [
            // The `despawn` slot the author did not write: `Actor::stop` runs
            // it unconditionally, so the empty one is emitted rather than
            // branching the generated `stop` on whether the slot exists.
            "fn ck_despawn",
            // A receive-less actor has no mailbox, so its drain is the empty
            // one — but it is still emitted: the uniform surface every actor
            // module publishes, answered on the page that holds the fact.
            "fn ck_drain",
            // The teardown half of the tick lifecycle law. A receive-less actor
            // arms no tick, so its handle word is the zero its fresh mapping
            // came with — which is exactly what the guard inside it is for.
            "fn ck_disarm",
            "fn Actor::start",
            "fn Actor::stop",
            "fn Spawn::spawn",
            // The start's three parts (owner ruling #47): the ACQUISITION
            // alone, the doorway that takes one and runs the lifecycle over
            // it, and the lifecycle itself — split uniformly across the
            // receive set, because the root Supervisor is receive-less and is
            // the one instance the boot places.
            "fn ck_region",
            "fn ck_start",
            "fn ck_start_at",
            "fn ck_settle",
            "fn ck_release",
        ],
        "grouped, not dropped — these bytes are on the program's call chain"
    );
}

/// A page the desugar never touched has no group at all: every fn on it is the
/// author's, and nothing extra is invented to say so.
#[test]
fn a_page_without_an_actor_has_no_generated_group() {
    let tree = app_sizes(&corpus("algorithms_DFS"), &stdlib_root()).expect("DFS is clean");
    assert!(
        find(
            &tree,
            "generated by the actor desugar (not declared in this file)"
        )
        .is_none(),
        "nothing here was generated"
    );
}

/// An actor page's spans are the §2a expansion's, not the author's lines — a
/// compiler-wide consequence of the source-to-source desugar
/// (`plan_actor_state.md` §2a · "Known limitation"), whose fix is a desugar
/// source map. Until then the page must SAY that its positions are off, not
/// quietly hand out a click-to-jump that lands somewhere else.
#[test]
fn an_actor_page_discloses_that_its_positions_are_the_desugars() {
    let tree = app_sizes(&corpus("actor_state"), &stdlib_root()).expect("actor_state is clean");
    let file = tree.children.first().expect("the one app file");
    let note = file
        .children
        .first()
        .expect("the page carries a note first");
    assert_eq!(note.kind, Some("note"));
    assert!(
        note.label.contains("positions below are the desugar's"),
        "the caveat leads the page: {}",
        note.label
    );

    // The drift the caveat is about, measured: `actor Main {` is on the
    // author's line 16 and `fn add(n: u8)` on line 26.
    assert_eq!(find(&tree, "actor Main").and_then(span_line), Some(17));
    assert_eq!(find(&tree, "fn MainOps::add").and_then(span_line), Some(40));

    // A page the desugar never touched carries no caveat, because it needs none.
    let dfs = app_sizes(&corpus("algorithms_DFS"), &stdlib_root()).expect("DFS is clean");
    let dfs_file = dfs.children.first().expect("the one app file");
    assert_eq!(
        dfs_file.children.first().map(|c| c.kind),
        Some(Some("data")),
        "no actor, no caveat — the first child is the first declaration"
    );
}

/// The 1-based line of a node's span.
fn span_line(node: &Node) -> Option<u32> {
    node.span.as_ref().map(|s| s.line)
}

/// The timer table is a **program-level** term, reported once beside the files
/// and never folded into an actor: there is ONE table for the whole program (an
/// actor holds one *row*), and it is not in any actor's arena, which is what
/// `--mem` gates against a measured high-water. So `counter`'s two actors keep
/// the exact regions the parity tests above pin, and the table appears as its
/// own line — what the actors cost and what the drive costs, separately.
///
/// The number is `ck_codegen::timer_table`'s, not a copy: 16 B header + 64 rows
/// x 56 B. `timer_table_size.rs` reconciles it against the emitted cell's own
/// `st_size`.
#[test]
fn the_timer_table_is_one_program_level_line_outside_every_actor() {
    let tree = app_sizes(&corpus("counter"), &stdlib_root()).expect("counter is clean");
    let table = tree
        .children
        .last()
        .expect("the program-level term follows the files");
    assert_eq!(table.label, "timer table (program-wide)");
    assert_eq!(table.value.as_deref(), Some("3600 B"));
    let terms: Vec<(&str, &str)> = table
        .children
        .iter()
        .filter(|c| c.value.is_some())
        .map(|c| (c.label.as_str(), c.value.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(
        terms,
        [
            ("64 rows x 56 B", "3584 B"),
            ("header (count + pad)", "16 B"),
        ]
    );

    // It is NOT any actor's: the two actors' regions are untouched by it, and
    // it is not nested under a file either.
    let actor = find(&tree, "actor Counter").expect("the receiving actor is reported");
    assert_eq!(
        actor.value.as_deref(),
        Some("129 B"),
        "25 state + 104 mailbox"
    );
    assert!(
        find(actor, "timer table (program-wide)").is_none(),
        "one table for the program, never one per actor"
    );
    assert_eq!(
        tree.children
            .iter()
            .filter(|c| c.label == "timer table (program-wide)")
            .count(),
        1,
        "one line, however many actors register"
    );
}

/// The other half: a `fn main`-only app registers nothing, so the emitter never
/// declares the cell (`timer_table_size.rs` proves that on the object) and the
/// size law must agree — no line, no bytes.
#[test]
fn a_tick_free_program_does_not_pay_for_the_timer_table() {
    let tree = app_sizes(&corpus("algorithms_DFS"), &stdlib_root()).expect("DFS is clean");
    assert!(
        find(&tree, "timer table (program-wide)").is_none(),
        "no actor, no tick, no table"
    );
    assert!(
        tree.children.iter().all(|c| c.kind == Some("file")),
        "the root carries nothing but its files"
    );
}

#[test]
fn identical_input_produces_byte_identical_output() {
    for stone in ["actor_state", "counter", "algorithms_DFS"] {
        let first = to_json(
            SIZES_GENERATOR,
            &app_sizes(&corpus(stone), &stdlib_root()).expect("clean"),
        );
        let second = to_json(
            SIZES_GENERATOR,
            &app_sizes(&corpus(stone), &stdlib_root()).expect("clean"),
        );
        assert_eq!(first, second, "`{stone}` must be byte-reproducible");
    }
}

#[test]
fn a_front_end_error_fails_with_the_diagnostics_and_no_tree() {
    // `sizes_unresolved`'s `main` calls a name declared nowhere — E0301.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("sizes_unresolved");
    let error = app_sizes(&dir, &stdlib_root()).expect_err("the fixture does not resolve");
    let rendered = error.to_string();
    assert!(
        rendered.contains("E0301"),
        "the diagnostics are rendered, not swallowed: {rendered}"
    );

    // ...and the CLI turns that into a non-zero exit with nothing on stdout —
    // never a partial tree.
    let out = Command::new(ck_binary())
        .arg("sizes")
        .arg(&dir)
        .arg("--stdlib")
        .arg(stdlib_root())
        .arg("--json")
        .output()
        .expect("spawn the `ckc` binary");
    assert!(!out.status.success(), "a broken app exits non-zero");
    assert!(out.stdout.is_empty(), "no tree is emitted at all");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("E0301"),
        "the diagnostics go to stderr"
    );
}

#[test]
fn the_cli_emits_the_envelope_and_exits_zero_on_a_clean_app() {
    let out = Command::new(ck_binary())
        .arg("sizes")
        .arg(corpus("actor_state"))
        .arg("--stdlib")
        .arg(stdlib_root())
        .arg("--json")
        .output()
        .expect("spawn the `ckc` binary");
    assert!(out.status.success(), "a clean app exits 0");
    let stdout = String::from_utf8(out.stdout).expect("utf-8");
    assert!(
        stdout.starts_with("{\n  \"schema\": 1,\n  \"generator\": \"ckc sizes\",\n  \"root\": {")
    );
    assert!(stdout.ends_with("\n}\n"));
}

/// **THE PLACEMENT** (owner ruling #43): a declared roster instance's location
/// is a compile-time fact, and this is where the compiler states it.
///
/// What is pinned is the RECORD-OFFSET LAW, not a placement law: the roster is
/// a record, the declared instances are its fields, and each field's address is
/// Σ of the sizes of everything declared before it. So the report has to satisfy
/// three things at once, and the fixture is built so they cannot all hold by
/// accident — two instances of one actor and one of a DIFFERENT-sized actor:
///
/// 1. every field's own size is the SAME number this query reports beside that
///    actor's own declaration (no second size law — `CLAUDE.md` §4's
///    `actor_size = header + sizeof(state) + Σ concurrency(R) × block_size(R)`);
/// 2. the offsets are the running Σ over those sizes, in DECLARATION ORDER —
///    which begins with the ROOT (owner ruling #47): `Bootstrap.ck` writes
///    `Actor::start::<Supervisor::Supervisor>()` on the line above
///    `Program::boot`, and that text is as declared as any roster line, so the
///    Supervisor is field 0 and every roster row shifts by its own Σ. Nothing
///    aliases, and nothing is padded to a stride the sizes do not justify;
/// 3. the plex's total is Σ over the fields — §4's `program_size = Σ actors`,
///    computed, never asserted (owner ruling #25).
#[test]
fn the_program_plex_places_every_declared_instance_by_the_record_offset_law() {
    let tree = app_sizes(&fixture("sizes_program_plex"), &stdlib_root())
        .expect("the plex fixture is clean");
    let plex = find(&tree, "program plex (declared instances)").expect("the plex is reported");

    // (1) each field's size IS that actor's own reported region.
    let worker = value_of(&tree, "actor Worker");
    let logger = value_of(&tree, "actor Logger");
    assert_eq!(worker, "112 B", "state 32 B + mailbox 80 B");
    assert_eq!(
        logger, "96 B",
        "state 32 B + mailbox 64 B — a different size"
    );

    // (2) the offsets are the running Σ, in declaration order.
    let fields: Vec<(&str, &str)> = plex
        .children
        .iter()
        .filter_map(|c| Some((c.label.as_str(), c.value.as_deref()?)))
        .collect();
    // The ROOT leads, at position 0 — `Bootstrap.ck` starts it before it boots
    // the roster. Its own Σ is a stdlib declaration this app-scoped report does
    // not print, so every offset below is RE-FOLDED from the fields' own sizes:
    // the claim is the record-offset law, not a list of remembered numbers.
    let bytes = |v: &str| -> u64 { v.trim_end_matches(" B").parse().expect("a byte count") };
    let (root, rows) = fields.split_first().expect("the plex has fields");
    assert!(
        root.0.starts_with("Supervisor::Supervisor #0 @ 0 B"),
        "the root is field 0 at offset 0 (owner ruling #47): {:?}",
        root.0
    );
    let mut running = 0u64;
    for (label, value) in &fields {
        assert!(
            label.ends_with(&format!("@ {running} B")),
            "field k sits at Σ over j < k, the root's own Σ included: {label:?}"
        );
        running += bytes(value);
    }
    // The declared rows keep their own roster positions (#38) and their own
    // sizes; only their offsets moved, by the root's field.
    let declared: Vec<(&str, &str)> = rows
        .iter()
        .map(|(label, value)| (&label[..label.find(" @").expect("a field label")], *value))
        .collect();
    assert_eq!(
        declared,
        [
            ("Worker::Worker #1", worker.as_str()),
            ("Worker::Worker #2", worker.as_str()),
            ("Logger::Logger #3", logger.as_str()),
        ],
        "one numbering, extended at its beginning by the root — never a second"
    );

    // (3) the total is Σ over the fields.
    assert_eq!(
        bytes(&value_of(&tree, "program plex (declared instances)")),
        running,
        "the plex's total is the fold, never a stored constant (owner ruling #25)"
    );
}

/// A program that declares NO instance has no plex at all — no node, no symbol,
/// no bytes. Owner ruling #34's opt-in law, unmoved by placement: absence and
/// emptiness are the same state, and every pre-placement program is untouched.
#[test]
fn a_program_without_a_roster_has_no_plex() {
    let tree = app_sizes(&corpus("actor_state"), &stdlib_root()).expect("actor_state is clean");
    assert!(find(&tree, "program plex (declared instances)").is_none());
}
