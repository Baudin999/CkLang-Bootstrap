//! Slice N3 — local & item scope resolution.
//!
//! [`resolve_module_bodies`] walks every function body and `const` initializer
//! in one module, assigning a [`LocalId`] to each binder (`let`, parameters,
//! pattern / `match`-arm / lambda / `for` / `catch` bindings) and resolving
//! every value-position reference to its binder. It implements the locked
//! scope-stack rule (`docs/impl/resolution/N3-local-scope-resolution.md`):
//!
//! - **Lexically-closest-wins.** Lookup walks scope frames inner→outer; the
//!   first frame that binds a name wins. A binder in an inner scope therefore
//!   shadows an enclosing one **silently** — shadowing is a style concern, not
//!   a compiler one, so no diagnostic is emitted.
//! - **Same-scope duplicate is an error.** Two binders for one name in a
//!   single frame (`let x = 1; let x = 2;`, or two like-named parameters) is a
//!   redefinition, not a shadow → **E0305**, naming both binders.
//! - **Unresolved reference.** A single-segment name that resolves to no
//!   binder and no module-level declaration → **E0301**. Multi-segment paths
//!   (`Mod::g`, `Effect::op`) are deferred to qualified-path resolution (N4).
//!
//! Each body is its own `LocalId` space (ids restart at 0 per body and are
//! never compared across bodies). The item scope level (trait generics, actor
//! `state`, `impl` `self`) is part of the locked rule but is empty until those
//! declarations are collected, and the stdlib / primitive scope is gated on the
//! standard library's contents; both are noted in the design doc and resolve to
//! nothing here, so a reference to either currently surfaces as E0301.

use ck_diag::Diagnostic;
use ck_hir::{FnId, Interner, LocalId, ModuleScope, Symbol};
use ck_span::Span;
use ck_syntax::{
    DeclHead, EffectDecl, Expr, NameToken, Pat, PathExpr, RecordExpr, SyntaxNode, classify_expr,
    classify_pat,
};
use std::collections::BTreeMap;
use std::collections::HashMap;

use crate::paths::{PathCx, resolve_constructor_path, resolve_qualified};
use crate::{ProjectEffectTable, ProjectModuleTable, child_nodes};

// What a value-position reference resolves to. The type now lives in the HIR
// substrate (`ck_hir::Resolution`) — all its variants are `ck_hir` handles, and
// the owned HIR carries it on each `Ref` node — and is re-exported here so the
// resolver's public surface is unchanged.
pub use ck_hir::Resolution;

/// One local binder discovered while resolving a body. `LocalId(n)` indexes the
/// owning body's [`ResolvedBody::locals`] at position `n`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LocalData {
    pub name: Symbol,
    /// Span of the binder's name token — the source link for diagnostics.
    pub span: Span,
}

/// The resolution of one body: its locals (indexed by `LocalId`) and the
/// resolution of every value-position reference, keyed by the reference's
/// head-name span (a stable, source-ordered key).
#[derive(Debug, Default)]
pub struct ResolvedBody {
    pub locals: Vec<LocalData>,
    pub resolutions: BTreeMap<Span, Resolution>,
}

/// The result of resolving every body in one module.
///
/// `bodies` is the dense, walk-order arena of [`ResolvedBody`]s; `bodies_by_fn`
/// maps the [`FnId`] of every top-level `fn` / `test fn` to its index in that
/// arena, so the runtime (`ck_eval`) can find the resolved body for a fn it
/// looked up by symbol. The map covers top-level fns only — actor slot
/// bodies, effect-test-block bodies, and `const` initializers are reached via
/// their own structural traversals; tracking those here would duplicate state
/// the resolver already maintains.
#[derive(Debug, Default)]
pub struct ResolvedModule {
    pub bodies: Vec<ResolvedBody>,
    pub diagnostics: Vec<Diagnostic>,
    pub bodies_by_fn: HashMap<FnId, usize>,
}

