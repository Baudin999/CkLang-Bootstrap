//! The routing slice's **generated lifecycle text** (`plan_actor_state.md`
//! §3a/§4/§5/§8 steps 2–3/6/7), split from `desugar.rs` for the file-LoC cap:
//! the per-actor `impl Actor<T>` (start/stop over the registry + the
//! in-region mailbox ring), the monomorphic send/drain/dispatch runtime fns,
//! and the receive-less root's registry pump. All emitted text is ordinary,
//! hand-writable CkLang; the only compiler cooperation is the span-keyed mark
//! channel (`ck_lower::lower::seats`) for the three identities surface text
//! cannot spell — the record IS the region (seat), a call's arg 0 IS a
//! local's base word (release), and arg 0 IS the registry cell (cell).
//!
//! Staging, stated honestly:
//! - the mailbox is ONE FIFO ring per instance (tag-word blocks) laid INSIDE
//!   the actor's single region, directly behind the record
//!   (`Floor::mmap(sizeof::<T>() + RING_BYTES)`); §3a's cross-type FIFO
//!   ("the five `Inc`s complete before `Report`") requires the one queue.
//!   Per-receive rings (and payload blocks) arrive with real message
//!   payloads — today a message CROSSES AS ITS TAG ONLY, so only empty
//!   message records route (a payloaded `M` fails typecheck honestly at the
//!   generated `M {}` dispatch literal, never silently);
//! - the drain runs on the receive-less root's synchronous pump: `Floor.tick`
//!   has no emission yet, so the tick grain's decoupled drain awaits it. The
//!   dispatch itself is the §4 law — static tag → `Receive::receive(c, m)`
//!   through ordinary coherence, no `CallIndirect`, no vtable, no name probe.

use std::fmt::Write as _;

use ck_lex::SyntaxKind;
use ck_syntax::{SyntaxChild, SyntaxNode};

use super::{
    Binding, CellSeat, Marks, ReceiveParts, RegionSeat, ReleaseSeat, child_nodes, node_text,
};

/// One instance's mailbox ring, in bytes: the Ring.ck five-word header plus
/// 8 one-word (tag) blocks — `concurrency × block_size` with the v0 tag-only
/// envelope. A full ring + another send RAISES (`Ring::stage`'s guard).
pub(super) const RING_BYTES: u32 = 40 + 8 * 8;

