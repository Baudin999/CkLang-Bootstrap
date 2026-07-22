//! The signature pre-pass — TY2's first phase.
//!
//! Mirrors the shape of N2's effect-uniqueness walk: a project-global,
//! loader-agnostic, sequential pass that runs **before any body is walked**.
//! Its output is a [`SignatureTable`] the per-body walk reads when it
//! synthesizes the type of an item reference (`Item(ItemRef::Fn(_))` →
//! `Fn(params) -> ret`).
//!
//! Forward references are absorbed here: by the time any body walks, every
//! reachable callee has a known `Fn`-shape `Ty`. Unsupported / unresolved type
//! positions lift to [`Ty::Unknown`] silently — N3 / N4 already diagnosed the
//! ill-formed source.
//!
//! Effect operations (`OpId`) and `const` annotations are not yet lifted: the
//! current corpus and TY2's gating fixtures do not exercise either, and the
//! body walker treats an absent entry as `Ty::Unknown` (the fail-soft
//! sentinel), keeping diagnostics quiet until those slices land. See
//! [TY2's "What's open" entry on lazy vs eager signature
//! caching](../../../../docs/impl/type-system/TY2-synthesis-core.md#whats-open).
//!
//! **TY3 extension — generic parameters.** A `fn map<A, B>(…)` allocates one
//! [`TypeVarId`] per binder in declaration order; the [`FnSignature`] records
//! the list, and parameter / return types lift with the binder map so a path
//! head named `A` becomes [`Ty::Var`] instead of falling through to the
//! nominal lookup. A non-generic `fn` allocates zero `TypeVarId`s and its
//! signature carries an empty `type_params` list — pre-TY3 behavior verbatim.

use std::collections::HashMap;

use ck_hir::{FnId, Interner, ItemRef, ModuleScope};
use ck_resolve::ProjectModuleTable;
use ck_syntax::{DeclHead, NameToken, SyntaxNode, child_nodes};

use crate::lift::{GenericParam, lift_type_ref};
use crate::{Ty, TypeVarId};

/// One function's lifted signature: parameter types in order, the return type,
/// and the generic-parameter binders allocated by this pass. A non-generic
/// `fn` carries an empty `type_params` list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FnSignature {
    pub params: Vec<Ty>,
    pub ret: Ty,
    /// One entry per generic-parameter binder, in declaration order. Each
    /// carries the binder's interned name, its allocated [`TypeVarId`], and
    /// the binder's source span (the secondary-label target for **E0706**).
    /// The body walker instantiates a generic call by allocating one
    /// **fresh** `TypeVarId` per entry (renaming) and substituting into
    /// `params` / `ret` before argument-vs-parameter collection — see
    /// [TY3's binding collection](../../../../docs/impl/type-system/TY3-generics-and-instantiation.md).
    pub type_params: Vec<crate::lift::GenericParam>,
    /// The fn's `where`-clause predicates (`TY4b`), each constraining one of
    /// `type_params` to a trait / concrete-type bound. Empty for a fn with no
    /// `where`-clause. The per-call check evaluates the **callee's** list at
    /// each generic call; the **caller's** list is the hypothesis set a generic
    /// body's inner call discharges against
    /// (`docs/impl/type-system/TY4-constraints-and-coherence.md#predicate-hypothesis-discharge--the-where-bound-carries-through-the-body`).
    pub predicates: Vec<crate::predicate::Predicate>,
}

impl FnSignature {
    /// Just the [`TypeVarId`]s of `type_params`, in declaration order — the
    /// shape `Instantiation::new` reads.
    #[must_use]
    pub fn type_param_vars(&self) -> Vec<TypeVarId> {
        self.type_params.iter().map(|p| p.var).collect()
    }
}

/// The project-global signature cache. Read-only after [`lift_signatures`]
/// returns; the body walker only ever looks up.
#[derive(Default, Debug)]
pub struct SignatureTable {
    fns: HashMap<FnId, FnSignature>,
    /// The first [`TypeVarId`] not allocated by [`lift_signatures`]. The body
    /// walker forks its per-call instantiation counter from this value so
    /// fresh instantiation `Var`s do not collide with the ones in any
    /// signature. Read-only after the lift returns.
    next_var: u32,
}

