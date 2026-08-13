//! The driver-settled **test-floor facts** the pass consumes (FS-test) — the
//! special-form channel beside [`super::arena_facts`], for the CkLang test
//! floor (`Test.ck` / `Assert.ck`, `docs/testing.md`).
//!
//! Four operations of the test floor cannot be spelled in the surface (no
//! mutable globals; the cell IS the mutable word — the [`crate::arena_cell`] /
//! [`crate::raise_cell`] situation):
//!
//! - `Test::arm(head, entries)` → two stores into the test cell
//!   ([`crate::test_cell`], the test cell's [`crate::floor_ir::ExprKind::CellBase`]);
//! - `Test::head()` / `Test::entries()` → a cell-word load each;
//! - `Test::disarm()` → two zero stores into the cell.
//!
//! Each is declared `= intrinsic` in the live stdlib and desugared **by the
//! pass** at its call sites ([`super::test_lower`]) — the documented
//! special-form precedent (`Alloc` → `Call(Arena::alloc)`). The DRIVER locates
//! the `FnId`s in the live stdlib's `Test` module (the seam condition is the
//! closure shipping the live test floor) and threads them into
//! [`crate::lower_body_full`]; `ck_lower` only *reads* the table. The inert
//! default leaves every call an ordinary `Call` — which codegen then rejects
//! honestly (no floor symbol backs the pair).
//!
//! These four are the whole of the condemned-compound allow-list
//! (`ck_driver/tests/architecture/floor.rs` `CONDEMNED_COMPOUNDS`): a ratchet
//! that only tightens. The `intrinsic.call_indirect` floor opcode was expected
//! to retire them and did not — landing the real body dispatch made this table
//! load-bearing instead, because the cell is now the only channel from an
//! `Assert::check` inside a dispatched body back to the running test's regions.
//! The evidence and the real owning slice are recorded beside
//! `CONDEMNED_COMPOUNDS`.

use ck_hir::FnId;

/// Which FS-test special form a located test-floor fn call desugars to (see
/// the module docs for the four shapes).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TestForm {
    /// `Test::arm(head, entries)` — store both regions into the test cell.
    Arm,
    /// `Test::head()` — load the head-region word of the test cell.
    Head,
    /// `Test::entries()` — load the entries-region word of the test cell.
    Entries,
    /// `Test::disarm()` — clear both test-cell words.
    Disarm,
}

/// The driver-settled FS-test special-form targets for one body (see the
/// module docs). Inert ([`None`]s) on every path without the live test floor.
#[derive(Debug, Default, Clone, Copy)]
pub struct TestFacts {
    arm: Option<FnId>,
    head: Option<FnId>,
    entries: Option<FnId>,
    disarm: Option<FnId>,
}

impl TestFacts {
    /// An inert table — test-floor calls stay ordinary `Call`s.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An armed table: the four located test-cell `FnId`s, as
    /// `(arm, head, entries, disarm)`.
    #[must_use]
    pub fn armed(cell: (FnId, FnId, FnId, FnId)) -> Self {
        let (arm, head, entries, disarm) = cell;
        Self {
            arm: Some(arm),
            head: Some(head),
            entries: Some(entries),
            disarm: Some(disarm),
        }
    }

    /// The special form a callee [`FnId`] names, if the table is armed for it.
    #[must_use]
    pub fn form(&self, callee: FnId) -> Option<TestForm> {
        let table = [
            (self.arm, TestForm::Arm),
            (self.head, TestForm::Head),
            (self.entries, TestForm::Entries),
            (self.disarm, TestForm::Disarm),
        ];
        table
            .into_iter()
            .find_map(|(id, form)| (id == Some(callee)).then_some(form))
    }
}
