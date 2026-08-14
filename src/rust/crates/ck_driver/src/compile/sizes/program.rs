//! The **program-level** half of `ckc sizes`: bytes the program reserves that
//! belong to no actor's region.
//!
//! Two such terms exist: the **timer table** — the single zero-initialized
//! program cell `ck_codegen`'s tick module appends a row to on every
//! `Floor::tick` registration — and the **program plex**, the composed region
//! every DECLARED roster instance is a field of (owner ruling #43).
//!
//! The plex is program-level for the same reason the table is: it belongs to no
//! one actor. But it is not an overhead term — it IS the actors, placed. The
//! rows below it are the same per-actor Σ this query reports beside each
//! `actor` declaration, in the roster's own order, with each field's offset
//! read off the running total (`compile::placement`); the plex's value is their
//! sum, which is `CLAUDE.md` §4's `program_size = Σ actors`. Nothing here
//! computes a byte: it renders what the placement already folded.
//!
//! # Why it is program-level and not per-actor
//!
//! `plan_actor.md` §1a used to list `timer_table.capacity × stride` inside
//! `actor_region`. What is built is one table for the WHOLE program: an actor
//! holds one *row* (its own registration), and every actor's row lives in the
//! same cell. Folding a whole table into each actor would multiply one static
//! cell by the actor count and would inflate the very number `--mem` gates
//! against that actor's measured arena high-water — the table is not in the
//! actor's arena at all. So the term is reported here, once, beside the files,
//! and `ck_types::arena_size` keeps its per-actor fold (`state + call stack +
//! mailbox`) untouched. §1a is corrected to match.
//!
//! # The size is not restated here
//!
//! [`ck_codegen::tick`] is the one store of the geometry the emitter
//! writes; this module reports it. A change to the capacity or the row width
//! moves this line with no edit here.
//!
//! # A program with no registration does not pay
//!
//! The cell is *asked for* by the registration emit, so a program with no tick
//! site never declares the symbol and never spends the bytes. The query mirrors
//! that exactly: the node exists only when some app body names the grain.
//!
//! # The direction of the approximation
//!
//! This query sees every fn the app declares; codegen emits only the reachable
//! ones. A `Floor::tick` in a body nothing calls therefore reports a table the
//! emitted object would not declare. That is the conservative direction — the
//! calculated size over-states, never under-states — which is the direction
//! every other honesty rule in this query already rounds.

use ck_codegen::{IntrinsicTargets, tick};
use ck_hir::{ItemRef, Resolution};
use ck_resolve::ResolvedModule;

use crate::compile::placement::ProgramPlex;
use crate::query::{Node, kind};

/// The program-level line's label — named so a reader can tell it from any
/// actor's region at a glance.
const TIMER_TABLE: &str = "timer table (program-wide)";

/// The placed-roster line's label.
const PROGRAM_PLEX: &str = "program plex (declared instances)";

/// Whether any body in this module registers the recurring tick.
///
/// The test is the callee's **registered opcode identity**
/// ([`IntrinsicTargets::is_tick`]), the same one codegen's call lowering uses —
/// never a match on the spelling `Floor::tick`.
pub(super) fn registers_tick(resolved: &ResolvedModule, intrinsics: &IntrinsicTargets) -> bool {
    resolved.bodies.iter().any(|b| {
        b.resolutions
            .values()
            .any(|r| matches!(r, Resolution::Item(ItemRef::Fn(f)) if intrinsics.is_tick(*f)))
    })
}

/// The program-level node, or `None` when the program registers no tick and so
/// declares no table.
pub(super) fn node(registers_tick: bool) -> Option<Node> {
    if !registers_tick {
        return None;
    }
    let rows = u64::from(tick::CAPACITY);
    let stride = u64::from(tick::ROW_BYTES);
    let header = u64::from(tick::HEADER_BYTES);
    let mut node = Node::new(kind::REGION, TIMER_TABLE)
        .with_value(super::bytes_value(u64::from(tick::TABLE_BYTES)));
    node.push(
        Node::new(kind::REGION, format!("{rows} rows x {stride} B"))
            .with_value(super::bytes_value(rows * stride)),
    );
    node.push(
        Node::new(kind::REGION, "header (count + pad)").with_value(super::bytes_value(header)),
    );
    node.push(Node::new(
        kind::NOTE,
        format!(
            "one row per live `Floor::tick` registration, shared by every actor; \
             the {}th traps rather than overwrite a live row",
            rows + 1
        ),
    ));
    Some(node)
}

/// The program plex's node — one child per declared instance, in roster order,
/// each stating the field's offset and its own Σ. `None` when the program
/// declares no registered instance: there is then no plex, no symbol and no
/// bytes (owner ruling #34's opt-in law).
///
/// The parent's value is Σ over the rows, which is the whole point of the
/// report: a reader can add the children up and get the number the compiler
/// reserved (owner ruling #25 — computed, never asserted).
pub(super) fn plex_node(plex: &ProgramPlex) -> Option<Node> {
    if plex.is_empty() {
        return None;
    }
    let mut node =
        Node::new(kind::REGION, PROGRAM_PLEX).with_value(super::bytes_value(plex.plex_bytes()));
    for instance in &plex.instances {
        node.push(
            Node::new(
                kind::REGION,
                format!(
                    "{path} #{id} @ {offset} B",
                    path = instance.path,
                    id = instance.id,
                    offset = instance.offset
                ),
            )
            .with_value(super::bytes_value(instance.bytes)),
        );
    }
    node.push(Node::new(
        kind::NOTE,
        "the roster is a record and these are its fields: each address is the sum of the \
         sizes declared before it, computed at compile time (owner ruling #43). The slots \
         exist for the program's life — a kill deregisters, it does not release",
    ));
    Some(node)
}
