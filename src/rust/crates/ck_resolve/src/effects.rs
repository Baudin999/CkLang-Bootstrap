//! Slice N2 — the project-global effect-uniqueness pass, and the effect-row
//! **name-resolution** half.
//!
//! [`collect_project_effects`] walks every module in the build closure,
//! collects every `effect Name { … }` declaration into a [`ProjectEffectTable`]
//! (name → [`EffectId`], each pointing at its operation surface), and emits
//! **E0501** for any effect name declared in two places. This is *pure*
//! duplicate detection — independent of provider / capability binding, which is
//! a separate, later concern (`docs/impl/resolution/README.md`).
//!
//! The same walk carries the declaration's **completeness** law: an effect body
//! is operation signatures PLUS a bundled `test { … }` mock block, and one
//! declared without a block is refused with **E0510**. The rule and its home
//! were both already written down — `ck_syntax::EffectDecl::test_block` says
//! "every effect *must* declare one … enforcing the rule is a resolver-stage
//! concern, not the parser's" — and this is that stage. The law sits beside
//! E0501 because both are properties of the DECLARATION, knowable from the
//! declaration alone, and both must hold before any call site resolves.
//!
//! The check is on the block's PRESENCE only. Whether the block mirrors the
//! effect's operations one-for-one — same names, same signatures, bodies free
//! to be empty — is the shape an author owes it, and a separate law that does
//! not exist yet. Presence is what makes the mock reachable at all.
//!
//! It then walks the same closure a second time and resolves every written
//! **effect row** — the `effect A, B` clause on a `fn`, an actor slot, a trait
//! method or an effect operation — against the table it just built, emitting
//! **E0506** for a row entry that denotes nothing (slice 3a, 2026-08-13). This
//! is *only* denotation: whether a row is under- or over-declared against the
//! effects a body actually incurs is the effect GRAPH's job (`E0413` and a
//! reserved `E05xx`), which does not exist. A row is the author's claim; this
//! pass makes the claim be *about something*, and nothing more. Before it, an
//! `effect Nonsense` row compiled and ran clean — the row was inert free text.
//!
//! The check is one generic walk for `SyntaxKind::EffectClause`, never a
//! per-position visitor: rows appear on four declaration forms and the CST node
//! is the same in all four, so the pass has no notion of *where* a row was
//! written. A new row position therefore inherits the check for free.
//!
//! The pass is front-loaded — it runs before any per-module body resolution —
//! on supply-chain-security grounds (`docs/effects.md`): a malicious dependency
//! shipping a second `effect Log` must be caught before any `Log::info` call
//! site resolves, because the call sites look identical and only the conflict
//! is the signal. Surfacing E0501 first keeps it from being buried under a
//! cascade of "unknown symbol" diagnostics.
//!
//! The pass is **loader-agnostic**: it consumes a set of [`ModuleSource`]s and
//! never discovers modules itself. Whether that set comes from the `.cktest`
//! harness's pages or a real on-disk module loader, the algorithm is identical
//! — uniqueness needs the full module set, not a dependency *order*, so no
//! topological loader is required for this slice.

use ck_diag::Diagnostic;
use ck_hir::{EffectData, EffectId, Interner, OpData, OpId, Symbol};
use ck_span::Span;
use ck_syntax::{EffectDecl, SyntaxNode};
use std::collections::HashMap;

use crate::child_nodes;

/// One module handed to the effect-uniqueness pass: its parse tree plus the
/// source text its spans index into (needed to read declaration names). A
/// future module loader produces these; the test harness produces them from
/// its pages. The pass treats the supplied set as the whole closure.
#[derive(Clone, Copy)]
pub struct ModuleSource<'a> {
    pub tree: &'a SyntaxNode,
    pub src: &'a str,
}

/// The project-global effect table: every `effect Name` in the build closure
/// mapped to its [`EffectId`], with each effect pointing at its operation
/// surface (the op handles). Built once per build by [`collect_project_effects`];
/// the per-module resolver later reaches it via the `Project effects` scope
/// level to resolve `Effect::op` references (slice N4).
#[derive(Debug, Default)]
pub struct ProjectEffectTable {
    by_name: HashMap<Symbol, EffectId>,
    ops: HashMap<EffectId, Vec<OpId>>,
}

