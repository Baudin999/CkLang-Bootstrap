//! Slices L3 + L4 + L5 — header/impl scope merge, the linked module table, and
//! the module dependency graph.
//!
//! [`link_project`] is the linker over a set of parsed [`ModuleFile`]s: it
//! groups files by their declared `mod Name`, merges each module's header
//! (`.ckh`, public) and impl (`.ck`, private) into one [`ModuleScope`] (the
//! deferred N1 sub-step, **L3**), assembles every module into the
//! project-global [`ProjectModuleTable`] keyed by name (**L4**), and then builds
//! the [`ModuleGraph`](crate::ModuleGraph) of cross-module references (**L5**,
//! [`crate::graph`]). The table is the cross-module anchor qualified-path
//! resolution (N4, [`crate::paths`]) walks — the exact parallel of
//! [`ProjectEffectTable`](crate::ProjectEffectTable) for modules
//! (`docs/impl/module-system/README.md#the-tables-name-resolution-reads`).
//!
//! Diagnostics raised directly here:
//! - **E0304** — a name declared twice within one file (from
//!   [`collect_file_decls`](crate::collect_file_decls); the flat namespace).
//! - **E0602** — the same `mod Name` declared by two units (a second `.ck` or
//!   `.ckh` for one module), naming both.
//! - **E0601** — a module dependency cycle, raised by [`crate::graph`] over the
//!   edges this pass mines; N4 then resolves paths against the acyclic graph.
//!
//! Once a module's two files are merged, the header/impl cross-check
//! ([`crate::headers`], slice **N5**) runs over the same group, folding its
//! **E0401** / **E0403** into this pass's diagnostics so the closure of
//! per-module checks lands in one place.
//!
//! Like [`crate::collect_project_effects`], the pass is **loader-agnostic**: it
//! consumes whatever module-file set it is handed — a real on-disk walk or the
//! `.cktest` harness's pages — and never discovers files itself. The on-disk
//! root walk, discovery, and `.ckh`/`.ck` pairing (loader slices L1–L2) feed
//! this set.

use ck_diag::Diagnostic;
use ck_hir::{Interner, ModuleData, ModuleId, ModuleScope, Symbol, Visibility};
use ck_span::Span;
use ck_syntax::{DeclHead, ModuleHeader, SyntaxNode};
use std::collections::HashMap;

use crate::graph::{GraphUnit, ModuleGraph, build_module_graph};
use crate::{FileRole, child_nodes, collect_file_decls, module_name};

/// One source file handed to the linker: its parse tree, the text its spans
/// index into, and whether it is the public header (`.ckh`) or private impl
/// (`.ck`). The harness derives [`role`](Self::role) from the page's extension.
#[derive(Clone, Copy)]
pub struct ModuleFile<'a> {
    pub tree: &'a SyntaxNode,
    pub src: &'a str,
    pub role: FileRole,
}

/// The project-global module table (**L4** output): every module's name → its
/// [`ModuleId`], and each handle → its merged (header + impl) [`ModuleScope`].
/// Built once per build by [`link_project`]; N4 reaches it to anchor the head
/// segment of a qualified path to a visible module.
#[derive(Debug, Default)]
pub struct ProjectModuleTable {
    by_name: HashMap<Symbol, ModuleId>,
    scopes: HashMap<ModuleId, ModuleScope>,
}

impl ProjectModuleTable {
    /// The module registered under `name`, if any. On a duplicate this is the
    /// *first* declaration seen; the conflicting later ones report E0602 and
    /// are not re-registered, so references resolve to one module.
    #[must_use]
    pub fn module(&self, name: Symbol) -> Option<ModuleId> {
        self.by_name.get(&name).copied()
    }

    /// The merged symbol scope of `module`, or `None` for an unknown handle.
    #[must_use]
    pub fn scope(&self, module: ModuleId) -> Option<&ModuleScope> {
        self.scopes.get(&module)
    }

    /// Number of distinct modules linked.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    /// Whether the closure linked no modules.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }

    /// Every `(module, its scope)` pair, in no particular order. Used by
    /// single-module callers (N3 unit tests) to reach the one module they link.
    pub fn iter(&self) -> impl Iterator<Item = (ModuleId, &ModuleScope)> {
        self.scopes.iter().map(|(id, scope)| (*id, scope))
    }
}

