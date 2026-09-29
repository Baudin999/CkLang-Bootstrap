//! FS5-Arena's driver half — locate the live stdlib's CkLang `Arena` unit and
//! settle the alloc-retarget facts the lowering pass consumes.
//!
//! The seam condition is the closure itself: a closure whose `Arena` module
//! declares CkLang-bodied `fn alloc` + `fn install` (the live
//! `tests/corpus/stdlib`) arms the retarget — the compiler's arena allocation
//! lowers to an ordinary `Call` on `Arena::alloc` and the freestanding entry
//! installs the arena first. A closure without them (a bare stdlib, whose
//! sketch has no `alloc`) stays inert, so every libc-path binary lowers
//! bit-identically — the `ck_rt_alloc` interim it keeps dies wholesale at FS8.

use ck_hir::{FnId, Interner, ItemRef};

use super::ClosureAnalysis;

/// The driver-settled **pass fact tables the entry paths arm together** —
/// FS5-Arena's alloc retarget, the MA1.2 loop-bound table, and the
/// `plan_call_stack` §2.2 crash-trail capacity. Armed off the loaded closure's
/// live CkLang units; a closure missing a unit leaves its half inert, and the
/// lowering/codegen then fails honestly at the first construct that needed it
/// (FS8: no libc fallback exists).
///
/// It lives here rather than in `compile`'s root because this is where it is
/// built ([`seam_facts`]); every other module reaches it as
/// `crate::compile::SeamFacts`, which the root re-exports.
#[derive(Clone, Copy, Default)]
pub(crate) struct SeamFacts {
    /// The FS5-Arena alloc-retarget table.
    pub(crate) arena: ck_lower::ArenaFacts,
    /// The `Bounds` raise table: the MA1.2 `while<N>` exceeded target and the
    /// list index guard's read/write targets.
    pub(crate) bounds: ck_lower::BoundsFacts,
    /// The crash trail's derived `Ring` capacity in frames (ruling #46 (2),
    /// `sizes::loaded_trail_capacity`): it sizes the raise cell and bounds
    /// every trail append. `0` — the default, and the honest answer for an
    /// actor unit or an unprovable chain — compiles the trail away entirely.
    pub(crate) trail_capacity: u32,
}

/// The [`SeamFacts`] for one closure: the FS5-Arena alloc retarget (from the
/// already-located `wiring`), the MA1.2 loop-bound table, and the crash-trail
/// capacity the caller folded. Inert halves stay inert.
pub(super) fn seam_facts(
    analysis: &ClosureAnalysis,
    wiring: Option<ArenaWiring>,
    interner: &mut Interner,
    trail_capacity: u32,
) -> SeamFacts {
    SeamFacts {
        trail_capacity,
        arena: wiring.map_or_else(ck_lower::ArenaFacts::new, |w| {
            ck_lower::ArenaFacts::armed(w.alloc)
        }),
        // The run path is not a test compile: the test cell never exists in a
        // `ckc run` binary, so its forms stay inert here (`compile::testfloor`
        // is the one site that arms them).
        bounds: bounds_wiring(analysis, interner),
    }
}

/// The located CkLang arena unit: the two fns the seam wires. `alloc` is the
/// pass's retarget target ([`ck_lower::ArenaFacts`]); `install` is the
/// freestanding entry prologue's call.
#[derive(Clone, Copy, Debug)]
pub(super) struct ArenaWiring {
    /// `Arena::alloc(arena, bytes)` — the bump allocator.
    pub alloc: FnId,
    /// `Arena::install()` — acquire + initialize the one region.
    pub install: FnId,
}

/// Locate the closure's `Arena::{alloc, install}` pair, if the loaded closure
/// declares one with real CkLang bodies (an `= intrinsic` body never
/// retargets — the fns must genuinely lower through the pipeline).
pub(super) fn arena_wiring(
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
) -> Option<ArenaWiring> {
    let module_sym = interner.intern("Arena");
    let module_id = analysis.linked.modules.module(module_sym)?;
    let scope = analysis.linked.modules.scope(module_id)?;
    let alloc = stdlib_fn(analysis, scope, interner, "alloc")?;
    let install = stdlib_fn(analysis, scope, interner, "install")?;
    Some(ArenaWiring { alloc, install })
}

/// Locate the closure's `Bounds` raise fns, each a REAL CkLang
/// `Panic::raise(…)` with a real CkLang body, and arm
/// [`ck_lower::BoundsFacts`] with them: `exceeded` (MA1.2 — the `while<N>`
/// guard calls it when the declared bound is passed) and the
/// `read_past_length` / `write_past_length` pair (owner ruling, 2026-09-29 —
/// the list index guard calls them when a read passes the length, or a write
/// passes the length or the capacity), and the `overflowed` /
/// `shifted_past_width` / `divided_by_zero` triple (V5 — the integer guard
/// calls them when an integer operation or conversion has no answer at its
/// type).
/// The same locate-by-name seam as [`arena_wiring`]. A closure without them
/// stays inert, and a loop, a list index or an integer operation then errors
/// honestly rather than lowering an unenforced bound.
pub(super) fn bounds_wiring(
    analysis: &ClosureAnalysis,
    interner: &mut Interner,
) -> ck_lower::BoundsFacts {
    let module_sym = interner.intern("Bounds");
    let Some(scope) = analysis
        .linked
        .modules
        .module(module_sym)
        .and_then(|id| analysis.linked.modules.scope(id))
    else {
        return ck_lower::BoundsFacts::new();
    };
    let mut facts = ck_lower::BoundsFacts::new();
    if let Some(exceeded) = stdlib_fn(analysis, scope, interner, "exceeded") {
        facts = facts.with_iteration_bound(exceeded);
    }
    let read = stdlib_fn(analysis, scope, interner, "read_past_length");
    let write = stdlib_fn(analysis, scope, interner, "write_past_length");
    if let (Some(read), Some(write)) = (read, write) {
        facts = facts.with_index_bound(read, write);
    }
    let overflowed = stdlib_fn(analysis, scope, interner, "overflowed");
    let shifted = stdlib_fn(analysis, scope, interner, "shifted_past_width");
    let divided_by_zero = stdlib_fn(analysis, scope, interner, "divided_by_zero");
    if let (Some(overflowed), Some(shifted), Some(divided_by_zero)) =
        (overflowed, shifted, divided_by_zero)
    {
        facts = facts.with_integer_bound(ck_lower::IntegerRaises {
            overflowed,
            shifted,
            divided_by_zero,
        });
    }
    facts
}

/// The fn `name` in a stdlib unit's `scope` (`Arena`, `Bounds`), when it
/// resolves to a non-intrinsic `fn`.
fn stdlib_fn(
    analysis: &ClosureAnalysis,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
    name: &str,
) -> Option<FnId> {
    let sym = interner.intern(name);
    let ItemRef::Fn(fn_id) = scope.lookup(sym).map(|e| e.item)? else {
        return None;
    };
    (!analysis.intrinsics.contains(fn_id)).then_some(fn_id)
}
