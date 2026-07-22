//! Slice N3 — local & item scope resolution.
//!
//! [`resolve_module_bodies`] walks every function body and `const` initializer
//! in one module, assigning a [`LocalId`] to each binder (`let`, parameters,
//! pattern / `match`-arm / lambda / `for` / `trap` bindings) and resolving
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
    DeclHead, EffectDecl, Expr, ModuleHeader, NameToken, Pat, PathExpr, RecordExpr, SyntaxNode,
    classify_expr, classify_pat,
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
#[derive(Clone, Debug, Default)]
pub struct ResolvedBody {
    pub locals: Vec<LocalData>,
    pub resolutions: BTreeMap<Span, Resolution>,
}

/// The result of resolving every body in one module.
///
/// `bodies` is the dense, walk-order arena of [`ResolvedBody`]s; `bodies_by_fn`
/// maps the [`FnId`] of every top-level `fn` / `test fn` to its index in that
/// arena, so the runtime (the codegen path) can find the resolved body for a fn
/// it looked up by symbol. The map covers top-level fns only — actor slot
/// bodies, effect-test-block bodies, and `const` initializers are reached via
/// their own structural traversals; tracking those here would duplicate state
/// the resolver already maintains.
#[derive(Debug, Default)]
pub struct ResolvedModule {
    pub bodies: Vec<ResolvedBody>,
    pub diagnostics: Vec<Diagnostic>,
    pub bodies_by_fn: HashMap<FnId, usize>,
    /// Each `record` field `= default` initializer, resolved as a
    /// self-contained body (the `const`-initializer pattern: module scope, no
    /// parameters) and keyed by the **default value expression's span**. A
    /// span is a stable, source-ordered key TY6 re-derives by walking the same
    /// CST ([`ck_syntax::RecordField::value`]) — so this side-channel stays out
    /// of the fragile source-order `bodies` cursor the fn walk indexes by.
    /// `data`-variant payload and `trait` field defaults are rejected (E0308),
    /// not stored. Actor `state` field defaults flow through here too.
    pub field_defaults: BTreeMap<Span, ResolvedBody>,
    /// Each actor `spawn` / `despawn` / `http` slot body, resolved against its
    /// actor item scope and keyed by the **slot body block's span**. Like
    /// [`Self::field_defaults`], a span is a stable, source-ordered key the
    /// driver re-derives by walking the same CST
    /// ([`ck_syntax::ActorMethodSlot::body`]) — so the codegen path can recover a
    /// `spawn` slot's resolved body to lower as the actor's behavior, without an
    /// `FnId` (slots have none) and off the fragile source-order `bodies` cursor.
    pub slot_bodies: BTreeMap<Span, ResolvedBody>,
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
    let mut field_defaults: BTreeMap<Span, ResolvedBody> = BTreeMap::new();
    let mut slot_bodies: BTreeMap<Span, ResolvedBody> = BTreeMap::new();
    // The floor-intrinsic membership check (E0309) for every `= intrinsic`-bodied
    // fn in this file — a self-contained pass over the module's own name.
    collect_unknown_intrinsics(root, src, &mut diagnostics);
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
                &mut field_defaults,
                &mut slot_bodies,
            );
            // Field `= default` initializers (a record's into the side-channel;
            // a misplaced trait/data default → E0308) are span-keyed, off the
            // `bodies` cursor `resolve_decl_head` drives.
            crate::field_defaults::resolve_decl_field_defaults(
                decl,
                src,
                scope,
                modules,
                effects,
                interner,
                &mut field_defaults,
                &mut diagnostics,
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
        field_defaults,
        slot_bodies,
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
    field_defaults: &mut BTreeMap<Span, ResolvedBody>,
    slot_bodies: &mut BTreeMap<Span, ResolvedBody>,
) {
    match decl {
        // A function (an `= intrinsic` body skips resolution — E0309 is separate).
        DeclHead::Fn(f) => {
            if let Some(fn_id) = lookup_decl_fn(scope, src, interner, f.name()) {
                bodies_by_fn.insert(fn_id, bodies.len());
            }
            let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
            resolve_fn(&mut resolver, f);
            bodies.push(resolver.finish(diagnostics));
        }
        // A top-level `test fn` (N7): resolved identically to a regular fn (the
        // `kind: Test` marker on its FnId is the only difference).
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
        // A `const`: its initializer is a self-contained body (no parameters).
        DeclHead::Const(c) => {
            let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
            if let Some(value) = c.value() {
                resolver.resolve_expr(value);
            }
            bodies.push(resolver.finish(diagnostics));
        }
        // An `actor` (N8): its fn-shaped slot bodies join `bodies_by_fn` (slot-fn law).
        DeclHead::Actor(a) => crate::actors::resolve_actor_decl(
            a,
            src,
            scope,
            modules,
            effects,
            interner,
            bodies,
            diagnostics,
            field_defaults,
            slot_bodies,
            bodies_by_fn,
        ),
        // An `impl` block's method bodies join the `FnId` spine (T-1b, `bodies_by_fn`).
        DeclHead::Impl(impl_decl) => resolve_impl_bodies(
            impl_decl,
            src,
            scope,
            modules,
            effects,
            interner,
            bodies,
            diagnostics,
            bodies_by_fn,
        ),
        // Type declarations with no resolvable value body. Field `= default`
        // initializers are the separate `crate::field_defaults` walk.
        DeclHead::Record(_)
        | DeclHead::Data(_)
        | DeclHead::Newtype(_)
        | DeclHead::TypeAlias(_)
        | DeclHead::Trait(_) => {}
    }
}