/// The result of linking: the module table, the dependency graph (L5), every
/// E0304 / E0602 / E0601 raised while building them plus the N5 header/impl
/// checks (E0401 / E0403), and — parallel to the input files — the [`ModuleId`]
/// each file was folded into (a header and its impl share one id). Callers
/// resolving a file's bodies use `file_modules` to reach that file's merged
/// scope.
#[derive(Debug)]
pub struct LinkedProject {
    pub modules: ProjectModuleTable,
    pub graph: ModuleGraph,
    pub diagnostics: Vec<Diagnostic>,
    pub file_modules: Vec<ModuleId>,
}

/// One module's files, grouped by its declared `mod Name`.
struct Group<'a> {
    name: Symbol,
    module: ModuleId,
    /// Each file plus the span of *its* `mod Name` token (for E0602 labels).
    files: Vec<(ModuleFile<'a>, Span)>,
}

/// Link a set of module files into the project-global [`ProjectModuleTable`].
///
/// Files are grouped by declared module name (first appearance fixes the
/// [`ModuleId`]); each group's header and impl are merged into one scope, and
/// a name declared by two units of the same role fires E0602.
#[must_use]
pub fn link_project<'a>(
    files: impl IntoIterator<Item = ModuleFile<'a>>,
    interner: &mut Interner,
) -> LinkedProject {
    let mut groups: Vec<Group<'a>> = Vec::new();
    let mut file_modules: Vec<ModuleId> = Vec::new();
    for file in files {
        let (name, span) = module_name(file.tree, file.src, interner);
        let module = if let Some(group) = groups.iter_mut().find(|g| g.name == name) {
            group.files.push((file, span));
            group.module
        } else {
            let module = interner.alloc_module(ModuleData { name, span });
            groups.push(Group {
                name,
                module,
                files: vec![(file, span)],
            });
            module
        };
        file_modules.push(module);
    }

    let mut modules = ProjectModuleTable::default();
    let mut diagnostics = Vec::new();
    for group in &groups {
        diagnostics.extend(duplicate_module_diags(group, interner));
        let scope = build_module_scope(group, interner, &mut diagnostics);
        // N5: cross-check the module's header against its impl (E0401 / E0403).
        let role = |r: FileRole| {
            group
                .files
                .iter()
                .find(|(f, _)| f.role == r)
                .map(|(f, _)| *f)
        };
        diagnostics.extend(crate::headers::check_header_impl(
            role(FileRole::Header),
            role(FileRole::Impl),
            interner,
        ));
        modules.by_name.insert(group.name, group.module);
        modules.scopes.insert(group.module, scope);
    }

    bind_scalar_aliases_to_fixpoint(&groups, interner);

    // T4b: fold every module `const` to its compile-time scalar, now that every
    // module's scope exists so a reference binds regardless of file order.
    // Linking is the one pass every harness funnels through, which is why the
    // fold hangs here rather than off any single entry point — see
    // [`crate::const_values`]. Files are visited in closure order, so a
    // header/impl pair's last spelling wins, exactly as the driver's
    // codegen-immediate fold (which reads this table) has always behaved.
    crate::const_values::fold_module_consts(
        groups.iter().flat_map(|group| {
            group
                .files
                .iter()
                .map(move |(f, _)| (group.module, f.tree, f.src))
        }),
        &modules,
        interner,
    );

    // L5: mine cross-module edges from the linked modules' bodies, order the
    // closure dependency-first, and report any cycle (E0601).
    let units: Vec<GraphUnit<'a>> = groups
        .iter()
        .map(|group| GraphUnit {
            module: group.module,
            files: group.files.iter().map(|(f, _)| (f.tree, f.src)).collect(),
        })
        .collect();
    let graph = build_module_graph(&modules, &units, interner);
    diagnostics.extend(graph.diagnostics);

    LinkedProject {
        modules,
        graph: graph.graph,
        diagnostics,
        file_modules,
    }
}

