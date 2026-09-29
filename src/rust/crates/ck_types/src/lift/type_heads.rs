//! **An unknown type is an error, used or not.** Every type position in a
//! module names a type the compiler can find, or the module is refused with
//! **E0301**, the code an unresolved name gets everywhere else.
//!
//! The type lift ([`super::lift_type_expr`]) fails soft to [`Ty::Unknown`] on a
//! head it cannot resolve, and it runs lazily: a record's fields lift when a
//! body reaches the record, a `data` payload when a body constructs the
//! variant. So `record R { x: Nonexistent }` checked clean when nothing used
//! `R`, and a used `fn f(a: Nonexistent)` compiled and ran, because `Unknown`
//! absorbs every comparison it meets. A type error is a type error whether or
//! not the declaration is used, so this walk visits every `TypeExpr` in the
//! module tree eagerly and asks one question of its head: does it name
//! anything? The answer is [`head_resolves`], which takes the lift's own
//! resolution order, so the check and the lift cannot disagree about a name.
//!
//! **Value slots are not type positions.** `List<byte, n>` spells a number in
//! its second slot, and whether `n` is bound there is E0742's question
//! ([`crate::param_args`]). The walk pairs a head's arguments with its
//! declared parameter kinds, the way [`super::value_slot::lift_generic_args`]
//! does, and skips every value slot. A `GenericValueExpr` is never a type.

use ck_diag::Diagnostic;
use ck_hir::{Interner, ModuleScope, ParamKind};
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode};

use super::{
    GenericParam, builtin_ty, decl_binders, first_node_of_kind, lookup_generic_param,
    resolve_head_type_id, resolve_variant_type_path, well_known_scalar_ty,
};

/// Walk `tree` and refuse every type position whose head names nothing
/// (**E0301**). Called once per module by the type-check drivers, beside the
/// value-slot walk; read-only and independent of the body cursor.
pub fn check_type_heads(
    tree: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    walk(tree, &[], src, scope, interner, diagnostics);
}

/// Walk one node under the binder scope `binders`, extended by whatever the
/// node itself binds: the same nesting [`crate::param_args`] walks.
fn walk(
    node: &SyntaxNode,
    binders: &[GenericParam],
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !is_declared_type_position(node.kind) {
        return;
    }
    let mut next_var = 0u32;
    let introduced = decl_binders(node, src, scope, interner, &mut next_var);
    let nested: Vec<GenericParam>;
    let here: &[GenericParam] = if introduced.is_empty() {
        binders
    } else {
        nested = [binders, introduced.as_slice()].concat();
        &nested
    };
    if node.kind == SyntaxKind::TypeExpr {
        check_type_expr(node, here, src, scope, interner, diagnostics);
        return;
    }
    for child in &node.children {
        if let SyntaxChild::Node(n) = child {
            walk(n.as_ref(), here, src, scope, interner, diagnostics);
        }
    }
}

/// Whether the walk descends into a node of `kind`. It reads the types a
/// DECLARATION writes: record fields, `data` payloads, `newtype` and `type`
/// bodies, `const` annotations, and every `fn`, method and operation
/// signature. It does not read:
///
/// - a value (`GenericValueExpr`), never a type;
/// - a `fn` body (`Block`, `ExprBody`, `IntrinsicBody`) or a `test` body.
///   A body's type positions are the body checker's, and one of them fails
///   soft by design: `Bootstrap.ck` pins `Spawn::spawn::<Main::Main>`, which
///   has no `Main` in the stdlib-only closure and settles in an app's;
/// - an `operator` declaration, whose `trait:` attribute and signature name
///   binders the operator table supplies, not a `<…>` list;
/// - a trait position (`composes`, `where`), an effect or concurrency clause,
///   or a `config` block, each resolved by its own table.
const fn is_declared_type_position(kind: SyntaxKind) -> bool {
    !matches!(
        kind,
        SyntaxKind::GenericValueExpr
            | SyntaxKind::Block
            | SyntaxKind::ExprBody
            | SyntaxKind::IntrinsicBody
            | SyntaxKind::TestDecl
            | SyntaxKind::OperatorDecl
            | SyntaxKind::ComposesClause
            | SyntaxKind::WhereClause
            | SyntaxKind::EffectClause
            | SyntaxKind::ConcurrencyClause
            | SyntaxKind::ConfigBlock
    )
}

