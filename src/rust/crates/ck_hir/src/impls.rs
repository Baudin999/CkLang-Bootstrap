//! The `impl`-method identity side-tables (T-1b — the impl-body pipeline).
//!
//! Split out of [`crate`]'s [`Interner`] impl so the crate root stays under
//! architectural rule R3's file line-count cap; these are [`Interner`] methods
//! like any other, housed next to the two tables they serve.
//!
//! An `impl Trait<Type, …> { fn m(…) … }` block is **anonymous** — it never
//! enters a module symbol table — so its methods have no name-resolved handle
//! the way a top-level `fn` does. To let impl methods join the ordinary
//! [`FnId`] spine (resolved → typechecked → lowered → emitted), N1 collection
//! mints one [`FnId`] per impl method into [`Interner::impl_method_fns`], keyed
//! by the method's **name-token span** (globally unique, the same stable-key
//! discipline `slot_bodies` / `GenericStamps` use). Every later stage that
//! walks the same CST — N3 body resolution, the signature lift, driver
//! discovery — re-derives that span and reaches the SAME `FnId`.
//!
//! The call-site registry [`Interner::impl_method`] keys a method's `FnId` by
//! its owning `(ImplId, method Symbol)`. It is built in the coherence pass —
//! where the `ImplId` is minted — from the span table above. A resolved
//! `MethodCall` reaches its concrete body through it: the operand types select
//! the `ImplId` (via `coherence.impl_of`), and this maps that to the method's
//! `FnId` for a direct static `Call`.

use crate::{ActorId, FnId, ImplId, Interner, Symbol};
use ck_span::Span;

impl Interner {
    /// Record the [`FnId`] N1 minted for the impl method whose name token spans
    /// `span`. One entry per impl method; a re-registration of the same span is
    /// a double walk.
    ///
    /// # Panics
    /// Panics if `span` already has an impl-method `FnId` registered.
    pub fn register_impl_method_fn(&mut self, span: Span, fn_id: FnId) {
        let prev = self.impl_method_fns.insert(span, fn_id);
        assert!(
            prev.is_none(),
            "ck_hir: impl-method FnId already registered for {span:?}",
        );
    }

    /// The [`FnId`] minted for the impl method whose name token spans `span`, if
    /// one was collected. Read by N3 body resolution, the signature lift, and
    /// driver discovery to reach an impl method's handle from its CST.
    #[must_use]
    pub fn impl_method_fn(&self, span: Span) -> Option<FnId> {
        self.impl_method_fns.get(&span).copied()
    }

    /// Register the call-site mapping `(impl_id, method) → fn_id`, built in the
    /// coherence pass once the `ImplId` is minted. Mirrors `record_fields`'s
    /// register-once discipline.
    ///
    /// # Panics
    /// Panics if `(impl_id, method)` is already registered (a double walk).
    pub fn register_impl_method(&mut self, impl_id: ImplId, method: Symbol, fn_id: FnId) {
        let prev = self.impl_method_registry.insert((impl_id, method), fn_id);
        assert!(
            prev.is_none(),
            "ck_hir: impl-method registry already has ({impl_id:?}, {method:?})",
        );
    }

    /// The [`FnId`] of `impl_id`'s method named `method`, if the coherence pass
    /// registered one. The bridge a resolved `MethodCall` crosses to reach its
    /// concrete impl body (the `ImplId` comes from `coherence.impl_of`).
    #[must_use]
    pub fn impl_method(&self, impl_id: ImplId, method: Symbol) -> Option<FnId> {
        self.impl_method_registry.get(&(impl_id, method)).copied()
    }

    /// Record the [`FnId`] N1 minted for the actor fn-shaped slot whose name
    /// token spans `span` (the slot-fn law — the actor mirror of
    /// [`Self::register_impl_method_fn`]). One entry per slot.
    ///
    /// # Panics
    /// Panics if `span` already has a slot `FnId` registered.
    pub fn register_slot_fn(&mut self, span: Span, fn_id: FnId) {
        let prev = self.slot_fns.insert(span, fn_id);
        assert!(
            prev.is_none(),
            "ck_hir: slot FnId already registered for {span:?}",
        );
    }

    /// The [`FnId`] minted for the actor slot whose name token spans `span`, if
    /// one was collected. Read by N3 body resolution, the signature lift, typing,
    /// and driver discovery to reach a slot's handle from its CST — and by
    /// `Actor::slot` path resolution.
    #[must_use]
    pub fn slot_fn(&self, span: Span) -> Option<FnId> {
        self.slot_fns.get(&span).copied()
    }

    /// Register the slot call-site mapping `(actor_id, slot) → fn_id` (the
    /// slot-fn law), built at N1 collection where the `ActorId` is minted.
    ///
    /// # Panics
    /// Panics if `(actor_id, slot)` is already registered (a double walk).
    pub fn register_actor_slot(&mut self, actor_id: ActorId, slot: Symbol, fn_id: FnId) {
        let prev = self.slot_registry.insert((actor_id, slot), fn_id);
        assert!(
            prev.is_none(),
            "ck_hir: slot registry already has ({actor_id:?}, {slot:?})",
        );
    }

    /// The [`FnId`] of `actor_id`'s fn-shaped slot named `slot`, if collection
    /// registered one. The bridge a qualified `Actor::slot` /
    /// `Module::Actor::slot` path crosses to reach the slot's concrete body.
    #[must_use]
    pub fn actor_slot(&self, actor_id: ActorId, slot: Symbol) -> Option<FnId> {
        self.slot_registry.get(&(actor_id, slot)).copied()
    }
}
