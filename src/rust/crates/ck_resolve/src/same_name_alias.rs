//! The **same-name-by-arity law** (root `Types.ck` locked rule, owner
//! 2026-07-11): a `type N = N<literal-args>` alias declared beside a
//! parameterized declaration of `N` is legal, and the name resolves BY ARITY
//! — bare `N` is the alias's target `N<literal-args>` (the SAME `TypeId` +
//! args, alias transparency), `N<args>` is the parameterized declaration.
//!
//! [`collect_file_decls`](crate::collect_file_decls) sets such aliases aside
//! during its declaration walk ([`SelfAliasCandidate`]) and reconciles them
//! after it ([`reconcile_self_aliases`]), so the pair works in either
//! declaration order (intra-module forward references are unrestricted). The
//! law is GENERIC — any name, judged by declaration shape and arity alone;
//! no type name is ever matched.

use ck_diag::Diagnostic;
use ck_hir::{Conflict, Interner, ItemRef, ModuleScope, SymbolEntry};
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind, TypeAliasDecl};

use crate::duplicate_decl;

/// A `type N = N<literal-args>` alias set aside by
/// [`collect_file_decls`](crate::collect_file_decls): its would-be scope
/// entry, the parsed literal arguments of its target, and the target's span
/// (the primary span of a bad-arity diagnostic).
pub(crate) struct SelfAliasCandidate {
    pub(crate) entry: SymbolEntry,
    pub(crate) args: Vec<u64>,
    pub(crate) target_span: Span,
}

impl SelfAliasCandidate {
    /// The literal arguments of a **same-name alias target** — `Some((args,
    /// target-span))` when the alias's target is `name<literal, …>`: a
    /// single-segment head equal to the alias's own `name`, with a
    /// generic-argument list whose every slot is an integer literal (the
    /// locked rule's `type N = N<literal-args>` shape; `plan_parameters.md`
    /// §4 keeps parameter arguments literal-only). Anything else — a
    /// different head, a union/tuple target, a type or non-literal argument,
    /// no argument list at all — is `None`: not the sanctioned pair, so the
    /// plain duplicate path (E0304) judges the name.
    pub(crate) fn target_literal_args(
        d: TypeAliasDecl<'_>,
        name: &str,
        src: &str,
    ) -> Option<(Vec<u64>, Span)> {
        let target = d.target()?;
        if target.is_union() || target.is_tuple() {
            return None;
        }
        let node = target.node();
        let path = node.children.iter().find_map(|c| match c {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::TypePath => Some(n.as_ref()),
            _ => None,
        })?;
        let mut idents = path.children.iter().filter_map(|c| match c {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
                Some(&src[t.span.start.to_usize()..t.span.end.to_usize()])
            }
            _ => None,
        });
        // The head must be exactly the alias's own single-segment name.
        if idents.next()? != name || idents.next().is_some() {
            return None;
        }
        let args_node = node.children.iter().find_map(|c| match c {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::GenericArgs => Some(n.as_ref()),
            _ => None,
        })?;
        let mut args = Vec::new();
        for child in &args_node.children {
            match child {
                SyntaxChild::Token(t) if t.kind == SyntaxKind::IntLit => {
                    let text = &src[t.span.start.to_usize()..t.span.end.to_usize()];
                    let cleaned: String = text.chars().filter(|c| *c != '_').collect();
                    args.push(cleaned.parse().unwrap_or(0));
                }
                // A type expression, string, or wildcard in any slot means
                // this is not the literal-args shape the law sanctions.
                SyntaxChild::Node(_) => return None,
                SyntaxChild::Token(t)
                    if matches!(t.kind, SyntaxKind::StringLit | SyntaxKind::Underscore) =>
                {
                    return None;
                }
                SyntaxChild::Token(_) => {}
            }
        }
        (!args.is_empty()).then_some((args, node.span))
    }
}

/// Reconcile the same-name-by-arity alias candidates after the declaration
/// walk. For each `type N = N<literal-args>`:
///
/// - `N` in scope as a **parameterized type** with no default yet: matching
///   argument count registers the pair's default instantiation on the
///   parameterized declaration's `TypeId`
///   ([`Interner::register_arity_default`]) — the scope keeps carrying that
///   one declaration, so bare `N` and `N<args>` resolve by arity; a count
///   mismatch is **E0310** (a clean error, never a panic or a silent
///   `Unknown`).
/// - `N` in scope as anything else (a non-type, an unparameterized type, or a
///   parameterized type whose default a previous alias already claimed): a
///   genuine duplicate → **E0304**, exactly as before the law.
/// - `N` not in scope at all: a standalone self-referential alias enters the
///   scope as an ordinary entry (pre-law behavior, unchanged).
pub(crate) fn reconcile_self_aliases(
    scope: &mut ModuleScope,
    candidates: Vec<SelfAliasCandidate>,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for c in candidates {
        let Some(existing) = scope.lookup(c.entry.name) else {
            let _ = scope.insert(c.entry);
            continue;
        };
        let paired = match existing.item {
            ItemRef::Type(id)
                if !interner.generic_params(id).is_empty()
                    && interner.arity_default(id).is_none() =>
            {
                Some(id)
            }
            _ => None,
        };
        match paired {
            Some(id) if c.args.len() == interner.generic_params(id).len() => {
                interner.register_arity_default(id, c.args);
            }
            Some(id) => {
                let declared = interner.generic_params(id).len();
                diagnostics.push(arity_default_mismatch(
                    interner.resolve(c.entry.name),
                    c.args.len(),
                    declared,
                    c.target_span,
                    existing.name_span,
                ));
            }
            None => {
                let conflict = Conflict {
                    name: c.entry.name,
                    existing_span: existing.name_span,
                    existing_kind: existing.item.kind_str(),
                };
                diagnostics.push(duplicate_decl(&conflict, c.entry.name_span, interner));
            }
        }
    }
}