/// Check one `TypeExpr`'s head, then descend into the arguments that fill a
/// TYPE slot. A head that resolves to nothing is refused on its path's span.
fn check_type_expr(
    node: &SyntaxNode,
    binders: &[GenericParam],
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(path) = first_node_of_kind(node, SyntaxKind::TypePath) else {
        return;
    };
    if !head_resolves(path, src, scope, interner, binders) {
        let text = &src[path.span.start.to_usize()..path.span.end.to_usize()];
        diagnostics.push(e0301_type(text.trim(), path.span));
    }
    let segments = super::type_path_segments(path, src);
    let kinds: Vec<ParamKind> = match segments.as_slice() {
        [head] if lookup_generic_param(head, interner, binders).is_none() => {
            resolve_head_type_id(head, scope, interner)
                .map(|id| interner.generic_params(id).iter().map(|p| p.kind).collect())
                .unwrap_or_default()
        }
        _ => Vec::new(),
    };
    let mut slot = 0usize;
    for child in &node.children {
        let SyntaxChild::Node(n) = child else {
            continue;
        };
        if n.kind != SyntaxKind::GenericArgs {
            walk(n.as_ref(), binders, src, scope, interner, diagnostics);
            continue;
        }
        for arg in &n.children {
            match arg {
                SyntaxChild::Node(a) => {
                    if !matches!(kinds.get(slot), Some(ParamKind::Value { .. })) {
                        walk(a.as_ref(), binders, src, scope, interner, diagnostics);
                    }
                    slot += 1;
                }
                SyntaxChild::Token(t)
                    if matches!(
                        t.kind,
                        SyntaxKind::IntLit | SyntaxKind::StringLit | SyntaxKind::Underscore
                    ) =>
                {
                    slot += 1;
                }
                SyntaxChild::Token(_) => {}
            }
        }
    }
}

/// Whether a `TypePath` names something, by the lift's own order: a generic
/// binder, a declared scalar, a module-scope item, the project-global nominal
/// roster, a residual built-in (`Unit`, `Nothing`), and for `A::B` a `data`
/// variant or a module-qualified roster row. A declared trait counts too: the
/// `Error` existential is spelled by its trait's name (`T or Error`). A name that is an item of another
/// kind (a `fn`, a `const`) is found: using it as a type is a different error
/// than naming nothing.
fn head_resolves(
    path: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    binders: &[GenericParam],
) -> bool {
    let segments = super::type_path_segments(path, src);
    match segments.as_slice() {
        [head] => {
            let sym = interner.intern(head);
            lookup_generic_param(head, interner, binders).is_some()
                || well_known_scalar_ty(head, interner).is_some()
                || scope.lookup(sym).is_some()
                || interner.nominal_id(sym).is_some()
                || builtin_ty(head).is_some()
                || interner.trait_name_declared(sym)
                || *head == POSITIONAL_TUPLE
        }
        [module, name] => {
            let head_sym = interner.intern(module);
            let last = interner.intern(name);
            let qualified = interner.intern(&format!("{module}::{name}"));
            resolve_variant_type_path(scope, interner, head_sym, last).is_some()
                || interner.nominal_id(qualified).is_some()
                || interner.nominal_id(last).is_some()
                || names_a_record_field(module, last, scope, interner)
        }
        _ => false,
    }
}

/// Whether `Record::field` names a field of a declared record: the type
/// member projection `T::M` (`type_member_of_a_record_lifts_to_unknown`, a
/// BROKEN cell). The lift has no reading for the record half yet, but the path
/// names a field, not nothing, so this walk leaves it to that cell.
fn names_a_record_field(
    head: &str,
    field: ck_hir::Symbol,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> bool {
    resolve_head_type_id(head, scope, interner).is_some_and(|id| {
        interner
            .record_fields(id)
            .iter()
            .any(|f| interner.field_data(*f).name == field)
    })
}

/// The positional tuple's type spelling, `Tuple<u8, usize>`
/// (`docs/15-grammar.md`: "an ordinary type path"). No unit declares it and
/// the lift has no reading for it yet: it lifts to `Unknown`, the BROKEN
/// family `positional_tuple_local_annotation` pins. Naming it is not naming
/// nothing, so it is accepted here by its one spelling, the way
/// [`builtin_ty`] accepts `Unit` and `Nothing`, until the lift reads it.
const POSITIONAL_TUPLE: &str = "Tuple";

/// **E0301** at a type position: the head names nothing the compiler can find.
fn e0301_type(name: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0301",
        format!("cannot find type `{name}` in this scope"),
        span,
    )
}