impl ProjectEffectTable {
    /// The effect registered under `name`, if any. On a duplicate this is the
    /// *first* declaration seen — the conflicting later ones are not registered
    /// (they are reported via E0501), so references resolve to one effect.
    #[must_use]
    pub fn effect(&self, name: Symbol) -> Option<EffectId> {
        self.by_name.get(&name).copied()
    }

    /// The operation handles of `effect`, in declaration order. Empty for a
    /// marker effect with no operations, or for an unknown handle.
    #[must_use]
    pub fn operations(&self, effect: EffectId) -> &[OpId] {
        self.ops.get(&effect).map_or(&[], Vec::as_slice)
    }

    /// Number of distinct effects registered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    /// Whether the closure declared no effects.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }

    /// The first operation of `effect` named `name`, if any — the same
    /// first-match law [`crate::paths`] resolves `Effect::op` by (overloads
    /// share a name; selecting among them is a type-stage job).
    ///
    /// This is what lets a caller that knows an operation by NAME reach its
    /// `OpId` — the sanctioned **driver seam** for a compiler-lowered operation
    /// surface (`ck_driver::compile::assert_ops`). It is deliberately not a
    /// lowering or codegen surface: those recognize an op by its `OpId`, never
    /// by its spelling.
    #[must_use]
    pub fn operation_named(
        &self,
        effect: EffectId,
        name: Symbol,
        interner: &Interner,
    ) -> Option<OpId> {
        self.operations(effect)
            .iter()
            .copied()
            .find(|op| interner.op_data(*op).name == name)
    }
}

/// The result of the effect-uniqueness pass: the table plus every E0501 /
/// E0506 raised while building and then row-checking it.
#[derive(Debug)]
pub struct ProjectEffects {
    pub table: ProjectEffectTable,
    pub diagnostics: Vec<Diagnostic>,
}

/// Run the project-global effect-uniqueness pass over `modules` (the whole
/// build closure). Interns every effect and operation name through `interner`,
/// allocating an [`EffectId`] per distinct effect and an `OpId` per operation,
/// and emits **E0501** for each effect name that recurs across the closure.
/// Then resolves every written effect ROW against the finished table, emitting
/// **E0506** for an entry that denotes no declared effect.
///
/// The closure is materialized because the pass walks it **twice**: rows are
/// checked against the whole table, so a row may lawfully precede — in file
/// order — the declaration it names.
#[must_use]
pub fn collect_project_effects<'a>(
    modules: impl IntoIterator<Item = ModuleSource<'a>>,
    interner: &mut Interner,
) -> ProjectEffects {
    let modules: Vec<ModuleSource<'a>> = modules.into_iter().collect();
    let mut table = ProjectEffectTable::default();
    let mut diagnostics = Vec::new();

    for module in &modules {
        for node in child_nodes(module.tree) {
            let Some(decl) = EffectDecl::from_node(node) else {
                continue;
            };
            // A nameless effect was already diagnosed by the parser (E0087);
            // skip it rather than cascade a second error.
            let Some(name_tok) = decl.name() else {
                continue;
            };
            let sym = interner.intern(name_tok.text(module.src));

            if let Some(existing) = table.effect(sym) {
                // Declared twice across the closure. Name both locations and
                // keep the first registration (marked-conflicting by virtue of
                // not re-registering) so downstream `Effect::op` references
                // resolve to one effect instead of cascading unknowns.
                let original = interner.effect_data(existing).span;
                diagnostics.push(duplicate_effect(sym, name_tok.span, original, interner));
                continue;
            }

            if decl.test_block().is_none() {
                diagnostics.push(effect_without_test_block(sym, name_tok.span, interner));
            }

            let eid = interner.alloc_effect(EffectData {
                name: sym,
                span: name_tok.span,
            });
            let ops = collect_ops(decl, eid, module.src, interner);
            table.by_name.insert(sym, eid);
            table.ops.insert(eid, ops);
        }
    }

    for module in &modules {
        check_effect_rows(*module, &table, interner, &mut diagnostics);
    }

    ProjectEffects { table, diagnostics }
}

