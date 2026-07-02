//! User-function discovery — the S1 slice's driver half.
//!
//! Codegen can emit a user-defined `fn` call ([`ck_codegen::UserFn`]), but
//! something must first *find* the functions an entry body reaches and lower each
//! to Floor IR with its manifest parameter types. That is this module's job:
//! starting from the entry body (an actor's `spawn` or a `fn main`), it walks the
//! **transitive** set of non-intrinsic `fn` callees, lowers each, and reads its
//! parameter types off the lifted signature (manifest typing — never inferred).
//!
//! Scope: callees are resolved within the entry's own module (the fixture's
//! `emit` lives beside `Main`). A cross-module or non-`Unit`-returning callee is
//! out of this slice's frame — the former is left unlowered (codegen then rejects
//! the call), the latter is an explicit error. Recursion bounds (E0901) belong to
//! a later slice and are not checked here.

use std::collections::{HashMap, HashSet};

use ck_codegen::IntrinsicTargets;
use ck_hir::{FnId, Interner, ItemRef, ModuleScope};
use ck_load::LoadedFile;
use ck_lower::floor_ir::{self, ExprKind, Resolution};
use ck_resolve::{ResolvedModule, lower_body};
use ck_syntax::{DeclHead, FnDecl, SyntaxNode, child_nodes};
use ck_types::{Primitive, Ty};

use crate::compile::{CompileError, Tables};

/// One user function discovered as a (transitive) callee of the entry body,
/// lowered to Floor IR and paired with its manifest parameter types. Owns its
/// Floor IR body; the codegen [`ck_codegen::UserFn`] borrows from it.
pub(crate) struct LoweredUserFn<'a> {
    /// The resolved handle of the function declaration.
    pub fn_id: FnId,
    /// The lowered Floor IR of the function's body block.
    pub body: floor_ir::Body,
    /// The parameter types, in declaration order (read off the signature).
    pub params: Vec<Ty>,
    /// The return type (read off the signature). `Ty::Unit` for the pre-FS4
    /// void callees; a value type (`Int`, a floor newtype handle) for a
    /// value-returning callee (FS4's `roundtrip -> Int`).
    pub ret: Ty,
    /// The source text this fn's body spans index into. Threaded per-fn (not
    /// shared across a whole module) so a callee lowered from a *different* file
    /// than the entry — an effect's bundled mock op (E2) — still recovers its
    /// literal values from the correct source.
    pub src: &'a str,
    /// The [`LocalId`] the first parameter binds to (E5). `0` for an ordinary
    /// callee; a bundled mock op fn is resolved with the effect's `test { }`
    /// items bound as an outer frame first, so its parameters start above them.
    pub param_base: u32,
}

/// The inputs the walk needs beyond the entry body: the entry module's CST,
/// source, scope, and already-resolved bodies (callee bodies are reused from
/// here, not re-resolved), the intrinsic table (to tell a floor leaf from a user
/// callee), and the project-global type tables (manifest parameter types off the
/// signature table + the LC1 per-body `TypeckResults` re-check). Grouped so
/// [`collect_user_fns`] keeps a readable parameter list.
pub(crate) struct DiscoveryCx<'src, 'a> {
    pub tree: &'a SyntaxNode,
    /// The entry file's source. Carries its own lifetime (`'src`) because each
    /// [`LoweredUserFn`] borrows it for the whole compile, outliving the
    /// short-lived borrows (`tables`, `resolved`) of the discovery walk.
    pub src: &'src str,
    pub scope: &'a ModuleScope,
    pub resolved: &'a ResolvedModule,
    pub intrinsics: &'a IntrinsicTargets,
    pub tables: &'a Tables,
}

/// Discover + lower the transitive user-fn callees the `fn main` body `floor`
/// reaches in `f`'s module (S1, the `ckc run <dir>` fn-main path): build the
/// discovery context over the project-global type tables and walk the callee set
/// via [`collect_user_fns`]. A thin wrapper the driver's `try_emit_fn_main`
/// calls so it stays under the R4 function-LoC cap.
///
/// # Errors
/// [`CompileError::Codegen`] if a reachable callee returns a non-`Unit` type
/// (propagated from [`collect_user_fns`]).
pub(crate) fn discover_main_user_fns<'a>(
    f: &'a LoadedFile,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    intrinsics: &IntrinsicTargets,
    tables: &Tables,
    floor: &floor_ir::Body,
    interner: &mut Interner,
) -> Result<Vec<LoweredUserFn<'a>>, CompileError> {
    let cx = DiscoveryCx {
        tree: &f.tree,
        src: &f.src,
        scope,
        resolved,
        intrinsics,
        tables,
    };
    collect_user_fns(floor, &cx, interner)
}

