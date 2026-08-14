//! The **kill half** of the generated lifecycle (`plan_actor_state.md` §3a) —
//! the two ways an actor's life ENDS, and the author's `despawn` slot they
//! both run first. Split from [`super::lifecycle`] for the R3 file-LoC cap
//! that file sat at when placement (owner ruling #43) gave the hard kill a
//! second shape.
//!
//! There are exactly two, and the difference is where the region came from:
//!
//! - a region the start ACQUIRED is released — `ck_settle`'s transient end for
//!   a receive-less actor below a supervisor, and `stop`'s `Floor::munmap` for
//!   a registered one;
//! - a region the compiler PLACED is not. A declared roster instance's region
//!   is a field of the program plex, so it exists for the program's life
//!   (owner ruling #17: "if an actor CAN start, its memory already exists") and
//!   the kill is the DEREGISTRATION alone. The registry stays the liveness
//!   truth — a send to a killed instance raises `Registry::Gone` exactly as
//!   before — and the footprint does not move, because the footprint was always
//!   the maximum.

use std::fmt::Write as _;

use super::{FnParts, Marks, ReleaseSeat};

/// The receive-less actor's end-of-start settlement — the topology fact as a
/// VALUE, one uniform text for every receive-less actor: started as the ROOT
/// (`sup == 0`, the Supervisor seat — nothing above to register into, nothing
/// that outlives it to free it) the instance persists and its id IS its region
/// address; below a supervisor it is transient (§3a — no receive set, so
/// nothing can ever address it) and its region ends with its spawn. The
/// munmap lives in its own fn so the raise-free `match` arms stay one word
/// each (the bootstrap match shape); its arg 0 is release-seated to the
/// `region` parameter (the proven param-binder seat — the stop fn's `c`).
pub(super) fn emit_ck_settle(name: &str, out: &mut String, marks: &mut Marks) {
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

/// `Actor::stop` — the §3a hard kill: run the author's `despawn`, release the
/// drive's tick registration, deregister by the header id (reaching the
/// registry base as `c.sup`, no global cell), then free the one region (state +
/// mailbox together; never a drain). A registered actor's region carries the
/// mailboxes behind the record, so the freed size re-derives them via
/// `ck_mbbytes` — the same Σ `ck_start` reserved.
///
/// The order is the only one that works: `despawn` is the author's last chance
/// to read the state, and the tick handle lives IN that state, so both run
/// while the region is still mapped. `plan_actor.md` §1b names this exact
/// sequence — the handle is stored in `state` and cleaned up in `despawn`.
pub(super) fn emit_stop_fn(name: &str, shape: (bool, bool), out: &mut String, marks: &mut Marks) {
    let (registered, placed) = shape;
    out.push_str("  fn stop(");
    let recv_start = out.len();
    out.push('c');
    let receiver_binder = (recv_start, out.len());
    let _ = writeln!(out, ": {name}) -> Unit {{");
    out.push_str(
        "    ck_despawn(c);   // the author's `despawn` slot — the last read of live state\n\
         \x20   ck_disarm(c.tick); // §1b: the handle lives in state, and dies with it\n\
         \x20   Supervisor::deregister(c.sup, c.id); // registry base reached through the receiver (§3a/§4)\n",
    );
    if placed {
        // A DECLARED instance's region is a field of the program plex: the
        // program declared it, so it exists for the program's life (owner
        // ruling #17 — "if an actor CAN start, its memory already exists";
        // #43 — its location is a compile-time fact). The kill is therefore
        // the deregistration and nothing else: the registry stays the liveness
        // truth (a send to this id raises `Registry::Gone` exactly as before),
        // and the footprint is unchanged because the footprint was always the
        // maximum. Nothing is zeroed — a re-start seats the record over the
        // field again and the field defaults write every word they own.
        out.push_str("  }\n");
        return;
    }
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

/// The author's `despawn` slot as a plain module-level fn, called by the
/// generated `Actor::stop` before anything is released (`plan_actor.md` §1b:
/// "`fn despawn() { /* cleanup the tickHandle */ }`"). Emitted for EVERY actor
/// — an actor that declares no `despawn` gets the empty body, so `stop` stays
/// one uniform text with no branch on whether the author wrote the slot.
///
/// It is a free fn rather than a trait method because nothing generic
/// dispatches it: `stop` is generated in the same expansion, on the same page,
/// and calls it by name. A trait would be a coherence row with exactly one impl
/// and exactly one caller.
pub(super) fn emit_despawn_fn(
    name: &str,
    despawn: Option<(&FnParts<'_>, String)>,
    out: &mut String,
    marks: &mut Marks,
) {
    match despawn {
        Some((parts, body)) => {
            out.push_str("fn ");
            // The whole name token is marked, so a diagnostic inside this body
            // is carried back to the source the AUTHOR wrote (`Expansions`
            // keys on the token's first byte).
            marks.authored_fn(out, "ck_despawn");
            out.push('(');
            super::members::receiver_param(out, marks, name);
            let rest = parts.params_text.trim();
            if !rest.is_empty() {
                let _ = write!(out, ", {rest}");
            }
            let _ = write!(out, ") {} ", parts.tail_text);
            out.push_str(&body);
            out.push_str("\n\n");
        }
        None => {
            let _ = writeln!(out, "fn ck_despawn(c: {name}) -> Unit {{}}\n");
        }
    }
}
