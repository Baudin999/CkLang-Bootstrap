//! The **provider forwarders** — the call surface of a stateful actor provider
//! (owner ruling #37(b), 2026-08-13).
//!
//! ```text
//! actor Counter provides Tally { let mut hits: Int = 0
//!                                fn bump(n: Int) -> Unit { hits with mut (hits + n) } }
//! ```
//!
//! `bump` reaches actor state, so the receiver analysis emits it as a
//! `CounterOps` trait method with a trailing `c: Counter` — not a module item,
//! therefore not an operation the provider table can find, therefore **E0507**
//! at the clause and **E0503** at every call. This module closes that: it emits
//! a module-scope `fn` per stateful handler that RESOLVES THE INSTANCE and then
//! calls the handler, and the provider table registers the operation against
//! that fn instead.
//!
//! # The two fns, and why there are two
//!
//! ```text
//! fn ck_op_bump(host: usize, n: Int) -> Unit {
//!   let live = Supervisor::must_base(ck_sup(host), 0::usize);
//!   let base = live;                // PLACEMENT-seated (#43) to a constant
//!   ck_ins_bump(Counter { … }, n)   // arg 0 release-seated to `base`
//! }
//!
//! fn ck_ins_bump(c: Counter, n: Int) -> Unit { CounterOps::bump(n, c) }
//! ```
//!
//! The split is forced by the seat channel, not by taste. "This record IS that
//! region" is spelled by a **release seat**, which rewrites a call's **arg 0**
//! to a marked local's base word — and a per-actor `Ops` method carries its
//! receiver LAST (E0730's trailing-`T` law). So the forwarder hands the
//! receiver to an arg-0-shaped free fn, which re-presents it in trailing
//! position. That is exactly the `ck_step` → `ck_dispatch` → `ck_recv_i` shape
//! the drain already uses, one fn shorter.
//!
//! The alternative — seating the record LITERAL over the instance base (a
//! region seat) — is not available and must not be tried: a seated literal
//! still runs its field initializers into the seated base
//! (`ck_lower::lower::record_seed::ctor_base` + `record_lower`'s field stores),
//! which is exactly right in `ck_start` (that is how a fresh region is
//! initialized) and a silent state WIPE here, where the region is live. The
//! decoy literal below is never evaluated at all: the seat replaces arg 0
//! before any of it is lowered.
//!
//! # Where the two words come from — both compile-time facts
//!
//! - **the cell** (`host`): the CALLER's own receiver, threaded in at lowering
//!   from the receiver-binder mark [`super::members::receiver_param`] wrote
//!   ("a stateful provider operation needs an instance receiver; receiver
//!   context exists inside the actor substrate" — #37(b), refused as **E0508**
//!   where there is none). `ck_sup` reads its `sup` header word: nothing
//!   ambient, nothing global, no runtime search.
//! - **the address** (`base`): once the instance is DECLARED, where it lives
//!   is a compile-time fact (owner ruling #43) — a field of the program plex,
//!   at an offset the record law computed. So `base` carries a PLACEMENT seat
//!   and lowers to that constant, and the registry read above it stays exactly
//!   where it was, for exactly what it is: the LIVENESS truth. A kill
//!   deregisters, so `must_base` still raises `Registry::Gone` for a stopped
//!   instance and the trap law is untouched — what stops being a runtime
//!   question is only WHERE, never WHETHER. Un-seated (no roster placement)
//!   the alias is the registry base, i.e. byte-for-byte the old lowering.
//! - **the id** (`0::usize`): a const seat the driver settles to the actor's
//!   **roster position** (#38 — `crate::program::Roster::instance_binding`).
//!   The placeholder never survives into a program that is allowed to link: a
//!   roster that does not bind exactly one registered instance is E0504/E0505
//!   at the call site, and an operation nothing calls is never reached.

use std::fmt::Write as _;

use super::provides::{ForwarderSeats, ReceiverOp};
use super::{Binding, FnParts, Marks, ReleaseSeat, params};