/// Resolve every effect row in one module against `table`, pushing **E0506**
/// per entry that names no declared effect.
///
/// One generic walk for [`SyntaxKind::EffectClause`] over the whole tree: the
/// four declaration forms that can carry a row (`fn`, an actor slot, a trait
/// method, an effect operation) all wrap it in the same node, so this pass
/// never asks *where* a row was written.
fn check_effect_rows(
    module: ModuleSource<'_>,
    table: &ProjectEffectTable,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut stack = vec![module.tree];
    while let Some(node) = stack.pop() {
        for entry in ck_syntax::effect_row_of(node) {
            // Sliced defensively rather than through `NameToken::text`: this
            // walk runs over every node in the tree, and a panicking read here
            // would turn one malformed span into a compiler crash.
            let Some(text) = module
                .src
                .get(entry.span.start.0 as usize..entry.span.end.0 as usize)
            else {
                continue;
            };
            let sym = interner.intern(text);
            if table.effect(sym).is_none() {
                diagnostics.push(undeclared_effect_in_row(text, entry.span));
            }
        }
        for child in child_nodes(node) {
            stack.push(child);
        }
    }
}

/// Build the E0506 diagnostic: an `effect` row names something no `effect`
/// declaration in the closure defines.
///
/// It says only that the name denotes nothing. It deliberately does NOT say
/// the body does or does not incur the effect — that two-sided invariant
/// (`E0413` under-declaring, a reserved `E05xx` over-declaring) is the effect
/// graph's, and the graph is not built.
fn undeclared_effect_in_row(name: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0506",
        format!(
            "effect `{name}` is named in an `effect` row but is declared nowhere in the build \
             closure. A row names the effects a body incurs directly, so every entry must \
             denote an `effect` declaration — check the spelling, or declare `effect {name}`"
        ),
        span,
    )
}

/// Intern and allocate every operation of `decl` under `effect`. Operation
/// name *overloads* are the one place CkLang allows them
/// (`docs/effects.md#overloads`), so repeated op names are collected as
/// distinct `OpId`s, never deduplicated or rejected here.
fn collect_ops(
    decl: EffectDecl,
    effect: EffectId,
    src: &str,
    interner: &mut Interner,
) -> Vec<OpId> {
    decl.operations()
        .filter_map(|op| {
            let tok = op.name()?;
            let name = interner.intern(tok.text(src));
            Some(interner.alloc_op(OpData {
                name,
                span: tok.span,
                effect,
            }))
        })
        .collect()
}

/// Build the **E0510** diagnostic: an `effect` declared with no bundled
/// `test { … }` mock block.
///
/// Anchored at the effect's own NAME, because the defect is knowable from the
/// declaration alone and the name is the text the author wrote — the same
/// anchor E0501 uses for the same reason.
///
/// The message says what to write, not merely what is missing: a mock's
/// operations mirror the effect's, signature for signature, and their bodies
/// may be empty. An effect's mock IS the mock every consumer resolving to it
/// gets under test, so an effect without one is an interface nothing can be
/// tested against — the mocks-as-parameters model has no mock to pass.
fn effect_without_test_block(name: Symbol, name_span: Span, interner: &Interner) -> Diagnostic {
    let name = interner.resolve(name);
    Diagnostic::error(
        "E0510",
        format!(
            "effect `{name}` declares no `test {{ … }}` block. An effect body is operation \
             signatures PLUS its bundled mock, and the mock is what every consumer resolving \
             to `{name}` gets under test — write `test {{ … }}` mirroring the operations \
             one for one, same signatures; the bodies may be empty"
        ),
        name_span,
    )
}