/// Resolve every function body and `const` initializer in `root` against
/// `scope` (the module's merged symbol table, built by N1 + the linker). The
/// project-global `modules` and `effects` tables let qualified paths reach
/// other modules and effects (N4); `interner` is the shared handle interner, so
/// a reference's interned name matches the symbols `scope` was built with.
#[must_use]
pub fn resolve_module_bodies(
    root: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    modules: &ProjectModuleTable,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
) -> ResolvedModule {
    let mut diagnostics = Vec::new();
    let mut bodies = Vec::new();
    let mut bodies_by_fn: HashMap<FnId, usize> = HashMap::new();
    for node in child_nodes(root) {
        if let Some(decl) = DeclHead::from_node(node) {
            resolve_decl_head(
                decl,
                src,
                scope,
                modules,
                effects,
                interner,
                &mut bodies,
                &mut diagnostics,
                &mut bodies_by_fn,
            );
            continue;
        }
        // Effect declarations are not in `DeclHead` (they live in the
        // project-global effect table, not the module's flat namespace), but
        // their bundled `test { … }` mock block does carry resolvable bodies
        // — slice N7.
        if let Some(eff) = EffectDecl::from_node(node)
            && let Some(block) = eff.test_block()
        {
            crate::test_blocks::resolve_effect_test_block(
                eff,
                block,
                src,
                scope,
                modules,
                effects,
                interner,
                &mut bodies,
                &mut diagnostics,
            );
        }
    }

    ResolvedModule {
        bodies,
        diagnostics,
        bodies_by_fn,
    }
}

/// Resolve one top-level declaration's body (or bodies, for actors). Pulled
/// out of [`resolve_module_bodies`] so the per-kind dispatch fits under the
/// R4 function-LoC cap.
///
/// `bodies_by_fn` is populated here for **top-level** `fn` / `test fn` decls
/// only — actor slot bodies, effect-test-block bodies, and `const` initializers
/// have their own structural traversal paths in the runtime.
#[allow(clippy::too_many_arguments)]
fn resolve_decl_head(
    decl: DeclHead<'_>,
    src: &str,
    scope: &ModuleScope,
    modules: &ProjectModuleTable,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
    bodies: &mut Vec<ResolvedBody>,
    diagnostics: &mut Vec<Diagnostic>,
    bodies_by_fn: &mut HashMap<FnId, usize>,
) {
    match decl {
        // A function: parameters form the body's outermost frame, enclosing
        // the body block (so a body `let` may shadow a parameter).
        DeclHead::Fn(f) => {
            if let Some(fn_id) = lookup_decl_fn(scope, src, interner, f.name()) {
                bodies_by_fn.insert(fn_id, bodies.len());
            }
            let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
            resolve_fn(&mut resolver, f);
            bodies.push(resolver.finish(diagnostics));
        }
        // A top-level `test fn` (slice N7): identical resolution to a regular
        // fn — the `kind: Test` marker on its FnId is the only semantic
        // difference, and that is recorded at collection time.
        DeclHead::Test(t) => {
            let inner = t.inner_fn();
            if let Some(fn_id) = inner.and_then(|f| lookup_decl_fn(scope, src, interner, f.name()))
            {
                bodies_by_fn.insert(fn_id, bodies.len());
            }
            let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
            if let Some(inner) = inner {
                resolve_fn(&mut resolver, inner);
            }
            bodies.push(resolver.finish(diagnostics));
        }
        // A `const`: its initializer is a self-contained body (it can open
        // its own scopes via a block or lambda, but has no parameters).
        DeclHead::Const(c) => {
            let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
            if let Some(value) = c.value() {
                resolver.resolve_expr(value);
            }
            bodies.push(resolver.finish(diagnostics));
        }
        // An `actor` declaration (slice N8): the resolver collects the
        // per-actor item scope (state fields, root consts, helpers) and lowers
        // every slot body through it; E0306 fires on duplicate single-kind
        // slots (`spawn`, `despawn`). The actor-context `test { … }` slot
        // reuses N7's test-block lowering.
        DeclHead::Actor(a) => {
            crate::actors::resolve_actor_decl(
                a,
                src,
                scope,
                modules,
                effects,
                interner,
                bodies,
                diagnostics,
            );
        }
        // Type declarations with no resolvable body: `record` / `data` /
        // `newtype` (opaque) / `type` (an alias target is a type position, not
        // a value body). Their generic params and shapes are collected at N1.
        //
        // A `trait` holds method *signatures* only (no bodies). An `impl`'s
        // method bodies are real value bodies, but resolving and type-checking
        // them is a later TY4 slice; the TY4a coherence pass reads only the
        // impl header (`trait_name` / `self_type_name`), so neither pushes a
        // body slot here.
        DeclHead::Record(_)
        | DeclHead::Data(_)
        | DeclHead::Newtype(_)
        | DeclHead::TypeAlias(_)
        | DeclHead::Trait(_)
        | DeclHead::Impl(_) => {}
    }
}