/// Walk the transitive non-intrinsic `fn` callees reachable from `entry_body`,
/// lowering each to Floor IR paired with its manifest parameter types.
///
/// # Errors
/// [`CompileError::Codegen`] if a reachable callee returns a non-`Unit` type
/// (outside this slice's frame — value-returning user fns land later).
pub(crate) fn collect_user_fns<'src>(
    entry_body: &floor_ir::Body,
    cx: &DiscoveryCx<'src, '_>,
    interner: &mut Interner,
) -> Result<Vec<LoweredUserFn<'src>>, CompileError> {
    let decls = fn_decls_by_id(cx.tree, cx.src, cx.scope, interner);

    let mut visited: HashSet<FnId> = HashSet::new();
    let mut worklist: Vec<FnId> = user_callees(entry_body, cx.intrinsics);
    let mut out = Vec::new();

    while let Some(fn_id) = worklist.pop() {
        if !visited.insert(fn_id) {
            continue;
        }
        // A callee not declared in this module is cross-module — out of frame.
        // Leave it unlowered; codegen rejects the call site if it is reached.
        let Some(fn_decl) = decls.get(&fn_id) else {
            continue;
        };
        let Some(&body_idx) = cx.resolved.bodies_by_fn.get(&fn_id) else {
            continue;
        };
        let Some(body_node) = fn_decl.body() else {
            continue;
        };
        // FS4: a value-returning callee is now in frame for a single scalar
        // return — `Unit` (void), an `Int`, or a floor newtype handle (`Region` /
        // `Handle`, which the current type-position resolution leaves as a
        // nominal or `Unknown`). A multi-word return (`String`) is still out of
        // frame.
        let signature = match cx.tables.signatures.fn_signature(fn_id) {
            Some(sig) if is_scalar_return(&sig.ret) => sig,
            Some(_) => {
                return Err(CompileError::Codegen(
                    "ckc: a called user function returns a value outside this slice's \
                     frame (Unit / Int / floor handle only; String and other multi-word \
                     returns land in a later slice)"
                        .to_owned(),
                ));
            }
            None => continue,
        };
        let params = signature.params.clone();
        let ret = signature.ret.clone();

        let body = lower_callee_body((*fn_decl, body_node), fn_id, body_idx, cx, interner)?;
        worklist.extend(user_callees(&body, cx.intrinsics));
        out.push(LoweredUserFn {
            fn_id,
            body,
            params,
            ret,
            src: cx.src,
            param_base: 0,
        });
    }

    Ok(out)
}

/// Lower one discovered callee's body to Floor IR — **typed** (LC1: its
/// `TypeckResults` re-checked against the project-global tables for this exact
/// HIR body) and with its variant facts built from the HIR *before* lowering
/// (LC2/LC5 — arm tags + the per-union mixed layouts the pass folds variant
/// arms and payload constructions through). Binder names are deliberately NOT
/// threaded (as before LC2): a record destructure inside a discovered callee
/// stays out of frame.
fn lower_callee_body(
    decl: (FnDecl<'_>, &SyntaxNode),
    fn_id: FnId,
    body_idx: usize,
    cx: &DiscoveryCx<'_, '_>,
    interner: &mut Interner,
) -> Result<floor_ir::Body, CompileError> {
    let (fn_decl, body_node) = decl;
    let hir = lower_body(body_node, &cx.resolved.bodies[body_idx], cx.src, interner);
    let types = crate::compile::typecheck::fn_body_types(
        fn_decl,
        &hir,
        &cx.resolved.bodies[body_idx],
        fn_id,
        cx.tables,
        cx.src,
        cx.scope,
        interner,
    );
    let variant_facts = crate::compile::maps::build_variant_facts(
        cx.tree,
        cx.src,
        cx.scope,
        &hir,
        interner,
        &cx.tables.payload_types,
    );
    ck_lower::lower_body_with(
        &hir,
        &types,
        cx.src,
        ck_lower::ListMethods::default(),
        &[],
        &variant_facts,
    )
    .map_err(|e| crate::compile::lowering_failed(&e))
}

/// Whether a return type lowers to a **single scalar word** codegen can return
/// (FS4): `Unit` (void), an `Int`, or a floor newtype handle (`Region` /
/// `Handle`, a nominal, or the `Unknown` a cross-module/floor type name currently
/// lifts to). A `String` (two words) or other multi-word return is out of frame.
fn is_scalar_return(ret: &Ty) -> bool {
    matches!(
        ret,
        Ty::Unit
            | Ty::Primitive(Primitive::Int | Primitive::I64)
            | Ty::Nominal { .. }
            | Ty::Unknown
    )
}

/// The non-intrinsic `fn` callees a body references: every `Ref` to an
/// [`ItemRef::Fn`] that is **not** a registered floor intrinsic. Interface ops
/// (`Resolution::Op`) and intrinsic leaves are excluded — they are not user fns.
/// `pub(crate)` so the driver's cross-module provider lowering (FS3) can walk a
/// dispatched provider fn's transitive `Item(Fn)` callees the same way.
pub(crate) fn user_callees(body: &floor_ir::Body, intrinsics: &IntrinsicTargets) -> Vec<FnId> {
    body.iter()
        .filter_map(|e| match e.kind {
            ExprKind::Ref(Resolution::Item(ItemRef::Fn(id))) if !intrinsics.contains(id) => {
                Some(id)
            }
            _ => None,
        })
        .collect()
}

/// Map every top-level `fn` in `tree` to its declaration, keyed by the [`FnId`]
/// its name resolves to in `scope`. Mirrors `ck_resolve`'s per-decl `FnId`
/// lookup; a nameless or non-`Fn`-resolving decl is skipped. `pub(crate)` so the
/// driver's cross-module provider lowering (FS3) can locate a dispatched provider
/// fn's declaration by its `FnId` in any closure module.
pub(crate) fn fn_decls_by_id<'a>(
    tree: &'a SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> HashMap<FnId, FnDecl<'a>> {
    let mut map = HashMap::new();
    for node in child_nodes(tree) {
        let Some(DeclHead::Fn(f)) = DeclHead::from_node(node) else {
            continue;
        };
        let Some(name) = f.name() else {
            continue;
        };
        let sym = interner.intern(name.text(src));
        if let Some(ItemRef::Fn(fn_id)) = scope.lookup(sym).map(|e| e.item) {
            map.insert(fn_id, f);
        }
    }
    map
}