impl SignatureTable {
    /// A fresh, empty table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The signature lifted for `id`, if any. Absence is intentional — a
    /// declaration whose signature TY2 could not lift (a forward-declared
    /// effect operation, today; later slices add more) reads as if its callee
    /// type were [`Ty::Unknown`], so the call types vacuously.
    #[must_use]
    pub fn fn_signature(&self, id: FnId) -> Option<&FnSignature> {
        self.fns.get(&id)
    }

    /// The first [`TypeVarId`] index not allocated by the signature pass. The
    /// body walker uses this as the seed for its per-call instantiation
    /// counter — guaranteeing fresh `Var`s never alias a signature's.
    #[must_use]
    pub fn next_var(&self) -> u32 {
        self.next_var
    }

    /// Number of fn signatures cached.
    #[must_use]
    pub fn len(&self) -> usize {
        self.fns.len()
    }

    /// Whether the cache holds no signatures.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fns.is_empty()
    }
}

/// One parsed module page handed to the signature lift: its parse tree, its
/// source text, and the module-id the linker assigned it. A module spanning a
/// header + impl pair yields two `ParsedModule` entries with the same
/// `module` field — `lift_signatures` deduplicates per-`FnId`.
#[derive(Clone, Copy)]
pub struct ParsedModule<'a> {
    pub tree: &'a SyntaxNode,
    pub src: &'a str,
    pub module: ck_hir::ModuleId,
}

/// Walk every page's top-level declarations and lift each [`FnId`]'s signature.
/// The first encounter of a given `FnId` wins (the header-impl merge in
/// `ck_resolve` already verified the two declarations agree, slice N5).
///
/// The shared `next_var` counter is threaded through every signature lift so
/// `TypeVarId`s allocated for distinct fns never collide. The body walker
/// re-uses the same counter via the [`TypeVarAllocator`] in `check.rs` when it
/// instantiates a call, so instantiation `Var`s never collide with signature
/// `Var`s.
#[must_use]
pub fn lift_signatures<'a>(
    pages: impl IntoIterator<Item = ParsedModule<'a>>,
    project: &ProjectModuleTable,
    interner: &mut Interner,
) -> SignatureTable {
    let mut table = SignatureTable::new();
    for page in pages {
        let Some(scope) = project.scope(page.module) else {
            continue;
        };
        for node in child_nodes(page.tree) {
            let Some(decl) = DeclHead::from_node(node) else {
                continue;
            };
            match decl {
                DeclHead::Fn(f) => lift_fn_signature(f, page.src, scope, interner, &mut table),
                DeclHead::Test(t) => {
                    if let Some(inner) = t.inner_fn() {
                        lift_fn_signature(inner, page.src, scope, interner, &mut table);
                    }
                }
                // Records, data, consts, and actors do not contribute fn
                // signatures here. `const` annotations lift lazily when the
                // body walker encounters their initializer (TY2 "what's open").
                // A `trait` contributes no module-level fn signature, and an
                // `impl`'s method signatures are a later TY4 slice's concern;
                // the TY4a coherence pass reads only impl headers.
                // An `impl` block's method signatures join the ordinary `FnId`
                // spine (T-1b): each method is lifted like a top-level fn,
                // keyed by the `FnId` N1 minted for it (looked up by the method
                // name span), so the type stage checks its body and driver
                // discovery reads its params/ret off the same table.
                DeclHead::Impl(impl_decl) => {
                    for method in impl_decl.methods() {
                        let Some(name) = method.name() else { continue };
                        let Some(id) = interner.impl_method_fn(name.span) else {
                            continue;
                        };
                        lift_fn_signature_for(id, method, page.src, scope, interner, &mut table);
                    }
                }
                // An actor's slots join the ordinary `FnId` spine (the slot-fn
                // law): the fn-shaped `spawn` / `despawn` / `http` AND the
                // `receive` slots each contribute a signature keyed by their
                // minted `FnId`, so the type stage checks their bodies and driver
                // discovery reads their params/ret off the same table
                // ([`lift_actor_slot_signatures`]).
                DeclHead::Actor(actor) => {
                    lift_actor_slot_signatures(actor, page.src, scope, interner, &mut table);
                }
                DeclHead::Record(_)
                | DeclHead::Data(_)
                | DeclHead::Const(_)
                | DeclHead::Newtype(_)
                | DeclHead::TypeAlias(_)
                | DeclHead::Trait(_) => {}
            }
        }
    }
    table
}