/// Look the `FnId` of a top-level `fn` / `test fn` decl up in the module's
/// symbol table by its name token. Returns `None` for a malformed (nameless)
/// decl or a decl whose name resolved to a non-`Fn` entry (e.g. a `type` and
/// `fn` collision the linker has already reported under E0304).
fn lookup_decl_fn(
    scope: &ModuleScope,
    src: &str,
    interner: &mut Interner,
    name: Option<NameToken>,
) -> Option<ck_hir::FnId> {
    let tok = name?;
    let sym = interner.intern(tok.text(src));
    let entry = scope.lookup(sym)?;
    match entry.item {
        ck_hir::ItemRef::Fn(id) => Some(id),
        _ => None,
    }
}

/// Resolve a function's body: push a frame, bind every parameter into it,
/// resolve the body block (a body `let` may shadow a parameter, hence one
/// outermost frame for params), then pop.
pub(crate) fn resolve_fn(resolver: &mut BodyResolver, f: ck_syntax::FnDecl<'_>) {
    resolver.push_frame();
    for param in f.params() {
        resolver.bind(param.name());
    }
    if let Some(body) = f.body() {
        resolver.resolve_expr(body);
    }
    resolver.pop_frame();
}

/// One item inside a test block: its interned name plus the span of its name
/// token. Pre-N3-frame data — [`BodyResolver::push_outer_bindings`] consumes
/// these to thread a test-block-item frame above each contained body
/// ([`crate::test_blocks`], slice N7).
#[derive(Clone, Copy, Debug)]
pub(crate) struct TestBlockItem {
    pub(crate) name: Symbol,
    pub(crate) span: Span,
}

