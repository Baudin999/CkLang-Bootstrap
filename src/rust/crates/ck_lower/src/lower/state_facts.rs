//! The driver-settled **actor-state facts** the pass consumes (`MA3c-2a`) —
//! the state-field channel beside [`super::arena_facts`]' alloc channel.
//!
//! `docs/actors.md` · "State" / `docs/decisions/decisions-scheduler-model.md` · "The
//! scheduler is an actor": an actor's `state { field: T = default, … }` block
//! is the actor's persistent storage — the **post-state region** at the BASE
//! of the actor's arena bump space (one word per field at bytes
//! `16, 24, …`, declaration order; the per-dispatch arena reset law resets
//! the cursor to just past it). The DRIVER reads the layout off the actor
//! declaration and threads a per-body table into [`crate::lower_body_full`]:
//! each state field's item-scope [`LocalId`] mapped to its byte offset, plus
//! **where this body reaches the region**:
//!
//! - a `spawn` body reaches it through the **current-arena cell**
//!   ([`StateRegion::Cell`] — `Load(arena cell)`, the same read the FS5-Arena
//!   alloc retarget does; `Supervisor::run` adopted the region before the
//!   behavior ran);
//! - a hoisted `receive` handler reaches it through its **first ABI word**
//!   ([`StateRegion::Local`] — the `MA3c-1` two-word ABI's `state_region`
//!   parameter, bound on the never-user-read `sender` slot).
//!
//! An armed table makes the pass lower a bare state-field READ to a
//! `Load(region + offset)` and a `field with mut value` WRITE to the matching
//! `Store` — `Memory`-tier word ops over the region the ABI already carries;
//! the floor ISA is untouched. The inert default keeps the pre-slice honest
//! behaviors (a state reference stays whatever error its path raises today).

use ck_hir::LocalId;

/// Where a body reaches the actor's state region (see the module docs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateRegion {
    /// Through the current-arena cell (`Load(arena cell)`) — the `spawn` path.
    Cell,
    /// Through a body local — the hoisted `receive` handler's `state_region`
    /// ABI word (param 0, on the `sender` slot's [`LocalId`]).
    Local(LocalId),
}

/// The per-body actor-state table (see the module docs). Inert (default)
/// on every body that is not an actor `spawn` / `receive` body.
#[derive(Debug, Clone, Default)]
pub struct StateFacts {
    /// How this body reaches the region; `None` = inert.
    region: Option<StateRegion>,
    /// Each state field's item-scope local mapped to its byte offset within
    /// the actor's arena region (`16 + 8·i`, declaration order).
    offsets: Vec<(LocalId, u32)>,
}

impl StateFacts {
    /// An inert table — state references keep their pre-slice behavior.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An armed table: `offsets` maps each state field's item-scope local to
    /// its byte offset; `region` says how this body reaches the region base.
    #[must_use]
    pub fn armed(region: StateRegion, offsets: Vec<(LocalId, u32)>) -> Self {
        Self {
            region: Some(region),
            offsets,
        }
    }

    /// The byte offset of the state field bound at `local`, if this table is
    /// armed and `local` is a state field.
    #[must_use]
    pub fn offset_of(&self, local: LocalId) -> Option<u32> {
        self.region?;
        self.offsets
            .iter()
            .find(|(l, _)| *l == local)
            .map(|&(_, off)| off)
    }

    /// How an armed body reaches the region base; `None` when inert.
    #[must_use]
    pub fn region(&self) -> Option<StateRegion> {
        self.region
    }
}
