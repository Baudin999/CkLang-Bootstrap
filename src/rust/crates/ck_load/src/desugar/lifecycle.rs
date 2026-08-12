//! The routing slice's **generated lifecycle text** (`plan_actor_state.md`
//! §3a/§4/§5/§8 steps 2–3/6/7), split from `desugar.rs` for the file-LoC cap:
//! the per-actor `impl Actor<T>` (start/stop over the registry + the
//! in-region mailboxes), the monomorphic send/drain/dispatch runtime fns,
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
//! - **slot sizing** — ONE MAILBOX PER `receive` fn (owner decision D1,
//!   2026-08-11), each holding `concurrency N` slots (D2 — the tail clause the
//!   author wrote, 4 by default) of `8 (arrival stamp) + width(M)` bytes
//!   (`ck_blk_i`, each width a driver-settled width seat off the shared ABI
//!   row). A narrow message never pays the widest one's width, and the stamp
//!   word REPLACES the dispatch tag at no net cost — a mailbox holds one
//!   message type, so there is nothing to tag;
//! - **copy-in at enqueue** — `ck_send_M(cell, target, m)` claims a free slot
//!   in THAT message's mailbox, hands `m`'s base word (type-seated `usize`) to
//!   `ck_put`, which stages the message words and then marks the slot with its
//!   arrival stamp — the mark IS the commit (`Slots.ck`);
//! - **delivery at dispatch** — `ck_step` takes the GLOBALLY oldest stamp
//!   across the actor's mailboxes, reads that slot's payload address, frees the
//!   slot, and dispatches; `ck_recv_i` passes the payload address to
//!   `Receive::receive` type-seated at the row's `M`, so codegen hands it over
//!   as the by-ref record base — the record IS the slot.
//!
//! The layout the size law describes, literally:
//!
//! ```text
//! base + 0                 the state record            sizeof::<T>()
//! base + sizeof::<T>()     mailbox 0  (receive 0)      16 + N0 * (8 + w0)
//!  … + that                mailbox 1  (receive 1)      16 + N1 * (8 + w1)
//! ```
//!
//! Consecutive, inside the actor's ONE region: the split costs no extra `mmap`
//! and no extra `munmap`.
//!
//! Staging, stated honestly:
//! - the ARRIVAL STAMP is derived, never stored: `ck_clock` is `1 + the highest
//!   stamp resident anywhere in this actor`. Monotonic over every set of
//!   co-resident messages — the only set in which an order can be observed —
//!   and it restarts at 1 exactly when the actor is fully drained. No counter
//!   word, so the size law above hides nothing;
//! - the copy loop is bounded `while<64>` — a message wider than 64 words
//!   (512 B) trips the loop bound honestly at runtime;
//! - a slot is FREED before its handler runs (the pre-payload release order,
//!   kept so a self-stopping handler never writes into its freed region): the
//!   payload words stay intact until an enqueue over-writes them — over-write,
//!   never free (`CLAUDE.md` · the actor model). Under this one-at-a-time drain
//!   "consumed" and "free" are therefore the same instant, which is why
//!   `Slots.ck`'s third state (`running`) has nothing to observe yet;
//! - selecting a mailbox by a RUNTIME tag never puts a may-raise call in a
//!   `match` arm (LC10 sanctions only a statement, a `let` initializer or a
//!   block tail): the arms carry WORDS — the selected mailbox's base address
//!   and byte size — and `ck_sel` rebuilds the `Region` from them;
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