/// The per-body resolution state: the scope-frame stack plus the locals,
/// reference resolutions, and diagnostics accumulated while walking one body.
/// `pub(crate)` so [`crate::test_blocks`] can drive its own bodies through the
/// same resolver (slice N7's effect-context test block).
pub(crate) struct BodyResolver<'a> {
    src: &'a str,
    scope: &'a ModuleScope,
    modules: &'a ProjectModuleTable,
    effects: &'a ProjectEffectTable,
    interner: &'a mut Interner,
    /// Inner→outer scope frames; each maps a bound name to its `LocalId`.
    frames: Vec<HashMap<Symbol, LocalId>>,
    locals: Vec<LocalData>,
    resolutions: BTreeMap<Span, Resolution>,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> BodyResolver<'a> {
    pub(crate) fn new(
        src: &'a str,
        scope: &'a ModuleScope,
        modules: &'a ProjectModuleTable,
        effects: &'a ProjectEffectTable,
        interner: &'a mut Interner,
    ) -> Self {
        Self {
            src,
            scope,
            modules,
            effects,
            interner,
            frames: Vec::new(),
            locals: Vec::new(),
            resolutions: BTreeMap::new(),
            diagnostics: Vec::new(),
        }
    }

    pub(crate) fn push_frame(&mut self) {
        self.frames.push(HashMap::new());
    }

    pub(crate) fn pop_frame(&mut self) {
        self.frames.pop();
    }

    /// Push a frame pre-bound with the given test-block items, one fresh
    /// [`LocalId`] per item (slice N7). Used by
    /// [`crate::test_blocks::resolve_effect_test_block`] to thread the
    /// test-block's `state` fields, `seed fn`s, and op fns above each
    /// contained body — so a bare reference inside an op body resolves
    /// against the test-block-item scope before falling back to the module.
    /// Duplicate names were already filtered out at collection (E0305).
    pub(crate) fn push_outer_bindings(&mut self, items: &[TestBlockItem]) {
        let mut frame = HashMap::new();
        for item in items {
            let id =
                LocalId(u32::try_from(self.locals.len()).expect("ck_resolve: LocalId overflow"));
            self.locals.push(LocalData {
                name: item.name,
                span: item.span,
            });
            frame.insert(item.name, id);
        }
        self.frames.push(frame);
    }

    /// Resolve an expression / statement-position node, opening scopes and
    /// introducing binders as their constructs dictate.
    pub(crate) fn resolve_expr(&mut self, node: &SyntaxNode) {
        match classify_expr(node) {
            Expr::Reference(path) => self.resolve_ref(path),
            Expr::Block(block) => {
                self.push_frame();
                for item in block.items() {
                    self.resolve_expr(item);
                }
                self.pop_frame();
            }
            Expr::Lambda(lambda) => {
                self.push_frame();
                for param in lambda.params() {
                    self.bind(param.name());
                }
                if let Some(body) = lambda.body() {
                    self.resolve_expr(body);
                }
                self.pop_frame();
            }
            Expr::Match(m) => self.resolve_match(m),
            Expr::For(f) => {
                // The iterable is evaluated before the binder is in scope.
                if let Some(iterable) = f.iterable() {
                    self.resolve_expr(iterable);
                }
                self.push_frame();
                if let Some(pattern) = f.pattern() {
                    self.bind_pattern(pattern);
                }
                if let Some(body) = f.body() {
                    self.resolve_expr(body);
                }
                self.pop_frame();
            }
            Expr::Catch(c) => {
                self.push_frame();
                if let Some(pattern) = c.pattern() {
                    self.bind_pattern(pattern);
                }
                if let Some(body) = c.body() {
                    self.resolve_expr(body);
                }
                self.pop_frame();
            }
            Expr::Let(l) => {
                // The right-hand side resolves in the scope *before* the
                // binder is introduced (so `let x = x` reads the outer `x`).
                if let Some(value) = l.value() {
                    self.resolve_expr(value);
                }
                if let Some(pattern) = l.pattern() {
                    self.bind_pattern(pattern);
                }
            }
            Expr::Other(other) => {
                if let Some(rec) = RecordExpr::from_node(other) {
                    self.resolve_record(rec);
                } else {
                    for child in child_nodes(other) {
                        self.resolve_expr(child);
                    }
                }
            }
        }
    }

    /// Resolve a record-construction literal (`R { f: v }`, `Mod::T { … }`, or
    /// the anonymous `{ f: v }` `with`-update form). The head type path is a
    /// *constructor*, not a value — a qualified head (`Error::OutOfMemory`)
    /// resolves to its type via [`resolve_constructor_path`] rather than tripping
    /// N4's value-position wrong-kind check; a bare head (`LogLine`) resolves as
    /// a single-segment reference, exactly as it did under the generic walk. The
    /// field *values* are ordinary value expressions; the field *names* are a
    /// type-stage concern and are not resolved here.
    fn resolve_record(&mut self, rec: RecordExpr<'_>) {
        if let Some(head) = rec.head().and_then(PathExpr::from_node) {
            if head.is_qualified() {
                let cx = PathCx {
                    src: self.src,
                    current: self.scope.module(),
                    modules: self.modules,
                    effects: self.effects,
                    current_scope: self.scope,
                };
                let outcome =
                    resolve_constructor_path(&cx, head, self.interner, &mut self.diagnostics);
                if let (Some(res), Some(seg)) = (outcome, head.head()) {
                    self.resolutions.insert(seg.span, res);
                }
            } else {
                self.resolve_ref(head);
            }
        }
        for field in rec.fields() {
            if let Some(value) = field.value() {
                self.resolve_expr(value);
            }
        }
    }

    /// Resolve a `match`: the scrutinee in the enclosing scope, then each arm
    /// (pattern + guard + body) in its own frame.
    fn resolve_match(&mut self, m: ck_syntax::MatchExpr<'_>) {
        if let Some(scrutinee) = m.scrutinee() {
            self.resolve_expr(scrutinee);
        }
        for arm in m.arms() {
            self.push_frame();
            if let Some(pattern) = arm.pattern() {
                self.bind_pattern(pattern);
            }
            if let Some(guard) = arm.guard() {
                self.resolve_expr(guard);
            }
            if let Some(body) = arm.body() {
                self.resolve_expr(body);
            }
            self.pop_frame();
        }
    }

    /// Introduce every binder of `node` into the current (top) frame.
    /// `pub(crate)` so [`crate::actors`] can bind a `receive<T>(pattern)`
    /// slot's pattern through the same machinery (slice N8).
    pub(crate) fn bind_pattern_node(&mut self, node: &SyntaxNode) {
        self.bind_pattern(node);
    }

    /// Introduce every binder of `node` into the current (top) frame.
    fn bind_pattern(&mut self, node: &SyntaxNode) {
        match classify_pat(node) {
            Pat::Ident(p) => self.bind(p.name()),
            // The head of a constructor pattern is a reference resolved by the
            // qualified-path pass (N4); only its sub-patterns bind here.
            Pat::Cons(c) => {
                for sub in c.subpatterns() {
                    self.bind_pattern(sub);
                }
            }
            // Pun `name` binds `name`; explicit `field: pat` binds the nested
            // pattern (the field name is a record field, resolved by types).
            Pat::Field(fp) => match fp.value() {
                Some(inner) => self.bind_pattern(inner),
                None => self.bind(fp.name()),
            },
            Pat::Rest(r) => self.bind(r.binder()),
            Pat::TypeAssert(t) => {
                if let Some(inner) = t.inner() {
                    self.bind_pattern(inner);
                }
            }
            Pat::List(l) => {
                for el in l.elements() {
                    self.bind_pattern(el);
                }
            }
            // `_`, literals, and unrecognized (error-recovery) nodes bind
            // nothing.
            Pat::Wildcard | Pat::Literal | Pat::Other => {}
        }
    }

    /// Bind `name` into the current frame, allocating a fresh `LocalId`. A name
    /// already bound *in the same frame* is a redefinition → **E0305**; the
    /// first binding is kept so later references still resolve.
    pub(crate) fn bind(&mut self, name: Option<NameToken>) {
        let Some(tok) = name else {
            return;
        };
        if self.frames.is_empty() {
            return;
        }
        let text = tok.text(self.src);
        let sym = self.interner.intern(text);
        if let Some(existing) = self.frames.last().and_then(|f| f.get(&sym).copied()) {
            let original = self.locals[existing.0 as usize].span;
            self.diagnostics
                .push(duplicate_binding(text, tok.span, original));
            return;
        }
        let id = LocalId(u32::try_from(self.locals.len()).expect("ck_resolve: LocalId overflow"));
        self.locals.push(LocalData {
            name: sym,
            span: tok.span,
        });
        if let Some(frame) = self.frames.last_mut() {
            frame.insert(sym, id);
        }
    }

    /// Resolve one value-position reference: a local binder (inner→outer), else
    /// a module-level declaration, else **E0301**. A qualified path
    /// (`Mod::item`, `Effect::op`) is handed to the N4 path resolver.
    fn resolve_ref(&mut self, path: PathExpr<'_>) {
        if path.is_qualified() {
            self.resolve_qualified_ref(path);
            return;
        }
        let Some(tok) = path.head() else {
            return;
        };
        let text = tok.text(self.src);
        let sym = self.interner.intern(text);
        let resolution = if let Some(local) = self.lookup_local(sym) {
            Resolution::Local(local)
        } else if let Some(entry) = self.scope.lookup(sym) {
            Resolution::Item(entry.item)
        } else {
            self.diagnostics.push(unresolved_name(text, tok.span));
            Resolution::Unresolved
        };
        self.resolutions.insert(tok.span, resolution);
    }

    /// Resolve a qualified path (N4) and record its outcome at the head span —
    /// the same stable, source-ordered key single-segment references use. A
    /// `None` outcome is a *deferred* path (a data-variant access) that no pass
    /// records yet; it is left out of the resolution map deliberately.
    fn resolve_qualified_ref(&mut self, path: PathExpr<'_>) {
        let cx = PathCx {
            src: self.src,
            current: self.scope.module(),
            modules: self.modules,
            effects: self.effects,
            current_scope: self.scope,
        };
        let outcome = resolve_qualified(&cx, path, self.interner, &mut self.diagnostics);
        if let (Some(res), Some(head)) = (outcome, path.head()) {
            self.resolutions.insert(head.span, res);
        }
    }

    /// Walk frames inner→outer; the first that binds `sym` wins
    /// (lexically-closest-wins).
    fn lookup_local(&self, sym: Symbol) -> Option<LocalId> {
        self.frames.iter().rev().find_map(|f| f.get(&sym).copied())
    }

    /// Drain this body's diagnostics into `diags` and return its resolution.
    pub(crate) fn finish(self, diags: &mut Vec<Diagnostic>) -> ResolvedBody {
        diags.extend(self.diagnostics);
        ResolvedBody {
            locals: self.locals,
            resolutions: self.resolutions,
        }
    }
}

