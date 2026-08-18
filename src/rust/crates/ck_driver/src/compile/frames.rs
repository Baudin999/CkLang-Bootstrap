//! The **frame reconciliation** — the compiler's declared frame beside the
//! machine frame the backend laid down, per function, for one program.
//!
//! `plan_call_stack.md` §1.2 recorded the defect this closes: two frames that
//! never meet. The declared one is `ck_types::frame_layout` over a fn's checked
//! slots — a plex, each slot at an offset the running Σ computed. The emitted
//! one is Cranelift's own post-regalloc number
//! (`ck_codegen::EmittedFrames`). Nothing here computes either; this is the
//! **join**, keyed by `FnId` — the identity both sides already carry, so no name
//! is probed and no second offset law is written.
//!
//! # What the join is FOR (questions.md #46 ruling (6))
//!
//! Option (i), reconcile-and-gate: `declared_frame >= emitted_frame` is an
//! error-level gate in the test layer (`ck_driver/tests/frame_reconcile.rs`),
//! and the rider requires the **per-fn delta** to be reported, so the padding
//! between the two numbers is measured rather than invisible. Option (ii) —
//! the compiler placing every local itself and leaving Cranelift only its
//! spills — is the end state, and the deltas collected here are what buys it.
//!
//! The emit path measures; it never refuses. A compile whose declared frame is
//! short still produces the same bytes it always did — the gate is what fails.

use std::collections::BTreeMap;

use ck_hir::{FnId, Interner};
use ck_types::{FrameLayout, Ty, frame_layout};

use crate::user_fns::LoweredUserFn;

/// Lay out the frame a lowered body DECLARES: `frame_layout` over the very
/// slots that body was checked with, under the closure-wide type layout the
/// size queries read.
///
/// The one place a declared frame is computed. It is called where the slots are
/// produced — beside `TypeckResults::frame_slots`, inside the lowering walk —
/// and the layout it returns is what the fn carries from there on
/// ([`LoweredUserFn::declared_frame`]). [`FrameReport::join`] then *reads* that
/// layout; it does not re-fold the slots, so the total `ckc sizes` prints and
/// the offsets the reconciliation compares are one value, computed once. The
/// alternative — keeping the raw slots and folding them again at join time —
/// is two folds of one law, which is how the size answers in this compiler
/// have historically come apart (`ck_types::arena_size`'s header).
pub(crate) fn declared_frame(
    interner: &Interner,
    tables: &super::Tables,
    slots: &[Ty],
) -> FrameLayout {
    frame_layout(
        slots,
        &ck_types::InternerLayout::new(
            interner,
            &tables.field_types,
            &tables.payload_types,
            super::sizing::list_type_id(interner),
        ),
    )
}

/// One function's two frames.
pub struct FrameFinding {
    /// The emitted identity — this fn's `ck_user_fn_<id>` symbol.
    pub fn_id: FnId,
    /// The fn's **page-qualified label** (`user_fns::fn_label`) — the
    /// key `tests/frame_pin/*.pin` stores this row under. The join below is
    /// keyed by [`FnId`] because within ONE run that is the identity both sides
    /// carry; what is *written down* may not be, because an `FnId` shifts when
    /// an unrelated stdlib page is added and a pin that churns is a pin nobody
    /// reads.
    pub label: String,
    /// The frame the compiler declares: the plex over this fn's checked slots.
    pub declared: FrameLayout,
    /// The frame the machine has, in bytes — `%rsp`'s distance below `%rbp`
    /// for one activation, measured after register allocation.
    pub emitted: u32,
}

impl FrameFinding {
    /// The declared frame's bytes, or `None` when a slot had no calculable size
    /// — an unbounded frame makes no claim to compare, and treating it as its
    /// bounded part would compare a partial number as if it were the whole one.
    #[must_use]
    pub fn declared_bytes(&self) -> Option<u64> {
        self.declared
            .size
            .is_bounded()
            .then_some(self.declared.size.bounded_bytes)
    }

    /// `declared - emitted` — the padding the declared number carries over the
    /// machine's. Negative means the declared frame is SHORT: the number `ckc
    /// sizes` prints is smaller than the bytes the activation really takes, and
    /// the proof is wrong in the one direction that matters.
    #[must_use]
    pub fn delta(&self) -> Option<i64> {
        let declared = i64::try_from(self.declared_bytes()?).ok()?;
        Some(declared - i64::from(self.emitted))
    }
}

/// Every emitted function's two frames, in `FnId` order.
#[derive(Default)]
pub struct FrameReport {
    /// One row per emitted user fn.
    pub findings: Vec<FrameFinding>,
}

impl FrameReport {
    /// Join the declared frames of `lowered` with the `emitted` measurements.
    ///
    /// A fn emitted more than once (reached through two discovery sources)
    /// contributes ONE row — the emit deduplicates by `FnId` and so does this.
    /// A measured fn with no lowered twin cannot arise (every emitted symbol
    /// comes from a `LoweredUserFn`), and is dropped rather than invented.
    ///
    /// The declared side is **read**, never re-folded: each lowered fn already
    /// carries the layout [`declared_frame`] laid out over the slots it was
    /// checked with. This join takes no `TypeLayout` at all, which is the point
    /// — there is no second place a declared frame can be computed differently.
    pub(crate) fn join<'a>(
        lowered: impl Iterator<Item = &'a LoweredUserFn<'a>>,
        emitted: &ck_codegen::EmittedFrames,
    ) -> Self {
        let mut rows: BTreeMap<FnId, FrameFinding> = BTreeMap::new();
        for uf in lowered {
            let Some(&emitted) = emitted.get(&uf.fn_id) else {
                continue;
            };
            rows.entry(uf.fn_id).or_insert_with(|| FrameFinding {
                fn_id: uf.fn_id,
                label: uf.label.clone(),
                declared: uf.declared_frame.clone(),
                emitted,
            });
        }
        Self {
            findings: rows.into_values().collect(),
        }
    }
}

/// One emitted program: its object bytes and the frames measured while emitting
/// them. The two travel together so a caller that links the object has, by
/// construction, the measurements that back its footprint proof.
pub struct EmittedProgram {
    /// The object file's bytes.
    pub object: Vec<u8>,
    /// The per-function frame reconciliation.
    pub frames: FrameReport,
}
