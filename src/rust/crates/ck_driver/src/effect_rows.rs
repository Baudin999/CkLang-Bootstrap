//! The **effect graph's driver seam**: turning the app closure's resolved
//! bodies into frames, and running the row law over them.
//!
//! Split out of [`crate::load`] so that file stays under the R3 `LoC` cap, and
//! cohesive on its own terms — everything here is about one question, "what
//! does each frame incur", asked once per build.
//!
//! # Why the graph is built over the whole closure, not per module
//!
//! A call edge crosses module boundaries, so a per-module graph would answer
//! [`reaches`](ck_effects::EffectGraph::reaches) wrong — it would see a callee
//! it has no frame for and read the empty set, silently turning a
//! callee-discharged row into "incurs nothing anywhere". The frames are
//! therefore accumulated across every app module and the fixpoint runs once.
//!
//! # What the closure does NOT include
//!
//! The app's own modules only — the same partition [`crate::load`] resolves
//! bodies over. An injected stdlib (or a dependency) reconciles against its own
//! `trap.md` and its diagnostics are not this app's to report. The consequence
//! is bounded and is why [`ck_effects::rows`] never claims a row is unreachable
//! from ANY callee: a stdlib callee is not a frame here, so it contributes the
//! empty set, and a diagnostic that read that as fact would be stating more
//! than the closure knows.

use ck_diag::Diagnostic;
use ck_hir::{FnId, Interner};
use ck_resolve::ResolvedModule;
use ck_syntax::SyntaxNode;

/// Accumulates the build's frames and written rows across the app's modules,
/// then answers with the row law's diagnostics.
///
/// A type rather than two locals threaded through [`crate::load`]'s module
/// loop: the two halves are one question asked per module and one answer given
/// per build, and keeping them together is what makes it impossible to feed the
/// graph a module whose rows were not collected — the failure that would read
/// as "this fn declares nothing" and fire a spurious E0509.
#[derive(Default)]
pub(crate) struct Frames {
    rows: ck_effects::rows::WrittenRows,
    frames: Vec<(FnId, ck_effects::FrameFacts)>,
}

impl Frames {
    /// Take one module's contribution: the rows its declarations wrote, and the
    /// frames its resolved bodies are.
    pub(crate) fn module(
        &mut self,
        tree: &SyntaxNode,
        src: &str,
        scope: &ck_hir::ModuleScope,
        effects: &ck_resolve::ProjectEffectTable,
        resolved: &ResolvedModule,
        interner: &mut Interner,
    ) {
        self.rows.extend(ck_resolve::collect_declared_rows(
            tree, src, scope, effects, interner,
        ));
        self.frames.extend(frame_facts(resolved, interner));
    }

    /// Run the row law over everything taken so far (E0413 / E0509).
    pub(crate) fn check(self, interner: &Interner) -> Vec<Diagnostic> {
        let graph = ck_effects::EffectGraph::build(self.frames);
        ck_effects::rows::check_rows(&graph, &self.rows, interner)
    }
}

/// Every frame one module's resolved bodies contribute to the effect graph:
/// each `fn` paired with the effects its own body incurs DIRECTLY and the
/// functions it calls.
///
/// The sibling of [`interface_ops`], and deliberately so — both read
/// `ResolvedBody::resolutions`, the resolver's own span → resolution map, so
/// the effect graph and provider DI are computed over the same bindings rather
/// than two walks that could disagree about what a call is. `Resolution::Op` is
/// an incursion; `Resolution::Item(ItemRef::Fn)` is a call edge. Everything else
/// — locals, types, variants, unresolved — is neither.
///
/// Bodies are reached through `bodies_by_fn`, so a frame appears exactly when
/// the resolver bound a body to a `FnId`. Field-default initializers are NOT
/// included: they carry bodies but no `FnId`, so they are not frames, and an
/// effect call in one belongs to no row. (They are still `interface_ops`' to
/// dispatch — a call is a call — which is why the two walks differ here.)
fn frame_facts(
    resolved: &ck_resolve::ResolvedModule,
    interner: &Interner,
) -> Vec<(ck_hir::FnId, ck_effects::FrameFacts)> {
    resolved
        .bodies_by_fn
        .iter()
        .filter_map(|(&fn_id, &idx)| {
            let body = resolved.bodies.get(idx)?;
            let mut facts = ck_effects::FrameFacts::new();
            for r in body.resolutions.values() {
                match r {
                    ck_resolve::Resolution::Op(op) => {
                        facts.incurs.insert(interner.op_data(*op).effect);
                    }
                    ck_resolve::Resolution::Item(ck_hir::ItemRef::Fn(callee)) => {
                        facts.calls.insert(*callee);
                    }
                    _ => {}
                }
            }
            Some((fn_id, facts))
        })
        .collect()
}
