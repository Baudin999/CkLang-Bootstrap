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
//! fn ck_op_bump(n: Int) -> Unit {
//!   let live = Supervisor::must_base(0::usize, 0::usize); // both PLACEMENT/const-seated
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
//! # Where the three words come from — all compile-time facts (owner ruling #47)
//!
//! There is **no caller context left**. The forwarder took a `host` parameter
//! for exactly one reason — reading the caller's `c.sup` to reach the
//! Supervisor — and #47 removed the reason: the Supervisor is an actor and
//! nothing is special, so the boot PLACES it like every declared instance and
//! its cell is a constant too. The `host` parameter, the `ck_sup` reader and
//! the two header offsets it spelled are gone with it, and a free `fn` calls a
//! placed provider's stateful operation exactly as an actor body does — not
//! because ambient state came back, but because it SENDS to a declared instance
//! whose location derives from the program's own text.
//!
//! - **the cell** (arg 0 of `must_base`): a PLACEMENT seat on the ROOT's field
//!   — the Supervisor the boot started before the roster, at plex offset 0
//!   (`ck_load::desugar::boot`). It is the same word `c.sup` used to carry,
//!   read off the compiler's own placement instead of out of a running frame.
//! - **the address** (`base`): once the instance is DECLARED, where it lives
//!   is a compile-time fact (owner ruling #43) — a field of the program plex,
//!   at an offset the record law computed. So `base` carries a PLACEMENT seat
//!   and lowers to that constant, and the registry read above it stays exactly
//!   where it was, for exactly what it is: the LIVENESS truth. A kill
//!   deregisters, so `must_base` still raises `Registry::Gone` for a stopped
//!   instance and the trap law is untouched — what stops being a runtime
//!   question is only WHERE, never WHETHER.
//! - **the id** (`0::usize`): a const seat the driver settles to the actor's
//!   **roster position** (#38 — `crate::program::Roster::instance_binding`).
//!
//! None of the three placeholders survives into a program that is allowed to
//! link. A roster that does not bind exactly one registered instance is
//! E0504/E0505 at the call site; a bound instance the compiler cannot place is
//! E0761 at its roster line; and a stateful operation whose provider placement
//! does not reach the call is **E0508** (`ck_driver::dispatch`). The
//! pre-placement fail-safe — "un-seated, the alias is the registry base" — has
//! RETIRED with `host`: there is no un-seated reading of a cell nobody passed,
//! so the refusal carries what the fallback used to.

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

/// Emit the forwarder pair for every stateful handler of a PROVIDER actor, and
/// report which operations they serve.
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
    out.push_str(
        "// ck-generated provider forwarders (owner rulings #37(b)/#47): a stateful\n\
         // provider operation resolves its instance from the PROGRAM'S OWN TEXT — the\n\
         // Supervisor's placed cell, the actor's placed field and its roster position,\n\
         // all three settled by the compiler. No caller context, no ambient cell, no\n\
         // runtime search.\n",
    );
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

    // The entry point the provider table binds the operation to — the operation's
    // OWN signature, nothing prepended (#47: the forwarder takes no caller
    // context). `must_base` may raise (`Registry::Gone` for a stopped instance),
    // so it sits in a `let` initializer — LC10's shape, as `ck_send_*` uses.
    let _ = write!(
        out,
        "fn ck_op_{op}({declared}) {ret} {{\n  let live = Supervisor::must_base("
    );
    let sup_start = out.len();
    out.push_str("0::usize");
    seats.sup.push((sup_start, out.len()));
    out.push_str(", ");
    let seat_start = out.len();
    out.push_str("0::usize");
    seats.instance.push((seat_start, out.len()));
    out.push_str("); // cell PLACEMENT-seated to the root Supervisor's field (#47); id const-seated to this actor's roster position (#38)\n  let ");
    let b_start = out.len();
    out.push_str("base");
    let binder = (b_start, out.len());
    out.push_str(" = ");
    let place_start = out.len();
    out.push_str("live");
    seats.placement.push((place_start, out.len()));
    out.push_str("; // PLACEMENT-seated to this instance's field in the program plex (#43)\n  ");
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
