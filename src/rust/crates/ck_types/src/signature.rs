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
//! caching](../../../../docs/impl/type-system/TY2-bidirectional-core.md#whats-open).

use std::collections::HashMap;

use ck_hir::{FnId, Interner, ItemRef, ModuleScope};
use ck_resolve::ProjectModuleTable;
use ck_syntax::{DeclHead, NameToken, SyntaxNode, child_nodes};

use crate::Ty;
use crate::lift::lift_type_ref;

/// One function's lifted signature: parameter types in order plus the return.
/// A function declared `-> Ret` lifts `ret` from its `return_type()`; a
/// function declared without a `-> Ret` clause reads `Unit` (the implicit-
/// `Unit` rule from `docs/syntax.md#statements`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FnSignature {
    pub params: Vec<Ty>,
    pub ret: Ty,
}

/// The project-global signature cache. Read-only after [`lift_signatures`]
/// returns; the body walker only ever looks up.
#[derive(Default, Debug)]
pub struct SignatureTable {
    fns: HashMap<FnId, FnSignature>,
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
pub struct ParsedModule<'a> {
    pub tree: &'a SyntaxNode,
    pub src: &'a str,
    pub module: ck_hir::ModuleId,
}

/// Walk every page's top-level declarations and lift each [`FnId`]'s signature.
/// The first encounter of a given `FnId` wins (the header-impl merge in
/// `ck_resolve` already verified the two declarations agree, slice N5).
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
                DeclHead::Record(_)
                | DeclHead::Data(_)
                | DeclHead::Const(_)
                | DeclHead::Actor(_) => {}
            }
        }
    }
    table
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
    if table.fns.contains_key(&id) {
        // First encounter wins (header → impl is the usual order); N5 verified
        // the two would lift to the same `Ty` either way.
        return;
    }
    let params: Vec<Ty> = fn_decl
        .params()
        .map(|p| lift_type_ref(p.ty(), src, scope, interner))
        .collect();
    let ret = lift_type_ref(fn_decl.return_type(), src, scope, interner);
    table.fns.insert(id, FnSignature { params, ret });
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