/// Resolve every method body of one `impl` block (T-1b). Each method is a full
/// `fn` body (parameters form the outermost frame, enclosing the body block);
/// it is located by the `FnId` N1 minted for it, keyed by the method's
/// name-token span ([`ck_hir::Interner::impl_method_fn`]) — so `bodies_by_fn`
/// carries the same handle the signature lift and driver discovery re-derive
/// from the CST. A method whose `FnId` N1 never minted (a malformed, nameless
/// method) is skipped.
///
/// The impl head's type arguments would bind into the vacant **item scope**
/// level for a generic impl (`impl Concat<String<sa>, …>`), but a concrete v0
/// impl (`impl Ord<Money>`) names only concrete types, so nothing binds there
/// yet — the generic-impl binder scope is the deferred (d) monomorphization
/// sub-slice.
#[allow(clippy::too_many_arguments)]
fn resolve_impl_bodies(
    impl_decl: ck_syntax::ImplDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    modules: &ProjectModuleTable,
    effects: &ProjectEffectTable,
    interner: &mut Interner,
    bodies: &mut Vec<ResolvedBody>,
    diagnostics: &mut Vec<Diagnostic>,
    bodies_by_fn: &mut HashMap<FnId, usize>,
) {
    for method in impl_decl.methods() {
        let Some(name) = method.name() else {
            continue;
        };
        let Some(fn_id) = interner.impl_method_fn(name.span) else {
            continue;
        };
        bodies_by_fn.insert(fn_id, bodies.len());
        let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
        resolve_fn(&mut resolver, method);
        bodies.push(resolver.finish(diagnostics));
    }
    // Impl const members (`const markers = [ Marker::Prefix("#") ]`,
    // `const pattern = `…``, `plan_literals` §2) resolve as ordinary
    // self-contained initializer bodies — the same `const`-initializer pattern a
    // record field default (`crate::field_defaults`) rides: module scope, no
    // parameters. Resolving them here is what surfaces (and now closes) the
    // cross-root-unit variant-path law: `Marker` is a `data` type in `LiteralDSL`,
    // named unqualified from `Types`, so `Marker::Prefix` resolves through the
    // project-global nominal roster (`crate::paths` — the `Other`-head branch).
    // The initializer's VALUE typing stays deferred with every other `const` (the
    // const-annotation lift); the settle pass reads the marker/pattern content off
    // the CST. A backtick `pattern` self-types fail-soft to `Unknown` (no
    // expectation threaded), so it raises nothing here.
    for const_slot in impl_decl.consts() {
        if let Some(value) = const_slot.value() {
            let mut resolver = BodyResolver::new(src, scope, modules, effects, interner);
            resolver.resolve_expr(value);
            resolver.finish(diagnostics);
        }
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
            Expr::Trap(c) => {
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
            Expr::Other(other) => self.resolve_other_expr(other),
        }
    }

    /// Resolve an expression node not special-cased by [`Self::resolve_expr`]: a
    /// record literal, a bare-angle qualified trait call, or the generic
    /// recurse-into-children default. The trait call resolves only its
    /// **argument** expressions — its callee is a *type* path, not a value
    /// (resolving it as one would misclassify it, cascading E0301). The trait
    /// call lowers to a data-last `MethodCall` whose dispatch the type stage
    /// settles (coherence, §1b / debt #33). `<Actor>::spawn(args)` is now an
    /// ordinary `CallExpr` — its callee path resolves through the generic
    /// `Actor::slot` arm ([`crate::paths`]), no bespoke handling here.
    fn resolve_other_expr(&mut self, other: &SyntaxNode) {
        if self.resolve_state_form(other) {
            return;
        }
        if let Some(rec) = RecordExpr::from_node(other) {
            self.resolve_record(rec);
        } else if crate::trait_call::qualified_trait_call_callee(other).is_some() {
            if let Some(call) = ck_syntax::CallExpr::from_node(other) {
                for arg in call.args() {
                    self.resolve_expr(arg);
                }
            }
        } else {
            for child in child_nodes(other) {
                self.resolve_expr(child);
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
                self.resolve_constructor_bare_head(head);
            }
        }
        for field in rec.fields() {
            if let Some(value) = field.value() {
                self.resolve_expr(value);
            }
        }
    }

    /// Resolve a **bare** record-constructor head (`Region { … }`). Like
    /// [`Self::resolve_ref`] it prefers a local binder then the current module's
    /// scope, but a full miss falls back to the project-global nominal roster
    /// ([`Interner::nominal_id`]): a floor / stdlib record declared in another
    /// unit (`Region`, declared in `Floor`) resolves to its canonical type here
    /// — the constructor-position twin of the type lift's cross-unit fallback
    /// (`ck_types::lift::lift_scope_head`), so `Alloc.ck`'s `Region { … }`
    /// builds the floor's record by the one nominal law rather than an E0301.
    fn resolve_constructor_bare_head(&mut self, path: PathExpr<'_>) {
        let Some(tok) = path.head() else {
            return;
        };
        let text = tok.text(self.src);
        let sym = self.interner.intern(text);
        let resolution = if let Some(local) = self.lookup_local(sym) {
            Resolution::Local(local)
        } else if let Some(entry) = self.scope.lookup(sym) {
            Resolution::Item(entry.item)
        } else if let Some(id) = self.interner.nominal_id(sym) {
            Resolution::Item(ck_hir::ItemRef::Type(id))
        } else {
            self.diagnostics.push(unresolved_name(text, tok.span));
            Resolution::Unresolved
        };
        self.resolutions.insert(tok.span, resolution);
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

    /// Bind a **compiler-introduced** name (no source token) into the current
    /// frame — the ambient `sender` every `receive` body carries
    /// (`docs/actors.md` · "Inside any receive"). The binder inherits `span`
    /// (the enclosing slot's keyword) per the projection invariant: a
    /// synthesized binding still blames a source location. No E0305 check:
    /// the ambient binding is pushed first into a fresh frame, so it can
    /// never collide; a *user* binder of the same name in the same frame
    /// collides against it through the ordinary [`Self::bind`] path.
    pub(crate) fn bind_synthetic(&mut self, name: &str, span: Span) {
        let sym = self.interner.intern(name);
        let id = LocalId(u32::try_from(self.locals.len()).expect("ck_resolve: LocalId overflow"));
        self.locals.push(LocalData { name: sym, span });
        if let Some(frame) = self.frames.last_mut() {
            frame.insert(sym, id);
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
            // §1b two-surface disambiguation (owner ruled resolve-time): a
            // qualified path whose HEAD names a local/param value is the
            // coercion turbofish `x::T` (a value converted into the named
            // target), NOT a module/type path access. Record the local at the
            // head span — the type stage reads the coercion target off the
            // trailing segment(s). A module/type head proceeds to path access
            // unchanged. The parser stays uniform; the split is here, by what
            // the head names.
            if let Some(head) = path.head() {
                let sym = self.interner.intern(head.text(self.src));
                if let Some(local) = self.lookup_local(sym) {
                    self.resolutions.insert(head.span, Resolution::Local(local));
                    return;
                }
            }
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
        } else if let Some(id) = self.interner.nominal_id(sym) {
            // A bare reference that misses locally and in module scope but names
            // a project-global nominal (a root/stdlib type declared in another
            // unit — `String`, `Money`) resolves to that type: the value-position
            // twin of the constructor-head fallback ([`resolve_constructor_bare_head`])
            // and of the type lift's cross-unit `nominal_id` fallback. This is
            // what lets a `newtype` name stand in CALL position as a constructor
            // `N(r)` (the type stage types the call — `crate::construct` /
            // `synth_call`). A stray type used as a bare value still lands as
            // `Item(Type)` → `Unknown` at the type stage, exactly as an in-scope
            // type name already does — no new value-position acceptance.
            Resolution::Item(ck_hir::ItemRef::Type(id))
        } else if text == "sizeof" && let Some(fid) = self.ambient_sizeof() {
            // The ambient `sizeof::<T>()` builtin (owner, 2026-07-22): a bare
            // compile-time size query, resolvable UNQUALIFIED everywhere — the
            // fn is declared once in `Prelude.ck`, reached here by name like a
            // language primitive (the `size_of` leaf's successor). A user's own
            // `sizeof` (a local or a same-module decl) shadows it, because both
            // the local and module-scope lookups run first. Every call folds to
            // an `iconst` in the driver.
            Resolution::Item(ck_hir::ItemRef::Fn(fid))
        } else {
            self.diagnostics.push(unresolved_name(text, tok.span));
            Resolution::Unresolved
        };
        self.resolutions.insert(tok.span, resolution);
    }

    /// The `FnId` of the ambient `Prelude::sizeof` builtin, if `Prelude` is in
    /// the closure (it is for every real app; absent only in a stdlib-less unit
    /// test, where a bare `sizeof` then honestly stays `E0301`).
    fn ambient_sizeof(&mut self) -> Option<FnId> {
        let prelude = self.interner.intern("Prelude");
        let sizeof = self.interner.intern("sizeof");
        let module = self.modules.module(prelude)?;
        match self.modules.scope(module)?.lookup(sizeof)?.item {
            ck_hir::ItemRef::Fn(fid) => Some(fid),
            _ => None,
        }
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

/// Emit **E0309** for every `= intrinsic`-bodied top-level `fn` that is
/// neither a floor leaf nor an allow-listed condemned compound. Floor
/// membership is the syntactic fact (slice 1): the body names its opcode
/// (`= intrinsic.<opcode>`) and the module is `Floor` — no name→opcode table.
/// A bare `= intrinsic` body (no opcode) is legal only for the ratcheting
/// condemned-compound allow-list (`crate::intrinsics`), each entry owned by
/// the slice that re-expresses it as CkLang. The module name (`mod Name`) is
/// the allow-list key prefix; a malformed file with no header is skipped. A
/// self-contained pass, so body resolution stays untouched.
fn collect_unknown_intrinsics(root: &SyntaxNode, src: &str, diagnostics: &mut Vec<Diagnostic>) {
    let Some(module) = child_nodes(root)
        .find_map(ModuleHeader::from_node)
        .and_then(|h| h.name())
        .map(|tok| tok.text(src))
    else {
        return;
    };
    for node in child_nodes(root) {
        let Some(DeclHead::Fn(f)) = DeclHead::from_node(node) else {
            continue;
        };
        let Some(span) = f.intrinsic_keyword_span() else {
            continue; // not an `= intrinsic` body
        };
        let Some(op) = f.name().map(|n| n.text(src)) else {
            continue;
        };
        // The live floor unit: a `mod Floor` fn whose body is the opcode form
        // (`= intrinsic.<opcode>(args)`, detected by the presence of an opcode
        // identifier) IS a floor emission — the closed set is the source-named
        // opcode, checked mechanically here rather than by a per-name table
        // (and pinned closed by the architecture test).
        if module == "Floor" && f.intrinsic_opcode_span().is_some() {
            continue;
        }
        if crate::intrinsics::is_condemned_compound(module, op) {
            continue;
        }
        diagnostics.push(Diagnostic::error(
            "E0309",
            format!(
                "`{module}::{op}` is not a known floor intrinsic; only a registered \
                 floor operation may use an `= intrinsic` body"
            ),
            span,
        ));
    }
}

mod state_form;

#[cfg(test)]
mod tests;
