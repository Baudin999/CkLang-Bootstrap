//! Slice N2 — the project-global effect-uniqueness pass.
//!
//! [`collect_project_effects`] walks every module in the build closure,
//! collects every `effect Name { … }` declaration into a [`ProjectEffectTable`]
//! (name → [`EffectId`], each pointing at its operation surface), and emits
//! **E0501** for any effect name declared in two places. This is *pure*
//! duplicate detection — independent of provider / capability binding, which is
//! a separate, later concern (`docs/impl/resolution/README.md`).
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
use ck_span::{BytePos, FileId, Span};
use ck_syntax::{EffectDecl, SyntaxNode};
use std::collections::HashMap;

use crate::child_nodes;

/// Sentinel `FileId` for built-in declarations the user did not write — the
/// ambient `Assert` effect, primitive types, etc. `FileId(u32::MAX)` never
/// collides with a real page index (pages are numbered from 0 up), and the
/// diagnostic renderer never reads a file at this id because built-ins do not
/// produce diagnostics on themselves (they are registered once at startup, not
/// during a per-source pass).
const BUILTIN_FILE: FileId = FileId(u32::MAX);

/// A synthetic, zero-width [`Span`] anchored on the built-in source. Carried by
/// every `EffectData` / `OpData` allocated for a language-provided ambient
/// (`Assert`, eventually `Meta` and `Alloc`).
fn builtin_span() -> Span {
    Span::new(BUILTIN_FILE, BytePos(0), BytePos(0))
}

/// Handles for the ambient `Assert` built-in. The resolver allocates these
/// once via [`ProjectEffectTable::register_builtin_assert`], and downstream
/// consumers (the interpreter, the test harness) match operation ids against
/// `check` / `equal` / `guard` to recognize an assert call site without paying
/// the cost of stringly-typed dispatch.
///
/// `Assert` is **ambient and signature-invisible** per `docs/assert.md`:
/// `Assert::*` is callable everywhere with no `effect Assert` in the row and no
/// per-call DI. Registering it as a built-in effect (rather than a separate
/// resolution channel) lets the existing qualified-path resolver reach it
/// uniformly — same `Resolution::Op(OpId)` shape user effects already use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinAssert {
    pub effect: EffectId,
    pub check: OpId,
    pub equal: OpId,
    pub guard: OpId,
}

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

    /// Register the ambient `Assert` built-in effect with its three operations
    /// (`check`, `equal`, `guard`) and return their handles. The effect carries
    /// a synthetic [`BUILTIN_FILE`] span — built-ins are not source-declared,
    /// so they have no real position to point at.
    ///
    /// Call this **before** [`collect_project_effects`] runs the user closure,
    /// so that a user attempting to redeclare `effect Assert` collides under
    /// the existing E0501 rule (declared in two places). The first-declared
    /// label points at the built-in's synthetic span — the diagnostic renderer
    /// should treat that as "built-in" rather than a real file. (Polishing
    /// that diagnostic shape — and possibly a dedicated "cannot redeclare
    /// built-in" code — is a follow-up; the runtime branch's R1 corpus does
    /// not exercise that path.)
    pub fn register_builtin_assert(&mut self, interner: &mut Interner) -> BuiltinAssert {
        let span = builtin_span();
        let assert_sym = interner.intern("Assert");
        let effect = interner.alloc_effect(EffectData {
            name: assert_sym,
            span,
        });
        let mut alloc_op = |name: &str| {
            let name = interner.intern(name);
            interner.alloc_op(OpData { name, span, effect })
        };
        let check = alloc_op("check");
        let equal = alloc_op("equal");
        let guard = alloc_op("guard");
        self.by_name.insert(assert_sym, effect);
        self.ops.insert(effect, vec![check, equal, guard]);
        BuiltinAssert {
            effect,
            check,
            equal,
            guard,
        }
    }
}

/// The result of the effect-uniqueness pass: the table plus every E0501 raised
/// while building it, plus the handles for the ambient `Assert` built-in (always
/// present — see [`ProjectEffectTable::register_builtin_assert`]).
#[derive(Debug)]
pub struct ProjectEffects {
    pub table: ProjectEffectTable,
    pub diagnostics: Vec<Diagnostic>,
    /// Handles for the ambient `Assert` built-in. The runtime (the codegen path)
    /// reads these to recognize `Assert::*` call sites without paying for
    /// stringly-typed dispatch.
    pub builtin_assert: BuiltinAssert,
}

