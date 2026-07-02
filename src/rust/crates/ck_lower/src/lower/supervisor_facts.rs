//! The driver-settled **supervisor facts** the pass consumes (`FS7a`/`FS7b`) —
//! the special-form channel beside [`super::arena_facts`]'s alloc-retarget one.
//!
//! `Supervisor.ck` is real CkLang, but four of its operations cannot be
//! spelled in the surface: calling a compiled behavior **through a function
//! pointer** (LC8's fn-typed values do not exist yet — the handle rides an
//! opaque `Int` param), writing the current-arena cell (there are no mutable
//! globals in the surface — [`crate::arena_cell`]), and reading the raise
//! cell ([`crate::raise_cell`] — the `FS7b` teardown distinguishes a crash
//! exit from a normal one by the pending tag, and reads the raise site's span
//! words for the `ActorCrashed` event). Each is declared `= intrinsic` in
//! `Supervisor.ck` and desugared **by the pass** at its call sites
//! ([`super::supervisor_lower`]) — the documented special-form precedent set
//! by `Alloc` → `Call(Arena::alloc)` (FS5-Arena):
//!
//! - `Supervisor::dispatch(behavior)` → `CallIndirect(behavior, () -> Unit)`
//!   plus the LC10 post-call raise check (a behavior may raise);
//! - `Supervisor::adopt(region)` → `Store(ArenaSlot, region)`;
//! - `Supervisor::evict()` → `Store(ArenaSlot, 0)`;
//! - `Supervisor::raise_word(offset)` → `Load(RaiseSlot, offset)` — `offset`
//!   must be a compile-time `Int` literal within the cell's layout.
//!
//! The DRIVER locates the four `FnId`s in the live stdlib's `Supervisor`
//! module (absent from `stdlib_old`, so every libc path lowers bit-identically)
//! and threads them into [`crate::lower_body_full`]; `ck_lower` only *reads*
//! the table. The inert default leaves every call an ordinary `Call` — which
//! codegen then rejects honestly (no floor symbol backs the pair).

use ck_hir::FnId;

/// Which `FS7a`/`FS7b` special form a located `Supervisor` fn call desugars to
/// (see the module docs for the four shapes).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SupervisorForm {
    /// `dispatch(behavior)` — call the compiled behavior through its pointer.
    Dispatch,
    /// `adopt(region)` — store the region base into the current-arena cell.
    Adopt,
    /// `evict()` — clear the current-arena cell.
    Evict,
    /// `raise_word(offset)` — load one word of the raise cell (`FS7b`: the
    /// pending tag at 0, the raise site's file/start/end at 40/48/56).
    RaiseWord,
}

/// The driver-settled `FS7a`/`FS7b` special-form targets for one body (see the
/// module docs). Inert ([`None`]s) on every path without the live
/// `Supervisor.ck`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SupervisorFacts {
    dispatch: Option<FnId>,
    adopt: Option<FnId>,
    evict: Option<FnId>,
    raise_word: Option<FnId>,
}

impl SupervisorFacts {
    /// An inert table — `Supervisor` calls stay ordinary `Call`s.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An armed table: the four located special-form `FnId`s.
    #[must_use]
    pub fn armed(dispatch: FnId, adopt: FnId, evict: FnId, raise_word: FnId) -> Self {
        Self {
            dispatch: Some(dispatch),
            adopt: Some(adopt),
            evict: Some(evict),
            raise_word: Some(raise_word),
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
        } else if self.raise_word == Some(callee) {
            Some(SupervisorForm::RaiseWord)
        } else {
            None
        }
    }
}