/// Fold generated terms into an **explicitly parenthesised left sum** —
/// `a`, `(a + b)`, `((a + b) + c)`, … — the ONE shape every `Σ over receive
/// fns` in this file is written with.
///
/// CkLang refuses unparenthesised same-precedence chaining (E0146 — "no
/// associativity is universal"); that refusal is deliberate language design, so
/// generated text has to spell its own grouping exactly as a hand author would.
/// Joining the terms with `" + "` did not, which capped an actor at TWO receive
/// fns: at three the desugar emitted `a + b + c` and the compiler rejected the
/// source it had just written. This is the `+` counterpart of `emit_drain_fns`'s
/// `mailbox_fold` (which never tripped the rule because it folds through CALLS —
/// `ck_max(x, ck_max(y, 0))` — where the nesting IS the parentheses).
///
/// The empty fold is `0`, the sum's identity: no receive fn reaches here today
/// (a receive-less actor has no mailbox at all and returns early), but a Σ with
/// no terms is zero, never the empty string.
fn sum_fold(terms: impl IntoIterator<Item = String>) -> String {
    let mut terms = terms.into_iter();
    let Some(first) = terms.next() else {
        return "0".to_owned();
    };
    terms.fold(first, |acc, term| format!("({acc} + {term})"))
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
    emit_mailbox_layout(name, receives, &msg_anns, out, marks);
    emit_drain_fns(receives.len(), out);
    emit_step_fn(name, bindings, out, marks);
    let _ = write!(
        out,
        "fn ck_dispatch(c: {name}, tag: Int, mp: usize) -> Int {{\n  match tag {{\n"
    );
    for (i, _) in receives.iter().enumerate() {
        let _ = writeln!(out, "    {i} -> ck_recv_{i}(c, mp)");
    }
    out.push_str("    _ -> 0\n  }\n}\n\n");
    // Delivery: `mp` (the slot's payload address) is type-seated at the
    // receive row's message type — the record IS the slot, handed to the
    // by-ref record ABI as its base word.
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
        out.push_str("); // `mp` is type-seated at this row's message type — the record IS the slot\n  0\n}\n\n");
    }
}

