//! The routing slice's **generated lifecycle text** (`plan_actor_state.md`
//! §3a/§4/§5/§8 steps 2–3/6/7), split from `desugar.rs` for the file-LoC cap:
//! the per-actor `impl Actor<T>` (start/stop over the registry + the
//! in-region mailbox ring), the monomorphic send/drain/dispatch runtime fns,
//! and the receive-less root's registry pump. All emitted text is ordinary,
//! hand-writable CkLang; the only compiler cooperation is the span-keyed mark
//! channel (`ck_lower::lower::seats` + `ck_types::SeatTypes`) for the
//! identities surface text cannot spell — the record IS the region (seat), a
//! call's arg 0 IS a local's base word (release), a routing expression IS a
//! record's base word (type seat), and a placeholder IS a message's ABI byte
//! width (width seat).
//!
//! **The payload law** (2026-07-24 — the `counter_inc` gate's kill): a message
//! CROSSES AS ITS VALUE. One generic law over the message record's layout:
//! - **block sizing** — one ring per instance, 8 blocks of
//!   `8 (tag) + max over the receive set of width(M)` bytes (`ck_blk`, each
//!   width a driver-settled width seat off the shared ABI row);
//! - **copy-in at enqueue** — `ck_send_M(cell, target, m)` hands `m`'s base
//!   word (type-seated `usize`) to `ck_put`, which stages the tag and the
//!   message words into the next free block and commits (`Ring.ck`);
//! - **delivery at dispatch** — `ck_step` reads the oldest block's tag and
//!   payload address, consumes the block, and dispatches; `ck_recv_i` passes
//!   the payload address to `Receive::receive` type-seated at the row's `M`,
//!   so codegen hands it over as the by-ref record base — the record IS the
//!   block.
//!
//! Staging, stated honestly:
//! - one FIFO ring per instance (§3a's cross-type FIFO — "the five `Inc`s
//!   complete before `Report`" needs the one queue), laid INSIDE the actor's
//!   single region directly behind the record;
//! - the copy loop is bounded `while<64>` — a message wider than 64 words
//!   (512 B) trips the loop bound honestly at runtime;
//! - a block is CONSUMED before its handler runs (the pre-payload dequeue
//!   order, kept so a self-stopping handler never touches its freed ring):
//!   the payload words stay intact until the write cursor cycles back over
//!   the block — over-write, never free (`CLAUDE.md` · the actor model);
//! - the drain runs on the receive-less root's synchronous pump: `Floor.tick`
//!   has no emission yet. The dispatch itself is the §4 law — static tag →
//!   `Receive::receive(c, m)` through ordinary coherence, no `CallIndirect`,
//!   no vtable, no name probe.

use std::fmt::Write as _;

use ck_lex::SyntaxKind;
use ck_syntax::{SyntaxChild, SyntaxNode};

use super::{
    Binding, Diagnostic, Marks, ReceiveParts, RegionSeat, ReleaseSeat, TypeSeat, WidthSeat,
    child_nodes, node_text,
};

/// The full-field record literal `Foo { id: 0::usize, sup: <sup>, x: <init>, … }`
/// — shared by the seated `ck_start` literal (`sup` = the passed Supervisor
/// address) and the drain's dispatch decoy (never evaluated — the release mark
/// rewrites arg 0 to the instance base, so its `sup` placeholder is inert).
/// `sup` is the compiler-appended field mirroring `id`: the Supervisor's
/// address rides in every actor's own region, reached as `c.sup` (0 = nothing
/// above — the root).
fn record_literal(name: &str, sup_text: &str, bindings: &[Binding]) -> String {
    let mut s = format!("{name} {{ id: 0::usize, sup: {sup_text}");
    for b in bindings {
        let _ = write!(s, ", {}: {}", b.name, b.init_text);
    }
    s.push_str(" }");
    s
}

