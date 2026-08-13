//! What the §2a desugar (`super`) recorded about an `actor Name provides
//! Effect { … }` head — the **actor provider** binding.
//!
//! Split from `desugar.rs` for the R3 file-LoC cap, the same reason
//! [`super::expansions`] is, and for the same structural reason: the type
//! belongs beside the pass that fills it, because only that pass can know the
//! answer. By the time anything downstream looks, the `actor` keyword is gone —
//! the block has been rewritten to a record plus trait impls — so the clause
//! survives here or nowhere.

/// One `actor Name provides Effect { … }` binding, recorded by the §2a desugar.
///
/// The ACTOR provider form exists because a provider that needs its own state
/// cannot be a module — a module-level `let mut` is not a declaration form at
/// all, and an actor's `let mut` bindings ARE its state (`docs/effects.md` ·
/// "Module providers vs actor providers"). Both forms bind the same way: the
/// provider is the MODULE, and its operations are the module-scope `fn`s the
/// page ends up with. That is why this row carries no fn list — the
/// provider-table pass reads the ops out of the linked scope for both forms,
/// through one code path.
///
/// **What an actor supplies, and what it does not.** The receiver analysis
/// (`TouchCx::takes_c`) splits an actor's helpers in two: one that reaches no
/// actor state is emitted as a plain module-level `fn` and IS a module-scope
/// op; one that reaches state becomes a `<Name>Ops` trait method with a
/// trailing `c: <Name>` and is not. So a stateful handler is currently
/// invisible to the provider table — the honest boundary, pinned by the
/// capability cells rather than restated here.
#[derive(Debug, Clone)]
pub struct ActorProvides {
    /// The actor's own name — the desugared record's name.
    pub actor: String,
    /// The provided effect's name, as written in the clause.
    pub effect: String,
    /// The generated `record <actor>` name token's byte range in the
    /// DESUGARED source — the anchor a provider-table diagnostic reports at.
    ///
    /// Deliberately NOT the written clause's own span. A `Diagnostic` carries
    /// no "which text" tag (`ck_driver::load::render_file_split` partitions on
    /// the CODE, via `ck_load::is_desugar_native`), so a span is only
    /// renderable in the coordinate system its code is registered for. The
    /// provider table's codes are shared with the `mod … provides E` form and
    /// are desugared-coordinate; anchoring here keeps ONE coordinate system
    /// for one code, and the generated record IS the provider being reported
    /// on. Re-anchoring to the author's own clause means giving the actor form
    /// its own desugar-native code — worth doing when the unsupplied-operation
    /// diagnostic lands, not before.
    pub record_span: (usize, usize),
    /// The names of this actor's handlers that reach actor state, and so were
    /// emitted as `<Name>Ops` trait methods rather than module-level `fn`s.
    ///
    /// Recorded because it is the difference between an honest diagnostic and a
    /// misleading one. Without it, a provider table that cannot find `add` can
    /// only say "you did not implement `add`" — to an author who wrote
    /// `fn add` and can see it on the page. With it, the report can say what is
    /// actually true: the handler exists, it reaches actor state, and a
    /// stateful handler is not yet dispatchable.
    pub stateful_handlers: Vec<String>,
}

/// Record one `actor Name provides Effect` head's binding.
///
/// The receiver analysis is the whole story here: a handler that reaches actor
/// state becomes a `<Name>Ops` method (see `super::emit_helper_trait`) and is
/// therefore NOT a module-scope operation. Both halves are captured at the one
/// place that knows them, so the provider table can explain a missing
/// operation instead of merely reporting it.
pub(super) fn row(
    actor: &str,
    effect: String,
    record_span: (usize, usize),
    helpers: &[(super::FnParts<'_>, &ck_syntax::SyntaxNode)],
    cx: &super::TouchCx,
) -> ActorProvides {
    ActorProvides {
        actor: actor.to_owned(),
        effect,
        record_span,
        stateful_handlers: helpers
            .iter()
            .map(|(parts, _)| parts.name.clone())
            .filter(|n| cx.takes_c(n))
            .collect(),
    }
}
