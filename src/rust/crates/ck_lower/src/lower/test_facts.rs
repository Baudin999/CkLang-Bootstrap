//! The driver-settled **test-floor facts** the pass consumes (FS-test) — the
//! special-form channel beside [`super::supervisor_facts`], for the CkLang
//! test floor (`Test.ck` / `Assert.ck` / `Meta.ck`'s string helpers).
//!
//! Six operations of the test floor cannot be spelled in the surface — the
//! same reasons as the `FS7a` forms (no mutable globals, no `(ptr, len)`
//! projection of a `String`, no loop construct):
//!
//! - `Meta::append_str(region, offset, s)` → the LC4 CFG **byte-copy loop**
//!   (`Offset`/`Load(Byte)`/`Store`), copying `s`'s runtime bytes to
//!   `region + offset` — the String→region copy FS6/FS7b declared as residue;
//! - `Meta::str_len(s)` → the `(ptr, len)` pair's `len` word
//!   ([`crate::floor_ir::LetBinding::StrPair`]);
//! - `Test::arm(head, entries)` → two stores into the test cell
//!   ([`crate::test_cell`], [`crate::floor_ir::ExprKind::TestSlot`]);
//! - `Test::head()` / `Test::entries()` → a cell-word load each;
//! - `Test::disarm()` → two zero stores into the cell.
//!
//! Each is declared `= intrinsic` in the live stdlib and desugared **by the
//! pass** at its call sites ([`super::test_lower`]) — the documented
//! special-form precedent (`Alloc` → `Call(Arena::alloc)`, the `FS7a` forms).
//! The DRIVER locates the `FnId`s in the live stdlib's `Meta`/`Test` modules
//! (absent from `stdlib_old`, so every libc path lowers bit-identically) and
//! threads them into [`crate::lower_body_full`]; `ck_lower` only *reads* the
//! table. The inert default leaves every call an ordinary `Call` — which
//! codegen then rejects honestly (no floor symbol backs the pair).

use ck_hir::FnId;

/// Which FS-test special form a located test-floor fn call desugars to (see
/// the module docs for the six shapes).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TestForm {
    /// `Meta::append_str(region, offset, s)` — byte-copy `s` into the region.
    AppendStr,
    /// `Meta::str_len(s)` — the String value's length word.
    StrLen,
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
    append_str: Option<FnId>,
    str_len: Option<FnId>,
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

    /// An armed table: the six located special-form `FnId`s, as
    /// `(append_str, str_len)` + `(arm, head, entries, disarm)`.
    #[must_use]
    pub fn armed(meta: (FnId, FnId), cell: (FnId, FnId, FnId, FnId)) -> Self {
        let (append_str, str_len) = meta;
        let (arm, head, entries, disarm) = cell;
        Self {
            append_str: Some(append_str),
            str_len: Some(str_len),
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
            (self.append_str, TestForm::AppendStr),
            (self.str_len, TestForm::StrLen),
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