/// Record one `actor Name provides Effect` head AND emit the call surface it
/// needs: a forwarder pair per state-reaching handler, then the side-table row
/// the provider pass binds through.
///
/// The two happen together because the row's contents ARE what the emission
/// produced — which operations got a forwarder, and where their id placeholders
/// landed. Splitting them would mean deriving the same answer twice.
pub(super) fn provide(
    head: (&str, String, (usize, usize), bool),
    bindings: &[Binding],
    helpers: &[(FnParts<'_>, &ck_syntax::SyntaxNode)],
    cx: &super::TouchCx,
    out: &mut String,
    marks: &mut Marks,
) {
    let (name, effect, record_span, registered) = head;
    let stateful: Vec<&FnParts<'_>> = helpers
        .iter()
        .map(|(parts, _)| parts)
        .filter(|parts| cx.takes_c(&parts.name))
        .collect();
    let mut seats = ForwarderSeats::default();
    let ops = emit_forwarders(name, bindings, &stateful, out, marks, &mut seats);
    marks.actor_provides.push(super::provides::row(
        name,
        effect,
        record_span,
        registered,
        ops,
        seats,
    ));
}

/// Emit the forwarder pair for every stateful handler of a PROVIDER actor,
/// plus the one `sup` reader they share, and report which operations they
/// serve.
///
/// `instance_seats` collects the `0::usize` id placeholders — all of this
/// actor's, because they all take the same roster id.
///
/// A handler whose parameter list cannot be read by name ([`params::names`])
/// gets NO forwarder, and therefore keeps the honest E0507/E0503 refusal it
/// has today rather than a forwarder spliced from a guessed name.
fn emit_forwarders(
    name: &str,
    bindings: &[Binding],
    stateful: &[&FnParts<'_>],
    out: &mut String,
    marks: &mut Marks,
    seats: &mut ForwarderSeats,
) -> Vec<ReceiverOp> {
    let readable: Vec<(&FnParts<'_>, Vec<&str>)> = stateful
        .iter()
        .filter_map(|p| params::names(p.params_text).map(|args| (*p, args)))
        .collect();
    if readable.is_empty() {
        return Vec::new();
    }
    emit_sup_reader(out);
    let mut rows = Vec::with_capacity(readable.len());
    for (parts, args) in readable {
        emit_one(name, bindings, parts, &args, out, marks, seats);
        rows.push(ReceiverOp {
            op: parts.name.clone(),
            forwarder: format!("ck_op_{}", parts.name),
        });
    }
    rows
}

/// The caller's Supervisor cell, read off its record's `sup` header word.
///
/// Every actor's record carries the compiler-appended header in one fixed order
/// (§6: `id`, `sup`, `tick`, then the actor's own bindings) — the same layout
/// `Supervisor.ck` addresses its own registry state by and `drive.rs` reads the
/// tick handle out of (`ck_hoff`). `host` is the CALLER's record base, whose
/// type this page does not know, so `c.sup` is spelled at the word level
/// exactly as those two do. The two offsets are written ONCE each, here.
fn emit_sup_reader(out: &mut String) {
    out.push_str(
        "// ck-generated provider forwarders (owner ruling #37(b)): a stateful provider\n\
         // operation resolves its instance through the CALLER's receiver — no ambient\n\
         // cell, no runtime search. These two offsets are the compiler-appended actor\n\
         // header, per the record layout law (§6: id, sup, tick, then the bindings) —\n\
         // the same layout `Supervisor.ck` and the drive's `ck_hoff` address by.\n\
         fn ck_soff() -> usize = 8::usize\n\n\
         fn ck_hdrz() -> usize = 24::usize\n\n\
         // `c.sup`, spelled for a receiver whose type this page does not know.\n\
         fn ck_sup(host: usize) -> usize {\n  \
         Floor::load::<usize>(Floor::address_at(Region { offset: host, size: ck_hdrz() }, ck_soff()))\n\
         }\n\n",
    );
}

/// One handler's forwarder pair.
fn emit_one(
    name: &str,
    bindings: &[Binding],
    parts: &FnParts<'_>,
    args: &[&str],
    out: &mut String,
    marks: &mut Marks,
    seats: &mut ForwarderSeats,
) {
    let op = &parts.name;
    let ret = parts.ret_text.trim();
    let unit = ret == "-> Unit";
    let declared = parts.params_text.trim();
    let comma = if declared.is_empty() { "" } else { ", " };
    let passed = args.join(", ");

    // The entry point the provider table binds the operation to. `must_base`
    // may raise (`Registry::Gone` for a stopped instance), so it sits in a
    // `let` initializer — LC10's shape, the same one `ck_send_*` uses.
    let _ = write!(
        out,
        "fn ck_op_{op}(host: usize{comma}{declared}) {ret} {{\n  let live = Supervisor::must_base(ck_sup(host), "
    );
    let seat_start = out.len();
    out.push_str("0::usize");
    seats.instance.push((seat_start, out.len()));
    out.push_str("); // id const-seated to this actor's roster position (#38)\n  let ");
    let b_start = out.len();
    out.push_str("base");
    let binder = (b_start, out.len());
    out.push_str(" = ");
    let place_start = out.len();
    out.push_str("live");
    seats.placement.push((place_start, out.len()));
    out.push_str("; // PLACEMENT-seated to this instance's field in the program plex (#43); un-seated it is the registry base, unchanged\n  ");
    let call_start = out.len();
    let _ = write!(
        out,
        "ck_ins_{op}({literal}{comma}{passed})",
        literal = super::lifecycle::record_literal(name, "0::usize", bindings),
    );
    marks.releases.push(ReleaseSeat {
        call: (call_start, out.len()),
        receiver_binder: binder,
    });
    out.push_str(if unit { ";" } else { "" });
    out.push_str(" // arg 0 is compiler-seated to `base` — the record IS the region (§6)\n}\n\n");

    // The arg-0-shaped hop: it exists so the release seat has an arg 0 to
    // rewrite, and re-presents the receiver in the trailing position E0730
    // requires of a per-actor `Ops` method.
    let recv_comma = if passed.is_empty() { "" } else { ", " };
    let _ = write!(
        out,
        "fn ck_ins_{op}(c: {name}{comma}{declared}) {ret} {{\n  \
         {name}Ops::{op}({passed}{recv_comma}c)"
    );
    out.push_str(if unit { ";\n}\n\n" } else { "\n}\n\n" });
}