/// Build the **E0305** diagnostic: a primary error on the duplicate binder plus
/// a "first bound here" label on the original.
fn duplicate_binding(name: &str, duplicate_span: Span, original_span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0305",
        format!("duplicate binding `{name}` in the same scope"),
        duplicate_span,
    )
    .with_label(original_span, format!("`{name}` first bound here"))
}

/// Build the **E0301** diagnostic: an unresolved single-segment reference.
fn unresolved_name(name: &str, span: Span) -> Diagnostic {
    Diagnostic::error("E0301", format!("cannot find `{name}` in this scope"), span)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FileRole, ModuleFile, link_project};
    use ck_hir::ItemRef;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    /// Parse, link the single page as one impl-only module, then resolve its
    /// bodies — the real N1→L3/L4→N3/N4 pipeline a single-page build runs.
    /// The project effect table is empty here; effect-op resolution is covered
    /// by the qualified-path tests that build one.
    fn resolve(src: &str) -> (ResolvedModule, Interner) {
        let file = FileId(0);
        let parsed = parse(file, lex(file, src));
        let mut interner = Interner::new();
        let linked = link_project(
            [ModuleFile {
                tree: &parsed.tree,
                src,
                role: FileRole::Impl,
            }],
            &mut interner,
        );
        assert!(
            linked.diagnostics.is_empty(),
            "link erred: {:?}",
            linked.diagnostics
        );
        let (_, scope) = linked.modules.iter().next().expect("one linked module");
        let effects = ProjectEffectTable::default();
        let resolved = resolve_module_bodies(
            &parsed.tree,
            src,
            scope,
            &linked.modules,
            &effects,
            &mut interner,
        );
        (resolved, interner)
    }

    /// Every reference resolution in `body`, paired with its source text, in
    /// source order (the `BTreeMap` is span-keyed).
    fn refs<'a>(body: &ResolvedBody, src: &'a str) -> Vec<(&'a str, Resolution)> {
        body.resolutions
            .iter()
            .map(|(span, res)| (&src[span.start.to_usize()..span.end.to_usize()], *res))
            .collect()
    }

    fn local_name<'a>(body: &ResolvedBody, interner: &'a Interner, id: LocalId) -> &'a str {
        interner.resolve(body.locals[id.0 as usize].name)
    }

    #[test]
    fn parameter_and_let_references_resolve_to_their_binders() {
        let src = "mod M\nfn f(a: Int) -> Int { let b = a; b }\n";
        let (out, interner) = resolve(src);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let body = &out.bodies[0];
        let rs = refs(body, src);
        // `a` (in `let b = a`) → the parameter; `b` (trailing) → the `let`.
        assert_eq!(rs.len(), 2);
        let Resolution::Local(a) = rs[0].1 else {
            panic!("`a` should be a local: {:?}", rs[0]);
        };
        assert_eq!((rs[0].0, local_name(body, &interner, a)), ("a", "a"));
        let Resolution::Local(b) = rs[1].1 else {
            panic!("`b` should be a local: {:?}", rs[1]);
        };
        assert_eq!((rs[1].0, local_name(body, &interner, b)), ("b", "b"));
    }

    #[test]
    fn inner_scope_shadow_resolves_closest_and_is_silent() {
        // The inner block re-binds `p`; the trailing `p` must resolve to the
        // inner binder, with NO diagnostic (shadowing is silent at the compiler).
        let src = "mod M\nfn f() -> Int { let p = 1; { let p = 2; p } }\n";
        let (out, _) = resolve(src);
        assert!(
            out.diagnostics.is_empty(),
            "nested shadow must be silent: {:?}",
            out.diagnostics
        );
        let body = &out.bodies[0];
        // Two `p` binders allocated outer-first; trailing `p` resolves to the
        // inner one (LocalId 1), not the outer (LocalId 0).
        let rs = refs(body, src);
        assert_eq!(rs, vec![("p", Resolution::Local(LocalId(1)))]);
    }

    #[test]
    fn same_scope_duplicate_let_fires_e0305_naming_both() {
        let src = "mod M\nfn f() -> Int { let x = 1; let x = 2; x }\n";
        let (out, _) = resolve(src);
        assert_eq!(out.diagnostics.len(), 1);
        let diag = &out.diagnostics[0];
        assert_eq!(diag.code, "E0305");
        assert_eq!(diag.labels.len(), 1, "names the first binding");
        assert!(
            diag.labels[0].span.start < diag.span.start,
            "label points at the earlier binder"
        );
        // The reference still resolves — to the first (kept) binding.
        let rs = refs(&out.bodies[0], src);
        assert_eq!(rs, vec![("x", Resolution::Local(LocalId(0)))]);
    }

    #[test]
    fn duplicate_parameter_fires_e0305() {
        let src = "mod M\nfn f(x: Int, x: Int) -> Int { x }\n";
        let (out, _) = resolve(src);
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0305");
    }

    #[test]
    fn unknown_reference_fires_e0301() {
        let src = "mod M\nfn f() -> Int { nope }\n";
        let (out, _) = resolve(src);
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0301");
        let rs = refs(&out.bodies[0], src);
        assert_eq!(rs, vec![("nope", Resolution::Unresolved)]);
    }

    #[test]
    fn reference_to_module_level_declaration_resolves_to_item() {
        // `g` is not a local; it resolves through the module symbol table.
        let src = "mod M\nfn f() -> Int { g() }\n\nfn g() -> Int { 1 }\n";
        let (out, _) = resolve(src);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let rs = refs(&out.bodies[0], src);
        assert_eq!(rs.len(), 1);
        assert_eq!(rs[0].0, "g");
        assert!(matches!(rs[0].1, Resolution::Item(ItemRef::Fn(_))));
    }

    #[test]
    fn let_rhs_resolves_in_scope_before_the_new_binder() {
        // `let x = x;` — the RHS `x` reads the parameter (outer), then the
        // body binder shadows it; the trailing `x` reads the body binder.
        let src = "mod M\nfn f(x: Int) -> Int { let x = x; x }\n";
        let (out, _) = resolve(src);
        assert!(
            out.diagnostics.is_empty(),
            "param→body is a shadow, not a same-scope dup: {:?}",
            out.diagnostics
        );
        let rs = refs(&out.bodies[0], src);
        // RHS `x` (earlier span) → parameter (LocalId 0); trailing `x` → the
        // body `let` (LocalId 1).
        assert_eq!(
            rs,
            vec![
                ("x", Resolution::Local(LocalId(0))),
                ("x", Resolution::Local(LocalId(1))),
            ]
        );
    }

    #[test]
    fn lambda_for_and_match_binders_resolve() {
        // Lambda parameter, `for` binder, and `match`-arm binder each resolve
        // inside their own scope.
        // Lambda params carry a mandatory type annotation (parser slice #40);
        // the annotation is a type position, so it adds no value-reference.
        let lambda = "mod M\nfn f() -> Int { let g = (y: Int) => y; g(0) }\n";
        let (out, interner) = resolve(lambda);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let rs = refs(&out.bodies[0], lambda);
        // `y` (lambda body) → the lambda param; `g` (call) → the `let`.
        let Resolution::Local(y) = rs[0].1 else {
            panic!("lambda body `y` should be a local: {:?}", rs[0]);
        };
        assert_eq!(
            (rs[0].0, local_name(&out.bodies[0], &interner, y)),
            ("y", "y")
        );

        let matched = "mod M\nfn f(xs: List<Int>) -> Int { match xs { [a] -> a, _ -> 0 } }\n";
        let (out, interner) = resolve(matched);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let rs = refs(&out.bodies[0], matched);
        // scrutinee `xs` → parameter; arm body `a` → the list-pattern binder.
        assert_eq!(rs[0].0, "xs");
        assert!(matches!(rs[0].1, Resolution::Local(_)));
        let Resolution::Local(a) = rs[1].1 else {
            panic!("arm body `a` should be a local: {:?}", rs[1]);
        };
        assert_eq!(
            (rs[1].0, local_name(&out.bodies[0], &interner, a)),
            ("a", "a")
        );
    }

    #[test]
    fn const_initializer_is_a_resolved_body() {
        let src = "mod M\nconst K: Int = base;\n";
        let (out, _) = resolve(src);
        // `base` is undefined → E0301 inside the const initializer body.
        assert_eq!(out.bodies.len(), 1);
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0301");
    }
}
