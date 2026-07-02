//! The driver-settled **supervisor facts** the pass consumes (`FS7a`) — the
//! special-form channel beside [`super::arena_facts`]'s alloc-retarget one.
//!
//! `Supervisor.ck` is real CkLang, but three of its operations cannot be
//! spelled in the surface: calling a compiled behavior **through a function
//! pointer** (LC8's fn-typed values do not exist yet — the handle rides an
//! opaque `Int` param), and writing the current-arena cell (there are no
//! mutable globals in the surface — [`crate::arena_cell`]). Each is declared
//! `= intrinsic` in `Supervisor.ck` and desugared **by the pass** at its call
//! sites ([`super::supervisor_lower`]) — the documented special-form
//! precedent set by `Alloc` → `Call(Arena::alloc)` (FS5-Arena):
//!
//! - `Supervisor::dispatch(behavior)` → `CallIndirect(behavior, () -> Unit)`
//!   plus the LC10 post-call raise check (a behavior may raise);
//! - `Supervisor::adopt(region)` → `Store(ArenaSlot, region)`;
//! - `Supervisor::evict()` → `Store(ArenaSlot, 0)`.
//!
//! The DRIVER locates the three `FnId`s in the live stdlib's `Supervisor`
//! module (absent from `stdlib_old`, so every libc path lowers bit-identically)
//! and threads them into [`crate::lower_body_full`]; `ck_lower` only *reads*
//! the table. The inert default leaves every call an ordinary `Call` — which
//! codegen then rejects honestly (no floor symbol backs the pair).

use ck_hir::FnId;

/// Which `FS7a` special form a located `Supervisor` fn call desugars to (see
/// the module docs for the three shapes).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SupervisorForm {
    /// `dispatch(behavior)` — call the compiled behavior through its pointer.
    Dispatch,
    /// `adopt(region)` — store the region base into the current-arena cell.
    Adopt,
    /// `evict()` — clear the current-arena cell.
    Evict,
}

/// The driver-settled `FS7a` special-form targets for one body (see the module
/// docs). Inert ([`None`]s) on every path without the live `Supervisor.ck`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SupervisorFacts {
    dispatch: Option<FnId>,
    adopt: Option<FnId>,
    evict: Option<FnId>,
}

impl SupervisorFacts {
    /// An inert table — `Supervisor` calls stay ordinary `Call`s.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An armed table: the three located special-form `FnId`s.
    #[must_use]
    pub fn armed(dispatch: FnId, adopt: FnId, evict: FnId) -> Self {
        Self {
            dispatch: Some(dispatch),
            adopt: Some(adopt),
            evict: Some(evict),
        }
    }

    /// The special form a callee [`FnId`] names, if the table is armed for it.
    #[must_use]
    pub fn form(&self, callee: FnId) -> Option<SupervisorForm> {
        if self.dispatch == Some(callee) {
            Some(SupervisorForm::Dispatch)
        } else if self.adopt == Some(callee) {
            Some(SupervisorForm::Adopt)
        } else if self.evict == Some(callee) {
            Some(SupervisorForm::Evict)
        } else {
            None
        }
    }
}