/// Run the project-global effect-uniqueness pass over `modules` (the whole
/// build closure). Interns every effect and operation name through `interner`,
/// allocating an [`EffectId`] per distinct effect and an `OpId` per operation,
/// and emits **E0501** for each effect name that recurs across the closure.
#[must_use]
pub fn collect_project_effects<'a>(
    modules: impl IntoIterator<Item = ModuleSource<'a>>,
    interner: &mut Interner,
) -> ProjectEffects {
    let mut table = ProjectEffectTable::default();
    // Register ambient built-ins **before** the user closure. A user
    // `effect Assert { … }` therefore collides under the existing E0501 rule
    // (the user is the duplicate, the built-in is the first declaration —
    // the desired semantics: the user cannot redefine `Assert`).
    let builtin_assert = table.register_builtin_assert(interner);
    let mut diagnostics = Vec::new();

    for module in modules {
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

            let eid = interner.alloc_effect(EffectData {
                name: sym,
                span: name_tok.span,
            });
            let ops = collect_ops(decl, eid, module.src, interner);
            table.by_name.insert(sym, eid);
            table.ops.insert(eid, ops);
        }
    }

    ProjectEffects {
        table,
        diagnostics,
        builtin_assert,
    }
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
    fn single_effect_registers_with_its_operations() {
        let src = "mod M\n\neffect Log {\n  fn info(msg: String) -> Unit\n  fn warn(msg: String) -> Unit\n}\n";
        let tree = tree_of(FileId(0), src);
        let mut interner = Interner::new();
        let out = collect_project_effects([ModuleSource { tree: &tree, src }], &mut interner);

        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let log = interner.intern("Log");
        let eid = out.table.effect(log).expect("Log registered");
        // The user closure registered Log alongside the always-on Assert built-in.
        assert_eq!(out.table.len(), 2);
        assert_eq!(
            out.table.operations(eid).len(),
            2,
            "info + warn collected as the operation surface"
        );
    }

    #[test]
    fn assert_builtin_is_registered_with_three_operations() {
        // Empty closure: only the built-in survives. The handles in the result
        // are how the runtime (the codegen path) recognizes `Assert::*` call
        // sites (`docs/assert.md` — ambient, signature-invisible).
        let mut interner = Interner::new();
        let modules: [ModuleSource; 0] = [];
        let out = collect_project_effects(modules, &mut interner);

        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(out.table.len(), 1, "only the built-in is present");
        let assert_eid = out
            .table
            .effect(interner.intern("Assert"))
            .expect("Assert is built-in");
        assert_eq!(assert_eid, out.builtin_assert.effect);
        let ops = out.table.operations(assert_eid);
        assert_eq!(ops.len(), 3);
        assert_eq!(
            (ops[0], ops[1], ops[2]),
            (
                out.builtin_assert.check,
                out.builtin_assert.equal,
                out.builtin_assert.guard,
            ),
            "check / equal / guard in declaration order",
        );
    }

    #[test]
    fn user_cannot_redeclare_the_assert_builtin() {
        // The built-in is registered first, so a user `effect Assert` is the
        // duplicate under the existing E0501 rule.
        let src = "mod M\n\neffect Assert {\n  fn check(c: Bool) -> Unit\n}\n";
        let tree = tree_of(FileId(0), src);
        let mut interner = Interner::new();
        let out = collect_project_effects([ModuleSource { tree: &tree, src }], &mut interner);

        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].code, "E0501");
        // The built-in still owns the name — only its OpIds are visible.
        let eid = out
            .table
            .effect(interner.intern("Assert"))
            .expect("Assert still registered");
        assert_eq!(eid, out.builtin_assert.effect);
    }

    #[test]
    fn duplicate_effect_across_two_modules_fires_e0501_naming_both() {
        // The closure is two modules in different files; each declares `Log`.
        // This is the genuine cross-module collision — the part a single-file
        // golden fixture cannot exercise until cross-file diagnostic rendering
        // lands (`docs/impl/08-diagnostics.md`).
        let src0 = "mod A\n\neffect Log {\n  fn info() -> Unit\n}\n";
        let src1 = "mod B\n\neffect Log {\n  fn info() -> Unit\n}\n";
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
        // Only the first registration survives — alongside the built-in.
        let log = interner.intern("Log");
        assert!(out.table.effect(log).is_some());
        assert_eq!(out.table.len(), 2);
    }

    #[test]
    fn distinct_effects_across_modules_all_register() {
        let src0 = "mod A\n\neffect Log {\n  fn info() -> Unit\n}\n";
        let src1 = "mod B\n\neffect Clock {\n  fn now() -> Int\n}\n";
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
        // Both user effects plus the built-in Assert.
        assert_eq!(out.table.len(), 3);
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