/// Build the E0501 diagnostic: a primary error on the duplicate `effect`
/// declaration plus a "first declared here" label on the original.
fn duplicate_effect(
    name: Symbol,
    duplicate_span: Span,
    original_span: Span,
    interner: &Interner,
) -> Diagnostic {
    let name = interner.resolve(name);
    Diagnostic::error(
        "E0501",
        format!("effect `{name}` declared in two places"),
        duplicate_span,
    )
    .with_label(original_span, format!("`{name}` first declared here"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    /// Parse one module's source into a tree on `file`.
    fn tree_of(file: FileId, src: &str) -> SyntaxNode {
        parse(file, lex(file, src)).tree
    }

    #[test]
    fn effect_without_a_test_block_fires_e0510() {
        // The completeness law on the DECLARATION: an effect body is operation
        // signatures plus its bundled mock. This one has the signatures and no
        // mock, so it is refused at the effect's own name.
        let src = "mod M\n\neffect Store {\n  fn put(k: Int, v: Int) -> Unit\n}\n";
        let tree = tree_of(FileId(0), src);
        let mut interner = Interner::new();
        let out = collect_project_effects([ModuleSource { tree: &tree, src }], &mut interner);

        assert_eq!(out.diagnostics.len(), 1, "{:?}", out.diagnostics);
        assert_eq!(out.diagnostics[0].code, "E0510");
        // Anchored at the name the author wrote, not at the body or the brace.
        let span = out.diagnostics[0].span;
        assert_eq!(&src[span.start.to_usize()..span.end.to_usize()], "Store");
        // The effect still registers: the declaration is incomplete, not absent,
        // and refusing to register it would cascade unknown-op errors over every
        // call site.
        assert!(out.table.effect(interner.intern("Store")).is_some());
    }

    #[test]
    fn a_marker_effect_owes_a_test_block_too() {
        // An effect with NO operations still owes the block — one law, no
        // carve-out for the degenerate arity. `ck_syntax::EffectDecl::operations`
        // calls `effect Alloc<Ctx> { test { … } }` the canonical marker shape,
        // which is this rule already written down.
        let bare = "mod M\n\neffect Alloc<Ctx> {}\n";
        let tree = tree_of(FileId(0), bare);
        let mut interner = Interner::new();
        let out = collect_project_effects(
            [ModuleSource {
                tree: &tree,
                src: bare,
            }],
            &mut interner,
        );
        assert_eq!(out.diagnostics.len(), 1, "{:?}", out.diagnostics);
        assert_eq!(out.diagnostics[0].code, "E0510");

        // …and an empty block satisfies it: presence is the whole check.
        let with = "mod M\n\neffect Alloc<Ctx> { test {} }\n";
        let tree = tree_of(FileId(0), with);
        let mut interner = Interner::new();
        let out = collect_project_effects(
            [ModuleSource {
                tree: &tree,
                src: with,
            }],
            &mut interner,
        );
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    }

    #[test]
    fn single_effect_registers_with_its_operations() {
        let src = "mod M\n\neffect Log {\n  fn info(msg: String) -> Unit\n  fn warn(msg: String) -> Unit\n  \
         test {\n    fn info(msg: String) -> Unit {}\n    fn warn(msg: String) -> Unit {}\n  }\n}\n";
        let tree = tree_of(FileId(0), src);
        let mut interner = Interner::new();
        let out = collect_project_effects([ModuleSource { tree: &tree, src }], &mut interner);

        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let log = interner.intern("Log");
        let eid = out.table.effect(log).expect("Log registered");
        // Log is the ONLY effect: nothing is registered ahead of the closure
        // (the `Assert` built-in died in slice 3a — it is source now).
        assert_eq!(out.table.len(), 1);
        assert_eq!(
            out.table.operations(eid).len(),
            2,
            "info + warn collected as the operation surface"
        );
    }

    #[test]
    fn an_empty_closure_registers_no_effect_at_all() {
        // The slice-3a inversion: `Assert` used to be pre-registered here, so
        // an empty closure still carried one effect. Nothing is ambient now —
        // a closure declares exactly what it declares.
        let mut interner = Interner::new();
        let modules: [ModuleSource; 0] = [];
        let out = collect_project_effects(modules, &mut interner);

        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert!(out.table.is_empty(), "no built-in effect survives");
        assert!(out.table.effect(interner.intern("Assert")).is_none());
    }

    #[test]
    fn a_source_declared_assert_registers_its_three_operations() {
        // The stdlib's `Assert.ck` shape: an ordinary declaration, resolved by
        // the ordinary machinery. `operation_named` is the driver seam's hop
        // from spelling to `OpId` (`ck_driver::compile::assert_ops`).
        let src = "mod Assert\n\neffect Assert {\n  fn check(cond: Bool, hint: String) -> Unit\n  \
                   fn equal<T>(a: T, b: T, hint: String) -> Unit\n  \
                   fn guard(cond: Bool, hint: String) -> Unit\n  test {\n    \
                   fn check(cond: Bool, hint: String) -> Unit {}\n    \
                   fn equal<T>(a: T, b: T, hint: String) -> Unit {}\n    \
                   fn guard(cond: Bool, hint: String) -> Unit {}\n  }\n}\n";
        let tree = tree_of(FileId(0), src);
        let mut interner = Interner::new();
        let out = collect_project_effects([ModuleSource { tree: &tree, src }], &mut interner);

        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let eid = out
            .table
            .effect(interner.intern("Assert"))
            .expect("Assert registered from source");
        let ops = out.table.operations(eid);
        assert_eq!(ops.len(), 3);
        let check = interner.intern("check");
        assert_eq!(
            out.table.operation_named(eid, check, &interner),
            Some(ops[0]),
            "the seam finds `check` by name, in declaration order",
        );
    }

    #[test]
    fn a_second_assert_declaration_is_the_ordinary_duplicate() {
        // No carve-out survives: `Assert` collides under E0501 exactly as two
        // `Log`s do, and the FIRST declaration keeps the name.
        let src0 = "mod Assert\n\neffect Assert {\n  fn check(c: Bool) -> Unit\n  test {\n    fn check(c: Bool) -> Unit {}\n  }\n}\n";
        let src1 = "mod M\n\neffect Assert {\n  fn check(c: Bool) -> Unit\n  test {\n    fn check(c: Bool) -> Unit {}\n  }\n}\n";
        let tree0 = tree_of(FileId(0), src0);
        let tree1 = tree_of(FileId(1), src1);
        let mut interner = Interner::new();
        let out = collect_project_effects(
            [
                ModuleSource {
                    tree: &tree0,
                    src: src0,
                },
                ModuleSource {
                    tree: &tree1,
                    src: src1,
                },
            ],
            &mut interner,
        );

        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0501");
        assert_eq!(
            out.diagnostics[0].span.file,
            FileId(1),
            "the SECOND declaration is the duplicate — the stdlib's is first",
        );
    }

    #[test]
    fn a_row_naming_an_undeclared_effect_is_e0506() {
        let src = "mod M\n\nfn f() -> Unit effect Nonsense {\n}\n";
        let tree = tree_of(FileId(0), src);
        let mut interner = Interner::new();
        let out = collect_project_effects([ModuleSource { tree: &tree, src }], &mut interner);

        assert_eq!(out.diagnostics.len(), 1, "{:?}", out.diagnostics);
        assert_eq!(out.diagnostics[0].code, "E0506");
        // The span is the ENTRY, not the whole clause — the author fixes a name.
        let span = out.diagnostics[0].span;
        assert_eq!(&src[span.start.0 as usize..span.end.0 as usize], "Nonsense");
    }

    #[test]
    fn a_row_may_precede_the_declaration_it_names() {
        // Rows are checked against the FINISHED table, so file order is not a
        // dependency order — the same reason the uniqueness half needs no
        // topological loader.
        let src0 = "mod A\n\nfn f() -> Unit effect Log {\n}\n";
        let src1 = "mod B\n\neffect Log {\n  fn info() -> Unit\n  test {\n    fn info() -> Unit {}\n  }\n}\n";
        let tree0 = tree_of(FileId(0), src0);
        let tree1 = tree_of(FileId(1), src1);
        let mut interner = Interner::new();
        let out = collect_project_effects(
            [
                ModuleSource {
                    tree: &tree0,
                    src: src0,
                },
                ModuleSource {
                    tree: &tree1,
                    src: src1,
                },
            ],
            &mut interner,
        );

        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    }

    #[test]
    fn every_entry_of_a_multi_name_row_is_checked() {
        // The clause is a comma list; the walk reads each `Ident` token, so a
        // good name never masks a bad one beside it.
        let src = "mod M\n\neffect Log {\n  fn info() -> Unit\n  test {\n    fn info() -> Unit {}\n  }\n}\n\n\
                   fn f() -> Unit effect Log, Nope, Log {\n}\n";
        let tree = tree_of(FileId(0), src);
        let mut interner = Interner::new();
        let out = collect_project_effects([ModuleSource { tree: &tree, src }], &mut interner);

        assert_eq!(out.diagnostics.len(), 1, "{:?}", out.diagnostics);
        assert_eq!(out.diagnostics[0].code, "E0506");
    }

    #[test]
    fn duplicate_effect_across_two_modules_fires_e0501_naming_both() {
        // The closure is two modules in different files; each declares `Log`.
        // This is the genuine cross-module collision — the part a single-file
        // golden fixture cannot exercise until cross-file diagnostic rendering
        // lands (`docs/impl/08-diagnostics.md`).
        let src0 = "mod A\n\neffect Log {\n  fn info() -> Unit\n  test {\n    fn info() -> Unit {}\n  }\n}\n";
        let src1 = "mod B\n\neffect Log {\n  fn info() -> Unit\n  test {\n    fn info() -> Unit {}\n  }\n}\n";
        let tree0 = tree_of(FileId(0), src0);
        let tree1 = tree_of(FileId(1), src1);
        let mut interner = Interner::new();
        let out = collect_project_effects(
            [
                ModuleSource {
                    tree: &tree0,
                    src: src0,
                },
                ModuleSource {
                    tree: &tree1,
                    src: src1,
                },
            ],
            &mut interner,
        );

        assert_eq!(out.diagnostics.len(), 1, "exactly one E0501");
        let diag = &out.diagnostics[0];
        assert_eq!(diag.code, "E0501");
        // Primary in the second file (the duplicate), label in the first.
        assert_eq!(diag.span.file, FileId(1));
        assert_eq!(diag.labels.len(), 1);
        assert_eq!(diag.labels[0].span.file, FileId(0));
        // Only the first registration survives, and it is the only effect.
        let log = interner.intern("Log");
        assert!(out.table.effect(log).is_some());
        assert_eq!(out.table.len(), 1);
    }

    #[test]
    fn distinct_effects_across_modules_all_register() {
        let src0 = "mod A\n\neffect Log {\n  fn info() -> Unit\n  test {\n    fn info() -> Unit {}\n  }\n}\n";
        let src1 = "mod B\n\neffect Clock {\n  fn now() -> Int\n  test {\n    fn now() -> Int {}\n  }\n}\n";
        let tree0 = tree_of(FileId(0), src0);
        let tree1 = tree_of(FileId(1), src1);
        let mut interner = Interner::new();
        let out = collect_project_effects(
            [
                ModuleSource {
                    tree: &tree0,
                    src: src0,
                },
                ModuleSource {
                    tree: &tree1,
                    src: src1,
                },
            ],
            &mut interner,
        );

        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        // The two user effects, and nothing else.
        assert_eq!(out.table.len(), 2);
        assert!(out.table.effect(interner.intern("Log")).is_some());
        assert!(out.table.effect(interner.intern("Clock")).is_some());
    }

    #[test]
    fn marker_effect_with_no_operations_registers_cleanly() {
        // The canonical marker effect carries no operations — an empty
        // operation surface is well-formed, not an error.
        let src = "mod M\n\neffect Alloc<Ctx> {\n  test { state {} }\n}\n";
        let tree = tree_of(FileId(0), src);
        let mut interner = Interner::new();
        let out = collect_project_effects([ModuleSource { tree: &tree, src }], &mut interner);

        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let eid = out
            .table
            .effect(interner.intern("Alloc"))
            .expect("Alloc registered");
        assert!(out.table.operations(eid).is_empty());
    }
}