/// The MAILBOX LAYOUT (T9/D1): one mailbox per receive fn, each typed to
/// exactly that receive's message and sized `stamp + sizeof(M)` — a narrow
/// message never pays the widest one's width. They lie consecutively behind the
/// state record inside the actor's ONE region, so the split costs no extra
/// `mmap` and no extra `munmap`:
///
/// ```text
/// base + 0                : the state record  (sizeof::<T>())
/// base + sizeof::<T>()    : mailbox 0         (ck_mbb_0 = 16 + N0 * ck_blk_0)
///  … + ck_mbb_0()         : mailbox 1         (ck_mbb_1 = 16 + N1 * ck_blk_1)
/// ```
///
/// Each `N` is the slot's declared `concurrency` written verbatim into the
/// text; each width is a driver-settled width seat off the shared ABI row
/// (`sizeof` is the arena fold and refuses String-bearing records — the width
/// seat is the value-width law's carrier instead). The pair is ALSO recorded as
/// a [`super::MailboxSpec`], which is how the size report reaches the same two
/// numbers without re-deriving either.
fn emit_mailbox_layout(
    name: &str,
    receives: &[ReceiveParts<'_>],
    msg_anns: &[(usize, usize)],
    out: &mut String,
    marks: &mut Marks,
) {
    for (i, ann) in msg_anns.iter().enumerate() {
        let _ = write!(out, "fn ck_blk_{i}() -> Int {{\n  let w = ");
        let ph_start = out.len();
        out.push_str("0::usize");
        let width_seat = (ph_start, out.len());
        marks.width_seats.push(WidthSeat {
            expr: width_seat,
            type_ref: *ann,
        });
        out.push_str("; // width-seated: this message's ABI byte width\n  8 + w::Int\n}\n\n");
        marks.mailboxes.push(super::MailboxSpec {
            message: receives[i].msg_text.clone(),
            concurrency: receives[i].concurrency,
            width_seat,
        });
        let _ = write!(
            out,
            "fn ck_mbb_{i}() -> Int {{\n  16 + {n} * ck_blk_{i}()\n}}\n\n\
             fn ck_mb_{i}(base: usize) -> Region {{\n  ",
            n = receives[i].concurrency,
        );
        if i == 0 {
            let _ = write!(
                out,
                "Region {{ offset: base + sizeof::<{name}>(), size: ck_mbb_0()::usize }}\n}}\n\n"
            );
        } else {
            let ahead = sum_fold((0..i).map(|j| format!("ck_mbb_{j}()")));
            let _ = write!(
                out,
                "let ahead = {ahead};\n  \
                 Region {{ offset: (base + sizeof::<{name}>()) + ahead::usize, size: ck_mbb_{i}()::usize }}\n}}\n\n"
            );
        }
    }
    // The actor's whole mailbox area — what `ck_start` adds to the record's
    // footprint and what `Actor::stop` frees. Σ over receive fns, the size law
    // made literal.
    out.push_str("fn ck_mbbytes() -> Int {\n  ");
    let terms = sum_fold((0..receives.len()).map(|i| format!("ck_mbb_{i}()")));
    let _ = write!(out, "{terms}\n}}\n\n");
}

/// The DRAIN (T11/D5): selection across the split mailboxes is by ARRIVAL
/// STAMP, so total arrival order survives the split and starvation is
/// impossible — every message older than a given stamp drains before it.
///
/// The stamp is DERIVED, never stored: `ck_clock` is `1 + the highest stamp
/// resident anywhere in this actor`. That is monotonic over every set of
/// co-resident messages — the only set in which an order can be observed — and
/// restarts at 1 exactly when the actor is fully drained, when there is nothing
/// left to order against. It costs no counter word, so the size law
/// (`16 + sizeof(state) + Σ (hdr + N × (stamp + sizeof M))`) hides nothing.
///
/// `ck_older` folds "the lower LIVE stamp" (0 means none), `ck_tag` turns the
/// winning stamp back into the mailbox that holds it — stamps are unique per
/// actor, so exactly one does — and `ck_slot` / `ck_mp` / `ck_clear` are the
/// static per-mailbox chains the winning tag selects. All monomorphic: the
/// receive set is known at generation time, so there is no dynamic map, no
/// vtable and no indirect call.
fn emit_drain_fns(n: usize, out: &mut String) {
    let mailbox_fold = |op: &str, inner: &str| {
        let mut s = String::new();
        for i in 0..n {
            let _ = write!(s, "{op}({inner}(ck_mb_{i}(base)), ");
        }
        s.push('0');
        for _ in 0..n {
            s.push(')');
        }
        s
    };
    out.push_str(
        "fn ck_max(a: Int, b: Int) -> Int {\n  match a < b {\n    true  -> b\n    false -> a\n  }\n}\n\n\
         fn ck_older(a: Int, b: Int) -> Int {\n  match a == 0 {\n    true  -> b\n    false -> match b == 0 {\n      true  -> a\n      false -> match a < b {\n        true  -> a\n        false -> b\n      }\n    }\n  }\n}\n\n",
    );
    let _ = write!(
        out,
        "fn ck_clock(base: usize) -> Int {{\n  {high} + 1\n}}\n\n\
         fn ck_filled(base: usize) -> Int {{\n  {filled}\n}}\n\n\
         fn ck_low(base: usize) -> Int {{\n  {low}\n}}\n\n",
        high = mailbox_fold("ck_max", "Slots::high"),
        filled = sum_fold((0..n).map(|i| format!("Slots::filled(ck_mb_{i}(base))"))),
        low = mailbox_fold("ck_older", "Slots::low"),
    );
    // Which mailbox holds the winning stamp — a static chain, innermost first.
    out.push_str("fn ck_tag(base: usize, s: Int) -> Int {\n");
    for i in 0..n {
        let _ = write!(
            out,
            "  match Slots::low(ck_mb_{i}(base)) == s {{\n    true  -> {i}\n    false -> "
        );
    }
    out.push_str("0 - 1\n");
    for _ in 0..n {
        out.push_str("  }\n");
    }
    out.push_str("}\n\n");
    // Selecting a mailbox by a RUNTIME tag, without putting a may-raise call in
    // a `match` arm. LC10 sanctions a may-raise call in exactly three places —
    // a statement, a `let` initializer, a block tail — and a `match` arm is
    // none of them (there is nowhere to put the post-call check). So the arms
    // carry only WORDS: the selected mailbox's base address and its byte size,
    // one `match` each, which is also the raise-free one-word arm shape the
    // bootstrap `match` already lowers. `ck_sel` rebuilds the `Region` from the
    // two words, and every guarded `Slots` call then sits in a block tail.
    out.push_str("fn ck_mbo(base: usize, tag: Int) -> usize {\n  match tag {\n");
    for i in 0..n {
        let _ = writeln!(out, "    {i} -> ck_mb_{i}(base).offset");
    }
    out.push_str("    _ -> 0::usize\n  }\n}\n\n");
    out.push_str("fn ck_mbz(base: usize, tag: Int) -> Int {\n  match tag {\n");
    for i in 0..n {
        let _ = writeln!(out, "    {i} -> ck_mbb_{i}()");
    }
    out.push_str("    _ -> 0\n  }\n}\n\n");
    out.push_str(
        "fn ck_sel(base: usize, tag: Int) -> Region {\n  \
         let o = ck_mbo(base, tag);\n  \
         let z = ck_mbz(base, tag);\n  \
         Region { offset: o, size: z::usize }\n}\n\n\
         fn ck_slot(base: usize, tag: Int, s: Int) -> Int {\n  \
         Slots::find(ck_sel(base, tag), s)\n}\n\n\
         fn ck_mp(base: usize, tag: Int, slot: Int) -> usize {\n  \
         Slots::addr(ck_sel(base, tag), slot)\n}\n\n\
         fn ck_clear(base: usize, tag: Int, slot: Int) -> Int {\n  \
         Slots::clear(ck_sel(base, tag), slot)\n}\n\n\
         fn ck_run(base: usize, tag: Int, slot: Int) -> Int {\n  \
         Slots::run(ck_sel(base, tag), slot)\n}\n\n",
    );
    // The completion release (T10): the slot goes free only if the actor is
    // still alive. A handler may lawfully `stop()` the actor it belongs to,
    // and `stop` munmaps the whole region — so the liveness probe
    // (`peek_base`, which never raises and never dereferences) is what stands
    // between "mark this slot free" and a write into freed memory. The `if`
    // body is STATEMENT position, which is where LC10 sanctions a may-raise
    // call; a `match` arm would not be.
    out.push_str(
        "fn ck_done(cell: usize, id: ActorId, tag: Int, slot: Int) -> Int {\n  \
         let live = Supervisor::peek_base(cell, id);\n  \
         if live > 0 {\n    \
         ck_clear(live::usize, tag, slot);\n  \
         }\n  \
         0\n}\n\n",
    );
    let _ = write!(
        out,
        "fn ck_pending(cell: usize, id: ActorId) -> Int {{\n  match Supervisor::peek_base(cell, id) == 0 {{\n    true  -> 0\n    false -> ck_filled(Supervisor::base_of(cell, id))\n  }}\n}}\n\n\
         fn ck_drain(cell: usize, id: ActorId) -> Int {{\n  while<1024> ck_pending(cell, id) > 0 {{\n    ck_step(cell, id);\n  }}\n  0\n}}\n\n"
    );
}

/// Emit one `ck_send_<Msg>` per receive (the copy-in hand-off: `m` type-seated
/// `usize`, the byte-count placeholder width-seated to the message's ABI
/// width) plus the shared `ck_put` copy loop — claim a free slot in THAT
/// message's own mailbox, stage the message words off the source base, then
/// mark the slot with its arrival stamp (the mark IS the commit); bounded
/// `while<64>` (≤ 512-byte messages). Returns each message-type annotation's
/// byte range — the `TypeRef` every later seat for that message points at.
///
/// The full-mailbox hint is written HERE, per slot, because this is the only
/// place that knows both which `receive` the mailbox serves and what
/// `concurrency` it declared (T8's contract); `Slots.ck` owns the raise but
/// takes the sentence.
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
        let _ = write!(
            out,
            ") -> Unit {{\n  let base = Supervisor::must_base(cell, target);\n  \
             let mb = ck_mb_{i}(base);\n  \
             let slot = Slots::claim(mb, \"the `{leaf}` mailbox of this actor is full: \
             `receive<{leaf}>` declares `concurrency {n}`, and all {n} of its slots hold live \
             work. A mailbox never blocks and never allocates, so a send into a full one \
             crashes the system — declare a deeper `concurrency` on that receive slot, or \
             send fewer of this message before the actor drains\"::String<1024>);\n  \
             let stamp = ck_clock(base);\n  ck_put(",
            leaf = msg_leaf(&r.msg_text),
            n = r.concurrency,
        );
        let m_start = out.len();
        out.push('m');
        let m_arg = (m_start, out.len());
        out.push_str(", mb, slot, stamp, ");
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
        ", mb: Region, slot: Int, stamp: Int, bytes: usize) -> Int {\n  \
         let srcr = Region { offset: src, size: bytes };\n  \
         let total = bytes::Int;\n  \
         let mut w: Int = 0;\n  \
         let mut off: Int = 0;\n  \
         while<64> off < total {\n    \
         let a = Floor::address_at(srcr, off::usize);\n    \
         Slots::stage(mb, slot, w, Floor::load::<Int>(a));\n    \
         w with mut w + 1;\n    \
         off with mut off + 8;\n  \
         }\n  \
         Slots::mark(mb, slot, stamp);\n  \
         0\n}\n\n",
    );
    for seat in &mut marks.type_seats[first_type_seat..] {
        seat.type_ref = src_ann;
    }
    msg_anns
}