/// The full-field record literal `Foo { id: 0::u8, x: <init>, … }` — shared
/// by the seated `start` literal (where it default-initializes the region)
/// and the drain's dispatch decoy (which is never evaluated: the release
/// mark rewrites arg 0 to the instance base before lowering touches it).
fn record_literal(name: &str, bindings: &[Binding]) -> String {
    let mut s = format!("{name} {{ id: 0::u8");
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

/// Emit the per-actor runtime fns (only for an actor WITH receives): the ring
/// view, the liveness-checked drain, the static tag → `Receive::receive`
/// dispatch, and one send fn per message. All monomorphic — `T` selected
/// these statically at generation time (plan §4: "no dynamic Map machinery").
pub(super) fn emit_runtime_fns(
    name: &str,
    bindings: &[Binding],
    receives: &[ReceiveParts<'_>],
    out: &mut String,
    marks: &mut Marks,
) {
    let rb = RING_BYTES;
    let _ = write!(
        out,
        "// ck-generated actor runtime (routing slice, plan_actor_state.md §4/§8):\n\
         // monomorphic send/drain/dispatch over the Supervisor registry and the\n\
         // in-region mailbox ring — hand-writable CkLang, one set per actor.\n\
         fn ck_ring(base: usize) -> Region {{\n  Region {{ offset: base + sizeof::<{name}>(), size: {rb}::usize }}\n}}\n\n\
         fn ck_pending(cell: usize, id: u8) -> Int {{\n  match Supervisor::peek_base(cell, id) == 0 {{\n    true  -> 0\n    false -> Ring::len(ck_ring(Supervisor::base_of(cell, id)))\n  }}\n}}\n\n\
         fn ck_drain(cell: usize, id: u8) -> Int {{\n  while<64> ck_pending(cell, id) > 0 {{\n    ck_step(cell, id);\n  }}\n  0\n}}\n\n"
    );
    emit_step_fn(name, bindings, out, marks);
    let _ = write!(
        out,
        "fn ck_dispatch(c: {name}, tag: Int) -> Int {{\n  match tag {{\n"
    );
    for (i, _) in receives.iter().enumerate() {
        let _ = writeln!(out, "    {i} -> ck_recv_{i}(c)");
    }
    out.push_str("    _ -> 0\n  }\n}\n\n");
    for (i, r) in receives.iter().enumerate() {
        let _ = write!(
            out,
            "fn ck_recv_{i}(c: {name}) -> Int {{\n  Receive::receive(c, {msg} {{}});\n  0\n}}\n\n",
            msg = r.msg_text,
        );
    }
    for (i, r) in receives.iter().enumerate() {
        let _ = write!(
            out,
            "fn ck_send_{leaf}(cell: usize, target: u8) -> Unit {{\n  \
             let base = Supervisor::must_base(cell, target);\n  \
             Ring::enqueue(ck_ring(base), {i});\n}}\n\n",
            leaf = msg_leaf(&r.msg_text),
        );
    }
}

/// `ck_step` — dequeue one tag from the instance's ring and dispatch it over
/// the instance's region. The dispatch call's arg 0 (an FE-clean decoy
/// literal) is release-marked to the `base` local: the record IS the region.
fn emit_step_fn(name: &str, bindings: &[Binding], out: &mut String, marks: &mut Marks) {
    out.push_str("fn ck_step(cell: usize, id: u8) -> Int {\n  let ");
    let b_start = out.len();
    out.push_str("base");
    let binder = (b_start, out.len());
    out.push_str(
        " = Supervisor::base_of(cell, id);\n  let tag = Ring::dequeue(ck_ring(base));\n  ",
    );
    let call_start = out.len();
    let _ = write!(out, "ck_dispatch({}, tag)", record_literal(name, bindings));
    marks.releases.push(ReleaseSeat {
        call: (call_start, out.len()),
        receiver_binder: binder,
    });
    out.push_str(
        "; // arg 0 is compiler-seated to `base` — the record IS the region (§6)\n  0\n}\n\n",
    );
}

/// The COMPILER-GENERATED `impl Actor<T>` (plan §5, §3a). An actor WITH
/// receives is REGISTERED: `start` acquires record + ring in ONE region,
/// seats the field init, writes the ring's two fixed header words (cursors
/// and count ride the zero-filled mmap), runs the user `spawn`, registers,
/// stamps the minted id into the header, and hands back `ActorRef { id }`.
/// A RECEIVE-LESS actor is TRANSIENT (the §3a decision for a spawn-only
/// `Main`): it has no receive set, so no send site can ever address it — it
/// is never registered, and its region is released when `spawn` (plus the
/// root pump the spawn body may carry) returns; its `ActorRef` carries the
/// transient id 0, whose registry row is permanently dead. `stop` is the §3a
/// hard kill for both: deregister by the header id (a no-op for id 0), free
/// the one region — no drain.
pub(super) fn emit_actor_impl(
    name: &str,
    bindings: &[Binding],
    registered: bool,
    out: &mut String,
    marks: &mut Marks,
) {
    let size_expr = if registered {
        format!("sizeof::<{name}>() + {RING_BYTES}::usize")
    } else {
        format!("sizeof::<{name}>()")
    };
    let _ = writeln!(out, "impl Actor<{name}> {{");
    let _ = writeln!(out, "  fn start() -> ActorRef<{name}> {{");
    out.push_str("    let ");
    let rb_start = out.len();
    out.push_str("region");
    let region_binder = (rb_start, out.len());
    let _ = writeln!(out, " = Floor::mmap({size_expr});");
    out.push_str("    let c = ");
    let lit_start = out.len();
    out.push_str(&record_literal(name, bindings));
    marks.seats.push(RegionSeat {
        literal: (lit_start, out.len()),
        region_binder,
    });
    out.push_str("; // seated over `region` (compiler mark — the record IS the region, §6)\n");
    if registered {
        let _ = writeln!(
            out,
            "    Floor::store::<Int>(Floor::address_at(ck_ring(region), 0::usize), 8);\n    \
             Floor::store::<Int>(Floor::address_at(ck_ring(region), 8::usize), 8);"
        );
    }
    let _ = writeln!(out, "    ActorSpawn::spawn(c);");
    if registered {
        out.push_str("    let minted = ");
        let call_start = out.len();
        let _ = write!(out, "Supervisor::register(0::usize, region)");
        marks.cells.push(CellSeat {
            call: (call_start, out.len()),
        });
        out.push_str("; // arg 0 is compiler-seated to the registry cell (§4)\n");
        let _ = writeln!(out, "    c.id with mut (minted);");
        let _ = writeln!(out, "    Actor::ActorRef {{ id: minted }}");
    } else {
        out.push_str("    ");
        let call_start = out.len();
        let _ = write!(out, "Floor::munmap(0::usize, {size_expr})");
        marks.releases.push(ReleaseSeat {
            call: (call_start, out.len()),
            receiver_binder: region_binder,
        });
        out.push_str(
            "; // transient §3a end — no receive set, so nothing can ever address this instance\n",
        );
        let _ = writeln!(out, "    Actor::ActorRef {{ id: 0::u8 }}");
    }
    let _ = writeln!(out, "  }}");
    emit_stop_fn(name, &size_expr, out, marks);
    let _ = writeln!(out, "}}");
}

/// `Actor::stop` — the §3a hard kill: deregister by the header id, then free
/// the one region (state + mailbox together; never a drain).
fn emit_stop_fn(name: &str, size_expr: &str, out: &mut String, marks: &mut Marks) {
    out.push_str("  fn stop(");
    let recv_start = out.len();
    out.push('c');
    let receiver_binder = (recv_start, out.len());
    let _ = writeln!(out, ": {name}) -> Unit {{");
    out.push_str("    ");
    let d_start = out.len();
    let _ = write!(out, "Supervisor::deregister(0::usize, c.id)");
    marks.cells.push(CellSeat {
        call: (d_start, out.len()),
    });
    out.push_str("; // arg 0 is compiler-seated to the registry cell (§3a)\n    ");
    let call_start = out.len();
    let _ = write!(out, "Floor::munmap(0::usize, {size_expr})");
    marks.releases.push(ReleaseSeat {
        call: (call_start, out.len()),
        receiver_binder,
    });
    out.push_str("; // arg 0 is compiler-seated to `c`'s base (§3a hard kill)\n");
    let _ = writeln!(out, "  }}");
}

/// The receive-less root's registry pump, appended to its user `spawn` body:
/// drain every page-spawned typed ref while the registry holds live
/// instances (§3a — program exit IS the registry emptying), then fall out.
/// The text plus its cell-mark ranges, relative to the pump text's start.
pub(super) struct Pump {
    pub(super) text: String,
    pub(super) cells: Vec<(usize, usize)>,
}

/// Build the pump for a receive-less actor's spawn body, or `None` when the
/// body starts no actors (nothing to drain — `helloWorld` / `actor_state`
/// end at the transient release alone). The spawn set is the page-local static scan
/// for `let h = Actor::start::<Mod::Ty>()` binders; `Mod` names the module
/// whose generated `ck_drain` dispatches that type.
pub(super) fn build_pump(src: &str, body: Option<&SyntaxNode>) -> Option<Pump> {
    let body = body?;
    let mut targets = Vec::new();
    collect_spawn_targets(src, body, &mut targets);
    if targets.is_empty() {
        return None;
    }
    let mut text = String::new();
    let mut cells = Vec::new();
    text.push_str(
        "\n  // ck-generated root pump (plan_actor_state.md §3a): drain the spawned\n  \
         // actors until the registry empties — the Supervisor reading its own state.\n  \
         while<1024> ",
    );
    let s = text.len();
    text.push_str("Supervisor::live(0::usize)");
    cells.push((s, text.len()));
    text.push_str(" > 0 {\n");
    for (binder, module) in &targets {
        text.push_str("    ");
        let s = text.len();
        let _ = write!(text, "{module}::ck_drain(0::usize, {binder}.id)");
        cells.push((s, text.len()));
        text.push_str(";\n");
    }
    text.push_str("  }\n");
    Some(Pump { text, cells })
}

/// Collect `(binder, target module)` for every `let h = Actor::start::<Mod::Ty>()`
/// in the body — a purely structural, page-local scan (never a type probe).
fn collect_spawn_targets(src: &str, node: &SyntaxNode, out: &mut Vec<(String, String)>) {
    if node.kind == SyntaxKind::LetStmt
        && let Some(target) = spawn_target_of_let(src, node)
    {
        out.push(target);
    }
    for child in child_nodes(node) {
        collect_spawn_targets(src, child, out);
    }
}

/// The `(binder, module)` of one `let h = Actor::start::<Mod::Ty>()` statement,
/// or `None` for any other `let`.
fn spawn_target_of_let(src: &str, node: &SyntaxNode) -> Option<(String, String)> {
    let pattern = child_nodes(node).next()?;
    if !matches!(
        pattern.kind,
        SyntaxKind::IdentPattern | SyntaxKind::TypeAssertPattern
    ) {
        return None;
    }
    let mut binders = std::collections::HashSet::new();
    super::pattern_binders(src, pattern, &mut binders);
    let binder: String = binders.into_iter().next()?;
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
    Some((binder, module.to_owned()))
}