/// Lift every slot signature an `actor` contributes to the `FnId` spine (the
/// slot-fn law). The fn-shaped `spawn` / `despawn` / `http` slots lift like
/// top-level fns (`lift_fn_signature_for`, keyed by the slot name span). A
/// `receive` slot has no `FnDecl` — its binder is a `(pattern)` and its message
/// type the `<T>` generic ARGUMENT — so it is given a one-parameter
/// `(Message) -> Unit` signature directly (the message type from
/// [`crate::receive_message_ty`]; the declared `-> Ret` tail is unused, a
/// receive yields no value), keyed by the `receive` keyword span.
fn lift_actor_slot_signatures(
    actor: ck_syntax::ActorDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    table: &mut SignatureTable,
) {
    let slots = actor
        .spawn_slots(src)
        .chain(actor.despawn_slots(src))
        .chain(actor.http_slots(src));
    for slot in slots {
        let Some(name) = slot.name() else { continue };
        let Some(id) = interner.slot_fn(name.span) else {
            continue;
        };
        lift_fn_signature_for(id, slot.as_fn_decl(), src, scope, interner, table);
    }
    for slot in actor.receive_slots() {
        let Some(key) = slot.key_span() else { continue };
        let Some(id) = interner.slot_fn(key) else {
            continue;
        };
        if table.fns.contains_key(&id) {
            continue;
        }
        let (message_ty, _) = crate::receive_message_ty(slot, src, scope, interner);
        table.fns.insert(
            id,
            FnSignature {
                params: vec![message_ty],
                ret: Ty::Unit,
                type_params: Vec::new(),
                predicates: Vec::new(),
            },
        );
    }
}

/// Lift one function declaration's signature into `table`, keyed by its
/// [`FnId`]. A function whose name token is missing (a parser-recovered
/// malformed decl) is skipped — the resolver also skipped it, so no `FnId`
/// was allocated.
fn lift_fn_signature(
    fn_decl: ck_syntax::FnDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    table: &mut SignatureTable,
) {
    let Some(name) = fn_decl.name() else { return };
    let Some(id) = lookup_fn(name, src, scope, interner) else {
        return;
    };
    lift_fn_signature_for(id, fn_decl, src, scope, interner, table);
}

/// Lift `fn_decl`'s signature into `table` under an already-resolved [`FnId`].
/// The by-id core of [`lift_fn_signature`]: a top-level fn resolves its `id`
/// through the module scope by name, an `impl` method (T-1b) through the
/// span-keyed table N1 minted, but both lift their own declared parameter /
/// return / `where` types identically from here.
fn lift_fn_signature_for(
    id: FnId,
    fn_decl: ck_syntax::FnDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    table: &mut SignatureTable,
) {
    if table.fns.contains_key(&id) {
        // First encounter wins (header → impl is the usual order); N5 verified
        // the two would lift to the same `Ty` either way.
        return;
    }

    // Allocate one `TypeVarId` per generic-parameter binder, in declaration
    // order. The map is consulted by `lift_type_ref` so a parameter or return
    // type that names a binder resolves to `Ty::Var` instead of falling
    // through to the nominal lookup (and thence `Unknown`).
    let mut binders: Vec<GenericParam> = Vec::new();
    for binder in fn_decl.generic_params() {
        let sym = interner.intern(binder.text(src));
        let var = TypeVarId(table.next_var);
        table.next_var = table
            .next_var
            .checked_add(1)
            .expect("ck_types: TypeVarId space exhausted (> u32::MAX)");
        binders.push(GenericParam {
            name: sym,
            var,
            decl_span: binder.span,
        });
    }

    let params: Vec<Ty> = fn_decl
        .params()
        .map(|p| lift_type_ref(p.ty(), src, scope, interner, &binders))
        .collect();
    let ret = lift_type_ref(fn_decl.return_type(), src, scope, interner, &binders);
    // TY4b: lift the `where`-clause predicates against the fn's own binders, so
    // each constrained side resolves to a canonical `Ty::Var`.
    let predicates =
        crate::predicate::lift_where_predicates(fn_decl, src, scope, interner, &binders);
    table.fns.insert(
        id,
        FnSignature {
            params,
            ret,
            type_params: binders,
            predicates,
        },
    );
}

/// Resolve a fn name token to its [`FnId`] via the module scope.
fn lookup_fn(
    name: NameToken,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<FnId> {
    let sym = interner.intern(name.text(src));
    let entry = scope.lookup(sym)?;
    match entry.item {
        ItemRef::Fn(id) => Some(id),
        _ => None,
    }
}