/// The alias-transparency second pass: `register_scalar_alias` (N1) can only
/// bind an alias whose target leaf was ALREADY registered, which made the one
/// law silently order-dependent across files (`type ActorId = u8` in
/// `Actor.ck` collects before `Floor.ck` registers `u8` — alphabetical
/// `FileId` order). Re-walk every file's aliases to a fixpoint once the whole
/// closure has collected, so alias chains bind regardless of file order.
fn bind_scalar_aliases_to_fixpoint(groups: &[Group<'_>], interner: &mut Interner) {
    loop {
        let mut changed = false;
        for group in groups {
            for (file, _) in &group.files {
                for node in child_nodes(file.tree) {
                    if let Some(DeclHead::TypeAlias(d)) = DeclHead::from_node(node)
                        && let Some(name_tok) = d.name()
                    {
                        let sym = interner.intern(name_tok.text(file.src));
                        if interner.well_known_scalar(sym).is_none() {
                            crate::register_scalar_alias(d, sym, file.src, interner);
                            changed |= interner.well_known_scalar(sym).is_some();
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// Merge a group's header + impl into one [`ModuleScope`]. The first file of
/// each role builds the scope; extra files (already flagged E0602) are skipped
/// so a duplicate module does not cascade a second wave of E0304s.
fn build_module_scope(
    group: &Group<'_>,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) -> ModuleScope {
    let mut scope = ModuleScope::new(group.module);
    let first = |role: FileRole| {
        group
            .files
            .iter()
            .find(|(f, _)| f.role == role)
            .map(|(f, _)| f)
    };
    // Header first so impl declarations merge onto their public counterparts.
    if let Some(header) = first(FileRole::Header) {
        collect_file_decls(
            &mut scope,
            header.tree,
            header.src,
            FileRole::Header,
            interner,
            diagnostics,
        );
    }
    // The entry manifest takes the impl slot: it is the module's only file.
    if let Some(impl_) = first(FileRole::Impl).or_else(|| first(FileRole::Manifest)) {
        collect_file_decls(
            &mut scope,
            impl_.tree,
            impl_.src,
            impl_.role,
            interner,
            diagnostics,
        );
        // A `mod X provides E` module is its own header: the effect contract is
        // the public surface, so its operation `fn`s are callable as the concrete
        // provider (`StdoutLog::info(line)`) — "neither is hidden"
        // (docs/effects.md#resolving-an-effect-to-a-provider). Without a `.ckh`
        // those impl `fn`s collected as module-private; a provider module promotes
        // them back to public. Non-provider impl-only modules keep N5 privacy.
        if is_provider_module(impl_.tree) {
            promote_provider_ops(&mut scope, impl_.tree, impl_.src, interner);
        }
        // The §2a actor desugar's generated module surface (routing slice,
        // plan_actor_state.md §4/§8): the per-actor routing fns it emits at
        // module level (`ck_send_<Msg>` / `ck_drain` / …) are called
        // CROSS-MODULE — a send site calls into the target actor's page, the
        // root pump calls each spawned type's drain — and a `.ckh` cannot
        // declare them (they exist only after the load-time expansion). The
        // `ck_` prefix is the desugar's reserved generated-fn namespace, so
        // promoting it publishes exactly the generated surface — the same
        // promotion law a `provides` module rides, keyed on the compiler's
        // own naming, never on a user or stdlib name.
        promote_generated_runtime(&mut scope, impl_.tree, impl_.src, interner);
        // An ACTOR page publishes its whole surface (CLAUDE.md · the actor
        // model; the counter corpus's documented design): its message types
        // are declared OUTSIDE the actor so both sides agree on the type and
        // its size, and the SENDER names them cross-module
        // (`Counter::Inc {}` / `Counter::CounterMessage::Inc(2)`) — yet a
        // `.ckh` cannot exist for the page (the desugared routing surface is
        // load-generated). Detection is keyed on the desugar's own reserved
        // namespace — the page carries a generated `fn ck_start` — never on a
        // user or stdlib name.
        if declares_generated_lifecycle(impl_.tree, impl_.src) {
            promote_actor_page(&mut scope, impl_.tree, impl_.src, interner);
        }
    }
    scope
}

/// Whether the page carries the §2a desugar's generated lifecycle entry
/// (`fn ck_start`) — the structural "this page declared an `actor`" signal
/// after the keyword is expanded away.
fn declares_generated_lifecycle(tree: &SyntaxNode, src: &str) -> bool {
    child_nodes(tree).any(|node| {
        matches!(DeclHead::from_node(node), Some(DeclHead::Fn(f))
            if f.name().is_some_and(|n| n.text(src) == "ck_start"))
    })
}

/// Promote every named top-level declaration of an actor page to
/// [`Visibility::Public`] — "an actor module publishes its whole surface"
/// (see [`build_module_scope`]): the message records / `data` unions beside
/// the actor are the cross-module send surface, and the desugared record type
/// itself is named in `ActorRef<Mod::Ty>` annotations.
fn promote_actor_page(
    scope: &mut ModuleScope,
    tree: &SyntaxNode,
    src: &str,
    interner: &mut Interner,
) {
    for node in child_nodes(tree) {
        let Some(head) = DeclHead::from_node(node) else {
            continue;
        };
        let Some(name) = head.name() else {
            continue;
        };
        let sym = interner.intern(name.text(src));
        if let Some(entry) = scope.lookup_mut(sym) {
            entry.vis = Visibility::Public;
        }
    }
}

/// Promote every top-level `fn ck_*` of an impl page to
/// [`Visibility::Public`] — the §2a desugar's generated routing surface (see
/// [`build_module_scope`]). A page with no generated fns is untouched.
fn promote_generated_runtime(
    scope: &mut ModuleScope,
    tree: &SyntaxNode,
    src: &str,
    interner: &mut Interner,
) {
    for node in child_nodes(tree) {
        let Some(DeclHead::Fn(f)) = DeclHead::from_node(node) else {
            continue;
        };
        let Some(name_tok) = f.name() else {
            continue;
        };
        let name = name_tok.text(src);
        if !name.starts_with("ck_") {
            continue;
        }
        let sym = interner.intern(name);
        if let Some(entry) = scope.lookup_mut(sym) {
            entry.vis = Visibility::Public;
        }
    }
}

/// Whether `tree`'s module header carries a `provides E` clause — i.e. the file
/// is a `mod X provides E` provider module (the effect-as-header form).
fn is_provider_module(tree: &SyntaxNode) -> bool {
    child_nodes(tree)
        .filter_map(ModuleHeader::from_node)
        .any(|h| h.provides().is_some())
}

/// Promote every top-level `fn` of a provider module to [`Visibility::Public`]:
/// a provider's operation implementations are its public surface (the effect is
/// the header), so a concrete-provider call from another module reaches them
/// rather than tripping the N5 privacy check (E0302). Only `fn`s are promoted —
/// any incidental type/const stays module-private.
fn promote_provider_ops(
    scope: &mut ModuleScope,
    tree: &SyntaxNode,
    src: &str,
    interner: &mut Interner,
) {
    for node in child_nodes(tree) {
        let Some(DeclHead::Fn(f)) = DeclHead::from_node(node) else {
            continue;
        };
        let Some(name_tok) = f.name() else {
            continue;
        };
        let sym = interner.intern(name_tok.text(src));
        if let Some(entry) = scope.lookup_mut(sym) {
            entry.vis = Visibility::Public;
        }
    }
}

/// Emit **E0602** for every file past the first of its role in `group`: a
/// module legitimately has at most one header and one impl, so a second of
/// either declares `mod Name` twice. The empty-name group (a file missing its
/// `mod` header — already diagnosed by the parser) is skipped to avoid cascade.
fn duplicate_module_diags(group: &Group<'_>, interner: &Interner) -> Vec<Diagnostic> {
    if interner.resolve(group.name).is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let (mut first_header, mut first_impl): (Option<Span>, Option<Span>) = (None, None);
    for (file, span) in &group.files {
        let first = match file.role {
            FileRole::Header => &mut first_header,
            FileRole::Impl | FileRole::Manifest => &mut first_impl,
        };
        match *first {
            None => *first = Some(*span),
            Some(original) => out.push(duplicate_module(group.name, *span, original, interner)),
        }
    }
    out
}

/// Build the **E0602** diagnostic: a primary error on the duplicate `mod`
/// declaration plus a "first declared here" label on the original.
fn duplicate_module(
    name: Symbol,
    duplicate_span: Span,
    original_span: Span,
    interner: &Interner,
) -> Diagnostic {
    let name = interner.resolve(name);
    Diagnostic::error(
        "E0602",
        format!("module `{name}` declared in two places"),
        duplicate_span,
    )
    .with_label(original_span, format!("`{name}` first declared here"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::{ItemRef, Visibility};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    /// Parse one file's source into a tree on `file`.
    fn tree_of(file: u32, src: &str) -> SyntaxNode {
        parse(FileId(file), lex(FileId(file), src)).tree
    }

    #[test]
    fn header_and_impl_merge_into_one_public_symbol() {
        // `Geometry.ckh` exposes `double`; `Geometry.ck` bodies it. The merged
        // entry is one symbol: public (in the header) and bodied (in the impl).
        let h = tree_of(0, "mod Geometry\n\nfn double(n: Int) -> Int\n");
        let i = tree_of(1, "mod Geometry\n\nfn double(n: Int) -> Int { n + n }\n");
        let mut interner = Interner::new();
        let out = link_project(
            [
                ModuleFile {
                    tree: &h,
                    src: "mod Geometry\n\nfn double(n: Int) -> Int\n",
                    role: FileRole::Header,
                },
                ModuleFile {
                    tree: &i,
                    src: "mod Geometry\n\nfn double(n: Int) -> Int { n + n }\n",
                    role: FileRole::Impl,
                },
            ],
            &mut interner,
        );
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(out.modules.len(), 1);
        let id = out
            .modules
            .module(interner.intern("Geometry"))
            .expect("Geometry");
        let scope = out.modules.scope(id).expect("scope");
        let entry = scope.lookup(interner.intern("double")).expect("double");
        assert_eq!(entry.vis, Visibility::Public, "header decl is public");
        assert!(entry.has_header && entry.has_impl, "one merged symbol");
        assert!(matches!(entry.item, ItemRef::Fn(_)));
    }

    #[test]
    fn impl_only_declaration_is_private() {
        // A helper bodied only in the impl, never in the header, is private.
        let h = "mod M\n\nfn api() -> Int\n";
        let i = "mod M\n\nfn api() -> Int { helper() }\n\nfn helper() -> Int { 1 }\n";
        let ht = tree_of(0, h);
        let it = tree_of(1, i);
        let mut interner = Interner::new();
        let out = link_project(
            [
                ModuleFile {
                    tree: &ht,
                    src: h,
                    role: FileRole::Header,
                },
                ModuleFile {
                    tree: &it,
                    src: i,
                    role: FileRole::Impl,
                },
            ],
            &mut interner,
        );
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let id = out.modules.module(interner.intern("M")).expect("M");
        let scope = out.modules.scope(id).expect("scope");
        assert_eq!(
            scope.lookup(interner.intern("api")).expect("api").vis,
            Visibility::Public
        );
        assert_eq!(
            scope.lookup(interner.intern("helper")).expect("helper").vis,
            Visibility::Private,
            "an impl-only declaration is module-private"
        );
    }

    #[test]
    fn duplicate_module_name_across_two_impls_fires_e0602_naming_both() {
        let a = "mod Net\n\nfn a() -> Int { 0 }\n";
        let b = "mod Net\n\nfn b() -> Int { 0 }\n";
        let at = tree_of(0, a);
        let bt = tree_of(1, b);
        let mut interner = Interner::new();
        let out = link_project(
            [
                ModuleFile {
                    tree: &at,
                    src: a,
                    role: FileRole::Impl,
                },
                ModuleFile {
                    tree: &bt,
                    src: b,
                    role: FileRole::Impl,
                },
            ],
            &mut interner,
        );
        assert_eq!(out.diagnostics.len(), 1, "exactly one E0602");
        let diag = &out.diagnostics[0];
        assert_eq!(diag.code, "E0602");
        assert_eq!(diag.span.file, FileId(1), "primary on the duplicate");
        assert_eq!(diag.labels.len(), 1);
        assert_eq!(diag.labels[0].span.file, FileId(0), "label on the original");
        // Only the first registration survives; one module is tabled.
        assert_eq!(out.modules.len(), 1);
    }

    #[test]
    fn single_impl_file_collects_privately_like_n1() {
        // A lone `.ck` file (no header) behaves exactly as N1's collect_module:
        // every declaration is module-private.
        let src = "mod Solo\n\nrecord R { x: Int }\n\nfn f() -> Int { 0 }\n";
        let t = tree_of(0, src);
        let mut interner = Interner::new();
        let out = link_project(
            [ModuleFile {
                tree: &t,
                src,
                role: FileRole::Impl,
            }],
            &mut interner,
        );
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let id = out.modules.module(interner.intern("Solo")).expect("Solo");
        let scope = out.modules.scope(id).expect("scope");
        assert_eq!(scope.len(), 2);
        assert_eq!(
            scope.lookup(interner.intern("R")).expect("R").vis,
            Visibility::Private
        );
    }

    #[test]
    fn duplicate_decl_within_one_file_still_fires_e0304() {
        // The L3 merge must not mask the N1 same-file duplicate check.
        let src = "mod M\n\nrecord Thing { x: Int }\n\nconst Thing: Int = 1;\n";
        let t = tree_of(0, src);
        let mut interner = Interner::new();
        let out = link_project(
            [ModuleFile {
                tree: &t,
                src,
                role: FileRole::Impl,
            }],
            &mut interner,
        );
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0304");
    }
}