/// `ck_step` — take the GLOBALLY OLDEST message across the actor's mailboxes
/// (the lowest arrival stamp, T11/D5), read its payload address in place, free
/// its slot, and dispatch over the instance's region.
///
/// The slot is marked RUNNING for the duration of the handler and freed after
/// it returns (T10/D3). Running is not a bookkeeping flourish: it is what keeps
/// an enqueue arriving mid-handler from allocating the very slot that handler
/// is reading its message out of, since the record IS the slot and the payload
/// is read in place. `free` skips running slots; `low` skips them too, so
/// nothing dispatches the same message twice.
///
/// The release afterwards is guarded, because a handler may lawfully `stop()`
/// the actor it belongs to and `stop` is the §3a hard kill (deregister +
/// munmap of the whole region, mailboxes included). `ck_done` therefore probes
/// the registry — `peek_base`, which neither raises nor dereferences — before
/// touching the slot: a stopped actor leaves its slot running in memory that no
/// longer exists, which is exactly nothing.
///
/// Honest scope: with a synchronous run-to-completion drain nothing else can
/// observe the running window — no second dispatch is in flight and (today)
/// nothing enqueues from inside a handler, so `running` and `free` differ only
/// for the duration of one call. The state is the right shape for when dispatch
/// CAN overlap, and it is not carrying machinery for that day.
///
/// The dispatch call's arg 0 (an FE-clean decoy literal) is release-marked to
/// the `base` local: the record IS the region.
fn emit_step_fn(name: &str, bindings: &[Binding], out: &mut String, marks: &mut Marks) {
    out.push_str("fn ck_step(cell: usize, id: ActorId) -> Int {\n  let ");
    let b_start = out.len();
    out.push_str("base");
    let binder = (b_start, out.len());
    out.push_str(
        " = Supervisor::base_of(cell, id);\n  \
         let stamp = ck_low(base);\n  \
         let tag = ck_tag(base, stamp);\n  \
         let slot = ck_slot(base, tag, stamp);\n  \
         let mp = ck_mp(base, tag, slot);\n  \
         ck_run(base, tag, slot);\n  ",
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
        "; // arg 0 is compiler-seated to `base` — the record IS the region (§6)\n  \
         ck_done(cell, id, tag, slot)\n}\n\n",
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
    concurrencies: &[u64],
    out: &mut String,
    marks: &mut Marks,
) {
    let registered = !concurrencies.is_empty();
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
    emit_ck_start(name, bindings, concurrencies, out, marks);
}

/// The free fn `ck_start(sup) -> ActorId` — the real lifecycle body (plan §5),
/// called by the generated `Actor::start` (root, `sup = 0`), the generated
/// `Spawn::spawn` (the one spawn law, `sup = h.id`) and the child-start
/// rewrite (`sup = c.sup`), each wrapping the id in an `ActorRef` at its own
/// site. `sup` is the Supervisor's address, passed as an ORDINARY ARGUMENT
/// (never a global cell) and stored into the record's compiler-appended `sup`
/// field so every later fn reaches it as `c.sup`. A REGISTERED actor acquires
/// record + every mailbox in ONE region (sized by `ck_mbbytes` — the Σ over the
/// receive set), installs each mailbox's two header words, runs `spawn`, registers the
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
    concurrencies: &[u64],
    out: &mut String,
    marks: &mut Marks,
) {
    let registered = !concurrencies.is_empty();
    let _ = writeln!(out, "fn ck_start(sup: usize) -> ActorId {{");
    if registered {
        let _ = writeln!(out, "  let ckrb = ck_mbbytes();");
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
    // One `Slots::install` per receive fn: each mailbox's two header words —
    // its declared `concurrency` and its own message's slot width. The slot
    // words themselves start FREE for nothing, because a fresh mapping is
    // zeroed. Written before `ActorSpawn::spawn`, so a `spawn` body that sends
    // finds installed mailboxes.
    for (i, n) in concurrencies.iter().enumerate() {
        let _ = writeln!(
            out,
            "  Slots::install(ck_mb_{i}(region), {n}, ck_blk_{i}());"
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
/// mailboxes behind the record, so the freed size re-derives them via
/// `ck_mbbytes` — the same Σ `ck_start` reserved.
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
        out.push_str("    let ckrb = ck_mbbytes();\n");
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