/// The last path segment of a receive's `<M>` argument — the send-fn name
/// suffix (`Inc`; `Other::Msg` → `Msg`), matching the send-site rewrite.
fn msg_leaf(msg: &str) -> &str {
    msg.rsplit("::").next().unwrap_or(msg).trim()
}

/// Emit the per-actor runtime fns: the send fns (payload copy-in), the
/// block-sizing fold, the ring view, the liveness-checked drain, and the static
/// tag → `Receive::receive` dispatch (payload delivery). All monomorphic — `T`
/// selected these statically at generation time (plan §4: "no dynamic Map
/// machinery").
///
/// A **receive-less** actor gets exactly one of them: the empty `ck_drain`.
/// Everything else here is the mailbox, and its size law is `Σ over receive fns`
/// — zero terms, so there is no ring to view, no block to size and nothing to
/// dispatch. The drain still has to exist, because the CALLER cannot know that:
/// the §3a pump is built page-locally from `let h = Actor::start::<Mod::Ty>()`
/// and `Mod` is a different page, so "does this target have receives?" is a fact
/// only the target's own expansion holds. It is answered here, where it lives,
/// rather than probed from over there.
pub(super) fn emit_runtime_fns(
    name: &str,
    bindings: &[Binding],
    receives: &[ReceiveParts<'_>],
    out: &mut String,
    marks: &mut Marks,
) {
    if receives.is_empty() {
        out.push_str(
            "// ck-generated actor runtime: this actor declares no `receive`, so it has no\n\
             // mailbox at all (the size law reserves `Σ over receive fns` — zero terms).\n\
             // Draining it is therefore nothing, and says so. The §3a pump calls this\n\
             // from another page, which cannot see the receive set (plan_actor_state.md §4).\n\
             fn ck_drain(cell: usize, id: ActorId) -> Int {\n  0\n}\n\n",
        );
        return;
    }
    out.push_str(
        "// ck-generated actor runtime (payload slice, plan_actor_state.md §4/§8):\n\
         // monomorphic send/drain/dispatch over the Supervisor registry and the\n\
         // in-region mailbox ring — hand-writable CkLang, one set per actor.\n",
    );
    let msg_anns = emit_send_fns(receives, out, marks);
    let blocks: u64 = receives.iter().map(|r| r.concurrency).sum();
    // Block sizing: 8 (the tag word) + the max message ABI width, each
    //    width a driver-settled seat off the shared layout row (`sizeof` is
    //    the arena fold and refuses String-bearing records — the width seat
    //    is the value-width law's carrier instead).
    out.push_str("fn ck_max(a: Int, b: Int) -> Int {\n  match a < b {\n    true -> b\n    false -> a\n  }\n}\n\n");
    out.push_str("fn ck_blk() -> Int {\n");
    for (i, ann) in msg_anns.iter().enumerate() {
        let _ = write!(out, "  let w{i} = ");
        let ph_start = out.len();
        out.push_str("0::usize");
        let width_seat = (ph_start, out.len());
        marks.width_seats.push(WidthSeat {
            expr: width_seat,
            type_ref: *ann,
        });
        out.push_str("; // width-seated: this message's ABI byte width\n");
        // The block count and the message width, paired at the ONE place that
        // knows both: the sizing path reads this row rather than re-deriving
        // either number (`ck_types::Mailbox`).
        marks.mailboxes.push(super::MailboxSpec {
            message: receives[i].msg_text.clone(),
            concurrency: receives[i].concurrency,
            width_seat,
        });
    }
    out.push_str("  8 + ");
    for i in 0..receives.len() {
        let _ = write!(out, "ck_max(w{i}::Int, ");
    }
    out.push('0');
    for _ in 0..receives.len() {
        out.push(')');
    }
    out.push_str("\n}\n\n");
    let _ = write!(
        out,
        "fn ck_ringbytes() -> Int {{\n  40 + {blocks} * ck_blk()\n}}\n\n\
         fn ck_ring(base: usize) -> Region {{\n  let rb = ck_ringbytes();\n  \
         Region {{ offset: base + sizeof::<{name}>(), size: rb::usize }}\n}}\n\n\
         fn ck_pending(cell: usize, id: ActorId) -> Int {{\n  match Supervisor::peek_base(cell, id) == 0 {{\n    true  -> 0\n    false -> Ring::len(ck_ring(Supervisor::base_of(cell, id)))\n  }}\n}}\n\n\
         fn ck_drain(cell: usize, id: ActorId) -> Int {{\n  while<64> ck_pending(cell, id) > 0 {{\n    ck_step(cell, id);\n  }}\n  0\n}}\n\n"
    );
    emit_step_fn(name, bindings, out, marks);
    let _ = write!(
        out,
        "fn ck_dispatch(c: {name}, tag: Int, mp: usize) -> Int {{\n  match tag {{\n"
    );
    for (i, _) in receives.iter().enumerate() {
        let _ = writeln!(out, "    {i} -> ck_recv_{i}(c, mp)");
    }
    out.push_str("    _ -> 0\n  }\n}\n\n");
    // 4. Delivery: `mp` (the block's payload address) is type-seated at the
    //    receive row's message type — the record IS the block, handed to the
    //    by-ref record ABI as its base word.
    for (i, _) in receives.iter().enumerate() {
        let _ = write!(
            out,
            "fn ck_recv_{i}(c: {name}, mp: usize) -> Int {{\n  Receive::receive(c, "
        );
        let mp_start = out.len();
        out.push_str("mp");
        marks.type_seats.push(TypeSeat {
            expr: (mp_start, out.len()),
            type_ref: msg_anns[i],
        });
        out.push_str("); // `mp` is type-seated at this row's message type — the record IS the block\n  0\n}\n\n");
    }
}

/// Emit one `ck_send_<Msg>` per receive (the copy-in hand-off: `m` type-seated
/// `usize`, the byte-count placeholder width-seated to the message's ABI
/// width) plus the shared `ck_put` copy loop — stage the tag word, then the
/// message words off the source base, then commit; bounded `while<64>`
/// (≤ 512-byte messages). Returns each message-type annotation's byte range —
/// the `TypeRef` every later seat for that message points at.
fn emit_send_fns(
    receives: &[ReceiveParts<'_>],
    out: &mut String,
    marks: &mut Marks,
) -> Vec<(usize, usize)> {
    let mut msg_anns: Vec<(usize, usize)> = Vec::with_capacity(receives.len());
    for (i, r) in receives.iter().enumerate() {
        let _ = write!(
            out,
            "fn ck_send_{leaf}(cell: usize, target: ActorId, m: ",
            leaf = msg_leaf(&r.msg_text),
        );
        let ann_start = out.len();
        out.push_str(r.msg_text.trim());
        msg_anns.push((ann_start, out.len()));
        out.push_str(") -> Unit {\n  let base = Supervisor::must_base(cell, target);\n  ck_put(");
        let m_start = out.len();
        out.push('m');
        let m_arg = (m_start, out.len());
        let _ = write!(out, ", ck_ring(base), {i}, ");
        let ph_start = out.len();
        out.push_str("0::usize");
        let width_ph = (ph_start, out.len());
        out.push_str(
            "); // `m` is type-seated `usize` (its base word); the 0 is width-seated to the message's ABI width\n}\n\n",
        );
        marks.width_seats.push(WidthSeat {
            expr: width_ph,
            type_ref: msg_anns[i],
        });
        marks.type_seats.push(TypeSeat {
            expr: m_arg,
            // Patched to `src: usize`'s annotation below (emitted next).
            type_ref: (0, 0),
        });
    }
    let first_type_seat = marks.type_seats.len() - receives.len();
    out.push_str("fn ck_put(src: ");
    let src_ann_start = out.len();
    out.push_str("usize");
    let src_ann = (src_ann_start, out.len());
    out.push_str(
        ", ring: Region, tag: Int, bytes: usize) -> Int {\n  \
         Ring::stage(ring, 0, tag);\n  \
         let srcr = Region { offset: src, size: bytes };\n  \
         let total = bytes::Int;\n  \
         let mut w: Int = 1;\n  \
         let mut off: Int = 0;\n  \
         while<64> off < total {\n    \
         let a = Floor::address_at(srcr, off::usize);\n    \
         Ring::stage(ring, w, Floor::load::<Int>(a));\n    \
         w with mut w + 1;\n    \
         off with mut off + 8;\n  \
         }\n  \
         Ring::commit(ring);\n  \
         0\n}\n\n",
    );
    for seat in &mut marks.type_seats[first_type_seat..] {
        seat.type_ref = src_ann;
    }
    msg_anns
}

/// `ck_step` — read the oldest block's tag + payload address, consume the
/// block (before dispatch — a self-stopping handler must never touch its
/// freed ring), and dispatch over the instance's region. The dispatch call's
/// arg 0 (an FE-clean decoy literal) is release-marked to the `base` local:
/// the record IS the region.
fn emit_step_fn(name: &str, bindings: &[Binding], out: &mut String, marks: &mut Marks) {
    out.push_str("fn ck_step(cell: usize, id: ActorId) -> Int {\n  let ");
    let b_start = out.len();
    out.push_str("base");
    let binder = (b_start, out.len());
    out.push_str(
        " = Supervisor::base_of(cell, id);\n  \
         let tag = Ring::peek(ck_ring(base), 0);\n  \
         let mp0 = Ring::peek_addr(ck_ring(base), 0);\n  \
         let mp = mp0 + 8::usize;\n  \
         Ring::consume(ck_ring(base));\n  ",
    );
    let call_start = out.len();
    let _ = write!(
        out,
        "ck_dispatch({}, tag, mp)",
        record_literal(name, "0::usize", bindings)
    );
    marks.releases.push(ReleaseSeat {
        call: (call_start, out.len()),
        receiver_binder: binder,
    });
    out.push_str(
        "; // arg 0 is compiler-seated to `base` — the record IS the region (§6)\n  0\n}\n\n",
    );
}

/// The COMPILER-GENERATED `impl Actor<T>` + `impl Spawn<T>` (plan §5, §3a;
/// owner topology 2026-07-24) — ONE uniform shape per actor, no root-vs-child
/// special case:
///
/// - `Actor::start()` keeps its niladic trait signature (`Actor.ck` UNCHANGED)
///   and is the ROOT doorway: niladic means nothing is above the started
///   instance, so it threads `sup = 0` — the one inherent degenerate topology
///   fact, carried as a VALUE (the Supervisor's register/deregister treat
///   cell 0 as "no table above"), never as a generated-text branch. Bootstrap
///   invokes it exactly once per program (`Actor::start::<Supervisor::
///   Supervisor>()`); every spawn below the root is `Spawn::spawn`.
/// - `Spawn::spawn(h)` is the ONE spawn law (`Supervisor.ck`'s `trait
///   Spawn<T>`): the Supervisor's ref carries its region address as its id
///   (`ActorId` is word-wide), so the impl forwards `h.id` — the same word the
///   child-start rewrite threads as `c.sup`.
///
/// Both wrap `ck_start`'s id in an `ActorRef` HERE — the proven trait-method
/// context where a record-literal `ActorRef` type-checks against `ActorRef<T>`
/// (a free fn trips E0722) — and `let`-bind the may-raise `ck_start` out of
/// operand position (LC10). `stop` is the §3a hard kill.
pub(super) fn emit_actor_impl(
    name: &str,
    bindings: &[Binding],
    blocks: u64,
    out: &mut String,
    marks: &mut Marks,
) {
    let registered = blocks > 0;
    let _ = writeln!(out, "impl Actor<{name}> {{");
    let _ = writeln!(out, "  fn start() -> ActorRef<{name}> {{");
    let _ = writeln!(
        out,
        "    let ckid = ck_start(0::usize); // niladic = the ROOT doorway: nothing above (sup = 0) — the one degenerate topology fact"
    );
    let _ = writeln!(out, "    Actor::ActorRef {{ id: ckid }}");
    let _ = writeln!(out, "  }}");
    emit_stop_fn(name, registered, out, marks);
    let _ = writeln!(out, "}}\n");
    let _ = writeln!(
        out,
        "impl Spawn<{name}> {{\n  \
         fn spawn(h: ActorRef<Supervisor::Supervisor>) -> ActorRef<{name}> {{\n    \
         let ckid = ck_start(h.id); // the ONE spawn law: `h.id` IS the Supervisor's address (the root's ref carries it as its id)\n    \
         Actor::ActorRef {{ id: ckid }}\n  \
         }}\n}}\n"
    );
    emit_ck_start(name, bindings, blocks, out, marks);
}

/// The free fn `ck_start(sup) -> ActorId` — the real lifecycle body (plan §5),
/// called by the generated `Actor::start` (root, `sup = 0`), the generated
/// `Spawn::spawn` (the one spawn law, `sup = h.id`) and the child-start
/// rewrite (`sup = c.sup`), each wrapping the id in an `ActorRef` at its own
/// site. `sup` is the Supervisor's address, passed as an ORDINARY ARGUMENT
/// (never a global cell) and stored into the record's compiler-appended `sup`
/// field so every later fn reaches it as `c.sup`. A REGISTERED actor acquires
/// record + ring in ONE region (the ring sized by `ck_ringbytes` — the payload
/// block law), writes the ring's two header words, runs `spawn`, registers the
/// instance base under `sup` (cell 0 — the root — registers into nothing and
/// yields the region address as the id; the Supervisor carries that fact, not
/// this text), and yields the id. A RECEIVE-LESS actor settles by topology
/// (`ck_settle`): below a supervisor it is TRANSIENT (§3a `Main` — never
/// registered, region freed at `spawn`'s end, id 0); started as the ROOT
/// (`sup = 0` — the Supervisor seat) it persists for the program's life and
/// its id IS its region address.
fn emit_ck_start(
    name: &str,
    bindings: &[Binding],
    blocks: u64,
    out: &mut String,
    marks: &mut Marks,
) {
    let registered = blocks > 0;
    let _ = writeln!(out, "fn ck_start(sup: usize) -> ActorId {{");
    if registered {
        let _ = writeln!(out, "  let ckrb = ck_ringbytes();");
    }
    out.push_str("  let ");
    let rb_start = out.len();
    out.push_str("region");
    let region_binder = (rb_start, out.len());
    if registered {
        let _ = writeln!(out, " = Floor::mmap(sizeof::<{name}>() + ckrb::usize);");
    } else {
        let _ = writeln!(out, " = Floor::mmap(sizeof::<{name}>());");
    }
    out.push_str("  let c = ");
    let lit_start = out.len();
    out.push_str(&record_literal(name, "sup", bindings));
    marks.seats.push(RegionSeat {
        literal: (lit_start, out.len()),
        region_binder,
    });
    out.push_str("; // seated over `region` (compiler mark — the record IS the region, §6)\n");
    if registered {
        let _ = writeln!(
            out,
            "  Floor::store::<Int>(Floor::address_at(ck_ring(region), 0::usize), {blocks});\n  \
             Floor::store::<Int>(Floor::address_at(ck_ring(region), 8::usize), ck_blk());"
        );
    }
    if registered {
        // REGISTER BEFORE `spawn`, and hand the id back as a LOCAL. A `spawn`
        // body may lawfully `stop()` the instance it is initializing (§7 — a
        // helper stopping the actor is as legal as a `receive` doing it), and
        // `stop` is a hard kill: deregister + munmap. With the registration
        // AFTER, `ck_start` came back to a freed region and wrote `c.id` into
        // it — the h2 use-after-free — and the `stop` it just ran had
        // deregistered id 0 (never minted yet), leaking the row it was about
        // to create. Minting first fixes both: the `stop` sees its real id,
        // and the only word `ck_start` touches afterwards is `minted`, which
        // lives in the caller's frame, not the callee's region.
        let _ = writeln!(out, "  let minted = Supervisor::register(sup, region);");
        let _ = writeln!(out, "  c.id with mut (minted);");
        let _ = writeln!(out, "  ActorSpawn::spawn(c);");
        let _ = writeln!(out, "  minted");
        let _ = writeln!(out, "}}\n");
    } else {
        let _ = writeln!(out, "  ActorSpawn::spawn(c);");
        let _ = writeln!(out, "  ck_settle(sup, region)");
        let _ = writeln!(out, "}}\n");
        emit_ck_settle(name, out, marks);
    }
}

/// The receive-less actor's end-of-start settlement — the topology fact as a
/// VALUE, one uniform text for every receive-less actor: started as the ROOT
/// (`sup == 0`, the Supervisor seat — nothing above to register into, nothing
/// that outlives it to free it) the instance persists and its id IS its region
/// address; below a supervisor it is transient (§3a — no receive set, so
/// nothing can ever address it) and its region ends with its spawn. The
/// munmap lives in its own fn so the raise-free `match` arms stay one word
/// each (the bootstrap match shape); its arg 0 is release-seated to the
/// `region` parameter (the proven param-binder seat — the stop fn's `c`).
fn emit_ck_settle(name: &str, out: &mut String, marks: &mut Marks) {
    out.push_str(
        "fn ck_settle(sup: usize, region: usize) -> ActorId {\n  \
         match sup == 0::usize {\n    \
         true  -> region\n    \
         false -> ck_release(region)\n  \
         }\n}\n\n",
    );
    out.push_str("fn ck_release(");
    let rb_start = out.len();
    out.push_str("region");
    let region_binder = (rb_start, out.len());
    out.push_str(": usize) -> ActorId {\n  ");
    let call_start = out.len();
    let _ = write!(out, "Floor::munmap(0::usize, sizeof::<{name}>())");
    marks.releases.push(ReleaseSeat {
        call: (call_start, out.len()),
        receiver_binder: region_binder,
    });
    out.push_str(
        "; // transient §3a end — no receive set, so nothing can ever address this instance\n",
    );
    let _ = writeln!(out, "  0::usize\n}}\n");
}

/// `Actor::stop` — the §3a hard kill: deregister by the header id (reaching the
/// registry base as `c.sup`, no global cell), then free the one region (state +
/// mailbox together; never a drain). A registered actor's region carries the
/// ring behind the record, so the freed size re-derives it via `ck_ringbytes`.
fn emit_stop_fn(name: &str, registered: bool, out: &mut String, marks: &mut Marks) {
    out.push_str("  fn stop(");
    let recv_start = out.len();
    out.push('c');
    let receiver_binder = (recv_start, out.len());
    let _ = writeln!(out, ": {name}) -> Unit {{");
    out.push_str(
        "    Supervisor::deregister(c.sup, c.id); // registry base reached through the receiver (§3a/§4)\n",
    );
    if registered {
        out.push_str("    let ckrb = ck_ringbytes();\n");
    }
    out.push_str("    ");
    let call_start = out.len();
    if registered {
        let _ = write!(
            out,
            "Floor::munmap(0::usize, sizeof::<{name}>() + ckrb::usize)"
        );
    } else {
        let _ = write!(out, "Floor::munmap(0::usize, sizeof::<{name}>())");
    }
    marks.releases.push(ReleaseSeat {
        call: (call_start, out.len()),
        receiver_binder,
    });
    out.push_str("; // arg 0 is compiler-seated to `c`'s base (§3a hard kill)\n");
    let _ = writeln!(out, "  }}");
}

/// Build the receive-less root's registry pump, appended to its `spawn` body:
/// drain every page-spawned typed ref while the registry holds live instances
/// (§3a — program exit IS the registry emptying). `None` when the body starts no
/// actors (`helloWorld` / `actor_state` end at the transient release alone). The
/// spawn set is the page-local scan for `let h = Actor::start::<Mod::Ty>()`
/// binders (read off the ORIGINAL body, before the child-start rewrite); `Mod`
/// names the module whose `ck_drain` dispatches that type. The registry base is
/// reached through the receiver as `c.sup` — no global cell (§4).
pub(super) fn build_pump(
    src: &str,
    body: Option<&SyntaxNode>,
    diags: &mut Vec<Diagnostic>,
) -> Option<String> {
    let body = body?;
    let mut targets = Vec::new();
    collect_spawn_targets(src, body, &mut targets, diags);
    if targets.is_empty() {
        return None;
    }
    let mut text = String::new();
    text.push_str(
        "\n  // ck-generated root pump (plan_actor_state.md §3a): drain the spawned\n  \
         // actors until the registry empties — the Supervisor reading its own state.\n  \
         while<1024> Supervisor::live(c.sup) > 0 {\n",
    );
    for (binder, module) in &targets {
        let _ = writeln!(text, "    {module}::ck_drain(c.sup, {binder}.id);");
    }
    text.push_str("  }\n");
    Some(text)
}

/// Collect `(binder, target module)` for every `let h = Actor::start::<Mod::Ty>()`
/// in the body — a purely structural, page-local scan (never a type probe).
fn collect_spawn_targets(
    src: &str,
    node: &SyntaxNode,
    out: &mut Vec<(String, String)>,
    diags: &mut Vec<Diagnostic>,
) {
    if node.kind == SyntaxKind::LetStmt
        && let Some(target) = spawn_target_of_let(src, node, diags)
    {
        out.push(target);
    }
    for child in child_nodes(node) {
        collect_spawn_targets(src, child, out, diags);
    }
}

/// The `(binder, module)` of one `let h = Actor::start::<Mod::Ty>()` statement,
/// or `None` for any other `let`.
///
/// The `Actor::start` shape is established FIRST and the binder read only after:
/// every other `let` in the body reaches here too, and a `let` that starts no
/// actor has no business being told what its pattern may bind.
fn spawn_target_of_let(
    src: &str,
    node: &SyntaxNode,
    diags: &mut Vec<Diagnostic>,
) -> Option<(String, String)> {
    let pattern = child_nodes(node).next()?;
    let value = node
        .children
        .iter()
        .skip_while(|c| !matches!(c, SyntaxChild::Token(t) if t.kind == SyntaxKind::Eq))
        .find_map(|c| match c {
            SyntaxChild::Node(n) => Some(n.as_ref()),
            SyntaxChild::Token(_) => None,
        })?;
    if value.kind != SyntaxKind::CallExpr {
        return None;
    }
    let callee = child_nodes(value).next()?;
    let callee_text = node_text(src, callee);
    let rest = callee_text.trim().strip_prefix("Actor::start")?;
    let pin = rest.trim().strip_prefix("::<")?;
    let inner = pin.split('>').next()?.trim();
    let module = inner.split("::").next()?.trim();
    if module.is_empty() {
        return None;
    }
    // This IS a child-start `let`; its binder names the handle the generated
    // `ck_drain` pump call reads (`<binder>.id`), so it must be a plain binder
    // (E0312 — `sole_binder`). Dropping the target on the error is what keeps the
    // generated pump honest: it never invents a handle name.
    let Some(binder) = super::sole_binder(src, pattern) else {
        diags.push(super::destructuring_binder_error(
            "the binder of a `let … = Actor::start::<…>()`",
            "`let <name>: ActorRef<Mod::Ty> = Actor::start::<Mod::Ty>();` — the generated \
             root pump drains the child through `<name>.id`",
            pattern,
        ));
        return None;
    };
    Some((binder, module.to_owned()))
}