/// Build the **E0310** diagnostic: a same-name alias (`type N =
/// N<literal-args>`) whose argument count does not match the parameterized
/// declaration's parameter count. Primary on the alias target, secondary on
/// the paired declaration.
fn arity_default_mismatch(
    name: &str,
    supplied: usize,
    declared: usize,
    target_span: Span,
    decl_span: Span,
) -> Diagnostic {
    Diagnostic::error(
        "E0310",
        format!(
            "the same-name alias for `{name}` supplies {supplied} argument{s_plural}, \
             but `{name}` declares {declared} parameter{d_plural}",
            s_plural = if supplied == 1 { "" } else { "s" },
            d_plural = if declared == 1 { "" } else { "s" },
        ),
        target_span,
    )
    .with_label(decl_span, format!("`{name}` declared here"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CollectedModule, collect_module};
    use ck_hir::TypeId;
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::FileId;

    fn collect(src: &str) -> (CollectedModule, Interner) {
        let file = FileId(0);
        let parsed = parse(file, lex(file, src));
        let mut interner = Interner::new();
        let collected = collect_module(&parsed.tree, src, &mut interner);
        (collected, interner)
    }

    /// The paired `Name` entry of a same-name-by-arity module: asserts the
    /// scope carries the PARAMETERIZED declaration (one entry, one param) and
    /// returns its `TypeId` for the default-args assertion.
    fn paired_name_id(collected: &CollectedModule, interner: &mut Interner) -> TypeId {
        let sym = interner.intern("Name");
        let entry = collected.scope.lookup(sym).expect("`Name` in scope");
        let ItemRef::Type(id) = entry.item else {
            panic!("`Name` should be a type, got {:?}", entry.item);
        };
        assert_eq!(
            interner.generic_params(id).len(),
            1,
            "the scope carries the parameterized declaration"
        );
        id
    }

    #[test]
    fn same_name_alias_pairs_by_arity_not_e0304() {
        // The same-name-by-arity law (root `Types.ck` locked rule, owner
        // 2026-07-11): `type Name = Name<64>` beside `newtype Name<size: Size>`
        // is NOT a duplicate — the alias registers the bare-name default on
        // the parameterized declaration, which the scope keeps carrying.
        let src = "mod M\n\nnewtype Name<size: Size>\ntype Name = Name<64>\n";
        let (collected, mut interner) = collect(src);
        assert!(
            collected.diagnostics.is_empty(),
            "the pair is legal: {:?}",
            collected.diagnostics
        );
        let id = paired_name_id(&collected, &mut interner);
        assert_eq!(interner.arity_default(id), Some(&[64u64][..]));
    }

    #[test]
    fn same_name_alias_pairs_in_either_declaration_order() {
        // Intra-module forward references are unrestricted, so the alias may
        // precede the parameterized declaration.
        let src = "mod M\n\ntype Name = Name<64>\nnewtype Name<size: Size>\n";
        let (collected, mut interner) = collect(src);
        assert!(
            collected.diagnostics.is_empty(),
            "order-free: {:?}",
            collected.diagnostics
        );
        let id = paired_name_id(&collected, &mut interner);
        assert_eq!(interner.arity_default(id), Some(&[64u64][..]));
    }

    #[test]
    fn same_name_alias_bad_arity_fires_e0310() {
        // A count mismatch between the alias's arguments and the declaration's
        // parameters is a clean error — never a panic, never silent.
        let src = "mod M\n\nnewtype Name<size: Size>\ntype Name = Name<1, 2>\n";
        let (collected, mut interner) = collect(src);
        assert_eq!(collected.diagnostics.len(), 1, "one clean diagnostic");
        assert_eq!(collected.diagnostics[0].code, "E0310");
        let id = paired_name_id(&collected, &mut interner);
        assert_eq!(interner.arity_default(id), None, "nothing registered");
    }

    #[test]
    fn second_same_name_alias_is_a_genuine_duplicate() {
        // Only ONE alias may claim the bare name; a second stays E0304.
        let src = "mod M\n\nnewtype Name<size: Size>\ntype Name = Name<64>\ntype Name = Name<32>\n";
        let (collected, mut interner) = collect(src);
        assert_eq!(collected.diagnostics.len(), 1);
        assert_eq!(collected.diagnostics[0].code, "E0304");
        let id = paired_name_id(&collected, &mut interner);
        assert_eq!(
            interner.arity_default(id),
            Some(&[64u64][..]),
            "the first alias's default stands"
        );
    }

    #[test]
    fn non_self_alias_beside_parameterized_type_stays_e0304() {
        // `type Name = u8` is not the sanctioned shape — a genuine duplicate.
        let src = "mod M\n\nnewtype Name<size: Size>\ntype Name = u8\n";
        let (collected, _) = collect(src);
        assert_eq!(collected.diagnostics.len(), 1);
        assert_eq!(collected.diagnostics[0].code, "E0304");
    }

    #[test]
    fn standalone_self_alias_still_collects_as_an_ordinary_entry() {
        // With no parameterized declaration to pair with, a self-referential
        // alias enters the scope exactly as before the law.
        let src = "mod M\n\ntype Name = Name<64>\n";
        let (collected, mut interner) = collect(src);
        assert!(
            collected.diagnostics.is_empty(),
            "pre-law behavior: {:?}",
            collected.diagnostics
        );
        let sym = interner.intern("Name");
        assert!(matches!(
            collected.scope.lookup(sym).expect("`Name` in scope").item,
            ItemRef::Type(_)
        ));
    }
}
