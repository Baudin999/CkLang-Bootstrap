//! **D1/D2 — the E0760 carrier ledger**, error-level like every rule in this
//! harness. `plan_determinism.md` §3 Stage U1; ruling #41's three clauses.
//!
//! The door refuses a program whose composed footprint carries an unbounded
//! component. It landed on a corpus that already had twelve such apps, and
//! `tests/corpus*` is positive-only — so #41 chose the drive-to-0 staging
//! applied per app (#13's law) over parking apps or holding the door. A listed
//! carrier is downgraded until the gap that causes it closes.
//!
//! That staging is only a migration if it actually ratchets, which is what
//! these two rules enforce:
//!
//!   D1: the carrier count is pinned at [`CARRIER_COUNT`] and may only SHRINK.
//!       Closing a gap lowers the number in the same commit; nothing may raise
//!       it, because **admission is closed** (clause 3) — a new app arriving
//!       with an unbounded footprint is refused by the door outright, never
//!       added here. A ratchet that admits new entries is a ceiling.
//!   D2: every carrier bears a non-empty justification naming the gap that
//!       retires it (clause 1). A carrier nobody can justify is not a carrier;
//!       it is an unproven program, and the door refuses it.
//!
//! There is no allow-list beyond the table itself, and the table is closed.

use ck_driver::door::CARRIERS;

/// How many apps the door currently downgrades. **Shrink-only.**
///
/// The twelve the door found when it landed, by the gap that retires them:
/// two lowering gaps (`ml_othello`, `lists`), the generic-instantiation gap
/// (`generic_id`, `generic_thread`, `generic_cross_module`,
/// `turbofish_two_surface`), and the test-substrate gap (`greeter`,
/// `greeter_two_tests`, `mock_dispatch`, `mock_mutate`, `mock_state`,
/// `mock_two_tests`).
///
/// Record list elements (2026-08-17): 12 → 11. `lists` retired — its gap was
/// `LowerError::ListLayout` on an indexed record element, and a record element's
/// read is now its strided address (`ck_lower::lower::list_slot`). Every body in
/// the app lowers, so its allocations are measurable and it left
/// `tests/sizes_pin/unbounded_inventory.txt` in the same commit.
///
/// `ml_othello` deleted (2026-08-17): 11 → 10, and this one is NOT a retired
/// gap. The owner deleted the app; the door shrank because the carrier's
/// subject stopped existing, not because the compiler learned anything.
/// `MixedArmValues` and `MutLocalShape` remain open with no corpus witness —
/// see the note where its `Carrier` stood in `ck_driver::door`. The count is
/// shrink-only either way, but the two reasons are not interchangeable and a
/// reader must not mistake this row for progress.
///
/// Codegen's mock-state tier deleted (2026-09-29, `redesign_lists.md` V1):
/// 10 → 5, and like `ml_othello` this is not a closed gap. The driver never
/// handed codegen a mock region, so no `test fn` reading mock state could run;
/// the tier and the unexecutable `test fn`s of `greeter`, `greeter_two_tests`,
/// `mock_mutate`, `mock_state` and `mock_two_tests` went together. Their
/// carriers had nothing left to carry. `mock_dispatch` keeps its test and its
/// row until the effect-mock wiring (#45).
const CARRIER_COUNT: usize = 5;

#[test]
fn d1_carrier_ledger_only_shrinks() {
    let found = CARRIERS.len();
    assert!(
        found <= CARRIER_COUNT,
        "the E0760 carrier ledger has {found} entries, but `CARRIER_COUNT` says \
         {CARRIER_COUNT} — entries were ADDED. Admission is CLOSED (ruling #41, \
         clause 3): a new app carrying an unbounded footprint is refused by the \
         door, never admitted here, or the ratchet is a ceiling. Bound the app \
         instead."
    );
    assert!(
        found >= CARRIER_COUNT,
        "the E0760 carrier ledger has {found} entries, but `CARRIER_COUNT` says \
         {CARRIER_COUNT} — a gap closed and an app now proves its footprint. \
         Lower `CARRIER_COUNT` to {found} in this commit and name the retired gap \
         in the message; that is the ratchet ratcheting."
    );
}

#[test]
fn d2_every_carrier_names_the_gap_that_retires_it() {
    for c in CARRIERS {
        assert!(
            !c.app.trim().is_empty(),
            "a carrier entry has no app name — the key is how the door finds it"
        );
        assert!(
            c.why.trim().len() >= 40,
            "carrier `{}` has no real justification ({:?}). Ruling #41 clause 1: \
             every entry names the gap that retires it, specifically enough that \
             closing it is findable work. An entry nobody can justify is not a \
             carrier — it is an unproven program, and the door should refuse it.",
            c.app,
            c.why
        );
    }
}

#[test]
fn d2_carrier_apps_are_unique() {
    let mut seen: Vec<&str> = CARRIERS.iter().map(|c| c.app).collect();
    seen.sort_unstable();
    let before = seen.len();
    seen.dedup();
    assert_eq!(
        before,
        seen.len(),
        "the carrier ledger names an app twice — the count would then overstate \
         how much debt is left, and the ratchet would read as progress when one \
         duplicate is removed"
    );
}
