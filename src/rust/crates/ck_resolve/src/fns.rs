//! The functions a module declares — the one answer to "what functions are in
//! this file, and which [`FnId`] identifies each one?"
//!
//! **There is no special kind of function.** A top-level `fn`, the inner `fn` of
//! a `test fn`, and an `impl` block's method are the same thing: a signature and
//! a body under an `FnId`, resolved, lifted, checked and lowered by identical
//! code. They differ in exactly one respect — *how their identity is looked up*.
//! A top-level name lives in the [`ModuleScope`]; an impl method's name cannot,
//! because two impls may each declare `fn size`, so N1 mints its `FnId` into the
//! span-keyed table [`Interner::impl_method_fn`] reads instead.
//!
//! That difference begins and ends in this module. Every consumer above it takes
//! a flat list of functions and never matches a [`DeclHead`] to find one.
//!
//! # Why this module exists
//!
//! Each pass used to walk the declaration list itself and re-derive the identity
//! rule inline. Every such walk was one `DeclHead::Impl` arm away from silently
//! skipping every impl method, because the fallthrough is `_ => continue` — a
//! *missing* check, which no test observes unless it is written to. Three walks
//! had diverged: body type-checking on the fixture path handled impls, the
//! **run** path (`ckc check`, `ckc run`) did not, and the E0724 surface scan did
//! not either. An ill-typed impl method compiled clean.
//!
//! Enumerating once makes the hole unrepresentable: a pass cannot forget a case
//! it never matches on.

use ck_hir::{FnData, FnId, FnKind, Interner, ItemRef, ModuleScope};
use ck_syntax::{DeclHead, FnDecl, ImplDecl, NameToken, SyntaxNode, child_nodes};

/// Mint one [`FnId`] per method of an anonymous `impl` block (T-1b), keyed by
/// the method's name-token span in [`Interner::register_impl_method_fn`] — the
/// handle [`module_fns`], N3 resolution, the signature lift and discovery all
/// re-derive from the CST. Called by N1 collection, before any body resolves.
///
/// This lives beside [`module_fns`] on purpose: minting an impl method's
/// identity and looking it back up are two halves of one rule, and splitting
/// them across modules is how they drift.
pub(crate) fn collect_impl_method_fns(impl_decl: ImplDecl<'_>, src: &str, interner: &mut Interner) {
    for method in impl_decl.methods() {
        if let Some(name) = method.name() {
            let sym = interner.intern(name.text(src));
            let fn_id = interner.alloc_fn(FnData {
                name: sym,
                span: name.span,
                kind: FnKind::Regular,
            });
            interner.register_impl_method_fn(name.span, fn_id);
        }
    }
}

/// Where a function was declared.
///
/// This is a **label, not a dispatch**. The list [`module_fns`] returns is flat
/// and every entry is checked the same way; a consumer reads the origin only to
/// apply a policy that genuinely differs by it — the run surface excludes
/// `test fn` bodies — never to look a function up differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FnOrigin {
    /// A top-level `fn`.
    TopLevel,
    /// The inner `fn` of a top-level `test fn` (N7).
    Test,
    /// A method of an `impl` block (T-1b).
    ImplMethod,
}

/// One function a module declares: its identity, its declaration, its origin,
/// and the declaration that lexically encloses it.
#[derive(Debug, Clone, Copy)]
pub struct ModuleFn<'a> {
    /// The handle N1 minted for this function.
    pub id: FnId,
    /// The declaration — its params, return type and body.
    pub decl: FnDecl<'a>,
    /// Where it was declared. See [`FnOrigin`]: a label, not a dispatch.
    pub origin: FnOrigin,
    /// The `impl` block this method is written inside, if any — **the enclosing
    /// generic scope**, not a dispatch tag. An impl head is a binding site
    /// (`impl Collection<List<Int, n>, Int>` binds `n`), so a consumer that
    /// resolves names inside a method signature has to see it; a walk that reads
    /// only the method's own `<…>` list treats every head binder as free. Every
    /// other origin has no enclosing binder list, hence `None`.
    pub enclosing_impl: Option<ImplDecl<'a>>,
}

/// Every function `tree` declares, in source order, each paired with its
/// [`FnId`].
///
/// A declaration whose identity never landed is omitted: a nameless
/// parser-recovered decl, a name the module scope resolved to a non-`fn` (an
/// E0304 collision the linker already reported), or an impl method N1 never
/// minted. Each was diagnosed upstream and has no handle to check against.
pub fn module_fns<'a>(
    tree: &'a SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Vec<ModuleFn<'a>> {
    let mut out = Vec::new();
    for node in child_nodes(tree) {
        let Some(decl) = DeclHead::from_node(node) else {
            continue;
        };
        match decl {
            DeclHead::Fn(f) => push_scoped(f, FnOrigin::TopLevel, src, scope, interner, &mut out),
            DeclHead::Test(t) => {
                if let Some(inner) = t.inner_fn() {
                    push_scoped(inner, FnOrigin::Test, src, scope, interner, &mut out);
                }
            }
            DeclHead::Impl(impl_decl) => push_impl_methods(impl_decl, interner, &mut out),
            // Declares no function body. A `trait`'s methods are signatures
            // without bodies (`SyntaxKind::TraitMethod`, `docs/traits.md`); a
            // `const` initializer and a record field `= default` are
            // expressions, not functions, and have their own walks; an `actor`
            // is expanded into a record + impls at load (the §2a desugar), so
            // an undesugared page declares no functions here.
            DeclHead::Actor(_)
            | DeclHead::Const(_)
            | DeclHead::Record(_)
            | DeclHead::Data(_)
            | DeclHead::Newtype(_)
            | DeclHead::TypeAlias(_)
            | DeclHead::Trait(_) => {}
        }
    }
    out
}

/// Push a function whose name the module scope holds (a top-level `fn`, or a
/// `test fn`'s inner fn — both occupy the module's flat namespace).
fn push_scoped<'a>(
    decl: FnDecl<'a>,
    origin: FnOrigin,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    out: &mut Vec<ModuleFn<'a>>,
) {
    if let Some(id) = lookup_scoped_fn(scope, src, interner, decl.name()) {
        out.push(ModuleFn {
            id,
            decl,
            origin,
            enclosing_impl: None,
        });
    }
}

/// Push each method of one `impl` block. Their names are *not* in the module
/// scope — that is the whole reason for the span-keyed table — so identity comes
/// from [`Interner::impl_method_fn`], keyed by the method's name-token span.
fn push_impl_methods<'a>(
    impl_decl: ImplDecl<'a>,
    interner: &Interner,
    out: &mut Vec<ModuleFn<'a>>,
) {
    for decl in impl_decl.methods() {
        let Some(name) = decl.name() else { continue };
        let Some(id) = interner.impl_method_fn(name.span) else {
            continue;
        };
        out.push(ModuleFn {
            id,
            decl,
            origin: FnOrigin::ImplMethod,
            enclosing_impl: Some(impl_decl),
        });
    }
}

/// Look up the `FnId` of a scope-named `fn` / `test fn` decl by its name token.
/// Returns `None` for a malformed (nameless) decl or a decl whose name resolved
/// to a non-`Fn` entry (e.g. a `type` / `fn` collision the linker has already
/// reported under E0304).
pub(crate) fn lookup_scoped_fn(
    scope: &ModuleScope,
    src: &str,
    interner: &mut Interner,
    name: Option<NameToken>,
) -> Option<FnId> {
    let tok = name?;
    let sym = interner.intern(tok.text(src));
    match scope.lookup(sym)?.item {
        ItemRef::Fn(id) => Some(id),
        _ => None,
    }
}
