//! The **value-parameter argument-form check** — a value slot takes a NUMBER
//! the compiler computed from source, enforced as an ordinary type error.
//!
//! A named lowercase parameter (`newtype Name<size: Size>`,
//! `record Car<passengers: u8>`) is a **value slot** at every instantiation
//! site. Two spellings supply its number: a literal (`Name<5>`), and a module
//! `const` whose initializer folded (`Name<CAP>` — Law 1, since a size must be
//! spellable by the `const` that derives it; the fold is
//! `ck_resolve::const_values` and the slot rule is
//! [`crate::lift::value_slot_const`]). Parameter arithmetic at the use site is
//! still gated on the const-eval fork (`plan_parameters.md` §4, OQ#25).
//!
//! Anything else in that slot — a binder (`Name<n>`), a type (`Name<Int>`), a
//! `const` the fold could not settle — is **E0742**: a normal diagnostic,
//! never a panic and never a silent `Unknown` absorption.
//!
//! The check is **one generic walk**: every `TypeExpr` in the module tree
//! whose head resolves to a declared type with registered
//! [`GenericParamDecl`]s has its argument slots paired positionally against
//! the declaration's parameter kinds — the same slotting
//! [`crate::lift`]'s `lift_generic_args` applies — and each value slot filled
//! by a node (not a literal token) is diagnosed. No type name is ever
//! matched: the parameter is data in the declaration (`plan_parameters.md`
//! lock §8.2).
//!
//! Non-`TypeExpr` homes of a `GenericArgs` list are out of scope by
//! construction: a `composes Collection<T, size>` clause and an
//! `impl Show<Cat>` head hang their `GenericArgs` beside a bare name token
//! (no wrapping `TypeExpr`), and both surfaces belong to the traits slice.

use ck_diag::Diagnostic;
use ck_hir::{GenericParamDecl, Interner, ItemRef, ModuleScope, ParamKind};
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeRef};

use crate::diag::{e0742, e0752};

/// Walk `tree` and diagnose every non-literal argument in a value-parameter
/// slot (**E0742**). Called once per module by the type-check drivers; the
/// walk is read-only and independent of the body-checking cursor.
pub fn check_value_param_args(
    tree: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if tree.kind == SyntaxKind::TypeExpr {
        check_type_expr(tree, src, scope, interner, diagnostics);
    }
    // An impl head's type-argument list is a **declaration position**: a
    // lowercase value binder there (`impl Concat<String<sa>, String<sb>,
    // String<sa + sb>>`) is legal (const-parameterised impl generics, OQ#25),
    // NOT the gated "arguments never pin" use-site surface E0742 guards. Skip
    // the whole head arg list; every other subtree — including the impl's method
    // signatures — is still walked, so a use-site `String<n>` in a method
    // parameter still fires E0742.
    let head_args = if tree.kind == SyntaxKind::ImplDecl {
        first_node_of_kind(tree, SyntaxKind::GenericArgs)
    } else {
        None
    };
    for child in &tree.children {
        if let SyntaxChild::Node(n) = child {
            if head_args.is_some_and(|ha| std::ptr::eq(n.as_ref(), ha)) {
                continue;
            }
            check_value_param_args(n, src, scope, interner, diagnostics);
        }
    }
}

/// Check one `TypeExpr`'s argument list against its head's declared parameter
/// kinds. A head with no `GenericArgs`, no single-segment path, no scope
/// entry, or no registered parameters contributes nothing — those shapes are
/// other checks' concerns (or fail-soft by the lift's contract).
fn check_type_expr(
    node: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(args_node) = first_node_of_kind(node, SyntaxKind::GenericArgs) else {
        return;
    };
    let Some(head) = single_head(node, src) else {
        return;
    };
    let sym = interner.intern(head);
    let Some(entry) = scope.lookup(sym) else {
        return;
    };
    let ItemRef::Type(type_id) = entry.item else {
        return;
    };
    let params: Vec<GenericParamDecl> = interner.generic_params(type_id).to_vec();
    if params.is_empty() {
        return;
    }
    // Pair argument slots positionally against the declared parameter kinds —
    // the same slotting `lift_generic_args` applies. A literal / wildcard
    // token fills its slot legally (wildcards and string-valued parameters
    // are later slices); a NODE (any type expression) in a VALUE slot is the
    // gated const-parameterised surface — E0742.
    let mut slot = 0usize;
    for child in &args_node.children {
        match child {
            SyntaxChild::Node(n) => {
                if TypeRef::from_node(n.as_ref()).is_some() {
                    check_value_slot_node(
                        n.as_ref(),
                        params.get(slot),
                        head,
                        src,
                        scope,
                        interner,
                        diagnostics,
                    );
                    slot += 1;
                }
            }
            // A literal (`4`, `"Admin"`) in a TYPE slot is the reverse
            // kind-mismatch of E0742 — a value where a type is required (debt
            // #12: `List<4, 4>`). A literal never names a type, so the slot
            // silently absorbs to `Unknown`; diagnose it as E0752 here. A
            // literal in a VALUE slot (`String<8>`, `List<u8, 4>`) is legal and
            // passes. A wildcard `_` is an inference hole (a later slice) — it
            // stays silent regardless of the slot's kind.
            SyntaxChild::Token(t)
                if matches!(t.kind, SyntaxKind::IntLit | SyntaxKind::StringLit) =>
            {
                if let Some(GenericParamDecl {
                    name,
                    kind: ParamKind::Type,
                }) = params.get(slot)
                {
                    let param = interner.resolve(*name).to_owned();
                    let arg = &src[t.span.start.to_usize()..t.span.end.to_usize()];
                    diagnostics.push(e0752(&param, head, arg, t.span));
                }
                slot += 1;
            }
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Underscore => {
                slot += 1;
            }
            SyntaxChild::Token(_) => {}
        }
    }
}

/// Diagnose a **node** (type expression) filling the value slot at `param` —
/// **E0742**, unless it is a concrete tag or a folded module `const`.
///
/// Two spellings are legal and are recognised by the SAME rules the lift
/// applies, so what checks and what lifts can never disagree:
///
/// - a bare (or declared-type-qualified) nullary variant of the parameter's
///   declared `data` type is a concrete tag (`Money<USD>`, debt #32) —
///   [`crate::lift::value_slot_tag`];
/// - a bare name binding a module `const` that folded to a non-negative integer
///   is that number (`List<byte, WINDOW>`) — [`crate::lift::value_slot_const`].
///   A const that did NOT fold (outside the initializer frame, a cycle, an
///   overflow, a negative size) is still the gated non-literal and still fires:
///   the compiler has no number for it, and a size it cannot compute is a
///   refusal, never a guess.
///
/// Only a genuine non-literal (a binder `n`, a type `Int`) fires. A non-value
/// slot (a type parameter filled by a type) is fine and contributes nothing.
#[allow(clippy::too_many_arguments)] // the slot check threads the arg node, its declared param, the head name for the message, plus source/scope/interner and the diagnostic sink.
fn check_value_slot_node(
    node: &SyntaxNode,
    param: Option<&GenericParamDecl>,
    head: &str,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(
        param_decl @ GenericParamDecl {
            name,
            kind: ParamKind::Value { .. },
        },
    ) = param
    else {
        return;
    };
    if crate::lift::value_slot_tag(node, Some(param_decl), src, scope, interner).is_some()
        || crate::lift::value_slot_const(node, Some(param_decl), src, scope, interner).is_some()
    {
        return;
    }
    let param_name = interner.resolve(*name).to_owned();
    let arg = &src[node.span.start.to_usize()..node.span.end.to_usize()];
    diagnostics.push(e0742(&param_name, head, arg, node.span));
}

/// The single head identifier of a `TypeExpr`'s `TypePath`. `None` for a
/// multi-segment path (`Mod::Type` — the cross-module type-position axis is a
/// later slice) or a malformed node.
fn single_head<'a>(node: &'a SyntaxNode, src: &'a str) -> Option<&'a str> {
    let path = first_node_of_kind(node, SyntaxKind::TypePath)?;
    let mut idents = path.children.iter().filter_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => {
            Some(&src[t.span.start.to_usize()..t.span.end.to_usize()])
        }
        _ => None,
    });
    let head = idents.next()?;
    idents.next().is_none().then_some(head)
}

/// The first direct child node of `node` whose kind is `kind` — the same
/// local utility the lift keeps (kept local so the crate boundary stays
/// clean).
fn first_node_of_kind(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    node.children.iter().find_map(|child| match child {
        SyntaxChild::Node(n) if n.kind == kind => Some(n.as_ref()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ck_hir::{ModuleData, Symbol, SymbolEntry, TypeData, Visibility};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::{BytePos, FileId, Span};

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(0))
    }

    fn type_entry(name: Symbol, id: ck_hir::TypeId) -> SymbolEntry {
        SymbolEntry {
            name,
            name_span: span(),
            item: ItemRef::Type(id),
            vis: Visibility::Public,
            has_header: true,
            has_impl: true,
        }
    }

    /// A scope holding `newtype Name<size: Size>` (params `[Value size: Size]`)
    /// and `newtype Pair<T, size: Size>` — the two shapes the slotting must
    /// pair correctly.
    fn param_scope(interner: &mut Interner) -> ModuleScope {
        let m_sym = interner.intern("M");
        let module = interner.alloc_module(ModuleData {
            name: m_sym,
            span: span(),
        });
        let size_sym = interner.intern("Size");
        let size_param = interner.intern("size");
        let t_sym = interner.intern("T");
        let mut scope = ModuleScope::new(module);
        let name_sym = interner.intern("Name");
        let name_id = interner.alloc_type(TypeData {
            name: name_sym,
            span: span(),
        });
        interner.register_type_params(
            name_id,
            vec![GenericParamDecl {
                name: size_param,
                kind: ParamKind::Value { ty: size_sym },
            }],
        );
        scope.insert(type_entry(name_sym, name_id)).unwrap();
        let pair_sym = interner.intern("Pair");
        let pair_id = interner.alloc_type(TypeData {
            name: pair_sym,
            span: span(),
        });
        interner.register_type_params(
            pair_id,
            vec![
                GenericParamDecl {
                    name: t_sym,
                    kind: ParamKind::Type,
                },
                GenericParamDecl {
                    name: size_param,
                    kind: ParamKind::Value { ty: size_sym },
                },
            ],
        );
        scope.insert(type_entry(pair_sym, pair_id)).unwrap();
        insert_money_over_currency(&mut scope, interner);
        insert_consts(&mut scope, interner);
        scope
    }

    /// Extend `scope` with `data Currency { USD, EUR }` + `newtype Money<currency:
    /// Currency>` — a TAG-parameterized value slot, where a bare variant of the
    /// declared `data` type is a concrete tag, NOT the gated non-literal E0742
    /// guards (debt #32).
    fn insert_money_over_currency(scope: &mut ModuleScope, interner: &mut Interner) {
        let currency_sym = interner.intern("Currency");
        let currency_id = interner.alloc_type(TypeData {
            name: currency_sym,
            span: span(),
        });
        let variants = ["USD", "EUR"]
            .iter()
            .map(|v| {
                let vname = interner.intern(v);
                ck_hir::VariantInfo {
                    name: vname,
                    type_id: interner.alloc_type(TypeData {
                        name: vname,
                        span: span(),
                    }),
                    payload_arity: 0,
                }
            })
            .collect();
        interner.register_data(currency_id, ck_hir::DataInfo { variants });
        scope.insert(type_entry(currency_sym, currency_id)).unwrap();
        let money_sym = interner.intern("Money");
        let money_id = interner.alloc_type(TypeData {
            name: money_sym,
            span: span(),
        });
        let currency_param = interner.intern("currency");
        interner.register_type_params(
            money_id,
            vec![GenericParamDecl {
                name: currency_param,
                kind: ParamKind::Value { ty: currency_sym },
            }],
        );
        scope.insert(type_entry(money_sym, money_id)).unwrap();
    }

    /// Extend `scope` with two module consts: `SIZE`, which the closure's fold
    /// settled to 5, and `WOBBLY`, which it could not settle (a cycle, an
    /// overflow, or a form outside the frame). The pair is the whole law — a
    /// number the compiler HAS may spell a size; one it does not have may not.
    fn insert_consts(scope: &mut ModuleScope, interner: &mut Interner) {
        for (name, value) in [("SIZE", Some(5i64)), ("WOBBLY", None)] {
            let sym = interner.intern(name);
            let id = interner.alloc_const(ck_hir::ConstData {
                name: sym,
                span: span(),
            });
            if let Some(value) = value {
                interner.register_const_value(id, ck_hir::ConstScalar::Int(value));
            }
            scope
                .insert(SymbolEntry {
                    name: sym,
                    name_span: span(),
                    item: ItemRef::Const(id),
                    vis: Visibility::Public,
                    has_header: true,
                    has_impl: true,
                })
                .unwrap();
        }
    }

    fn diagnostics_for(src: &str) -> Vec<Diagnostic> {
        let mut interner = Interner::new();
        let scope = param_scope(&mut interner);
        let out = parse(FileId(0), lex(FileId(0), src));
        assert!(
            out.diagnostics.is_empty(),
            "parse diags: {:?}",
            out.diagnostics
        );
        let mut diags = Vec::new();
        check_value_param_args(&out.tree, src, &scope, &mut interner, &mut diags);
        diags
    }

    #[test]
    fn literal_value_argument_is_clean() {
        let diags = diagnostics_for("mod M\nfn f(s: Name<5>) -> Name<5> { s }\n");
        assert!(diags.is_empty(), "unexpected: {diags:?}");
    }

    #[test]
    fn non_literal_value_argument_fires_e0742() {
        let diags = diagnostics_for("mod M\nfn f(n: Size, s: Name<n>) -> Unit { }\n");
        assert_eq!(diags.len(), 1, "one offending slot: {diags:?}");
        assert_eq!(diags[0].code, "E0742");
        assert!(diags[0].message.contains("`size`"), "{}", diags[0].message);
        assert!(diags[0].message.contains("`n`"), "{}", diags[0].message);
    }

    #[test]
    fn mixed_params_pair_positionally() {
        // `Pair<Int, 4>` — a type in the TYPE slot and a literal in the VALUE
        // slot — is clean; `Pair<Int, n>` fires on the value slot only.
        let clean = diagnostics_for("mod M\nfn f(p: Pair<Int, 4>) -> Unit { }\n");
        assert!(clean.is_empty(), "unexpected: {clean:?}");
        let bad = diagnostics_for("mod M\nfn f(p: Pair<Int, n>) -> Unit { }\n");
        assert_eq!(bad.len(), 1, "value slot only: {bad:?}");
        assert_eq!(bad[0].code, "E0742");
    }

    #[test]
    fn literal_in_a_type_slot_fires_e0752() {
        // `Pair<4, 4>` — a literal in the TYPE slot (`T`) is the reverse
        // kind-mismatch (debt #12); the literal in the VALUE slot (`size`) is
        // legal. One E0752, on the type slot only.
        let diags = diagnostics_for("mod M\nfn f(p: Pair<4, 4>) -> Unit { }\n");
        assert_eq!(diags.len(), 1, "type slot only: {diags:?}");
        assert_eq!(diags[0].code, "E0752");
        assert!(diags[0].message.contains("`T`"), "{}", diags[0].message);
    }

    #[test]
    fn literal_in_a_value_slot_stays_clean() {
        // `String<8>`-style value positions are legal — `Name<5>` and
        // `Pair<Int, 4>` fill VALUE slots with literals and never fire E0752.
        let name = diagnostics_for("mod M\nfn f(s: Name<5>) -> Unit { }\n");
        assert!(name.is_empty(), "value slot literal is legal: {name:?}");
        let pair = diagnostics_for("mod M\nfn f(p: Pair<Int, 4>) -> Unit { }\n");
        assert!(pair.is_empty(), "type + value slots are clean: {pair:?}");
    }

    #[test]
    fn concrete_tag_in_a_value_slot_is_not_e0742() {
        // `Money<USD>` / `Money<EUR>` — a nullary variant of the parameter's
        // declared `data Currency` type is a CONCRETE TAG (debt #32), legal in a
        // value slot; the qualified `Money<Currency::USD>` spelling too. Only a
        // genuine non-literal (`Money<n>`, a binder) still fires E0742.
        let usd = diagnostics_for("mod M\nfn f(m: Money<USD>) -> Unit { }\n");
        assert!(usd.is_empty(), "a concrete tag is legal: {usd:?}");
        let eur = diagnostics_for("mod M\nfn f(m: Money<EUR>) -> Unit { }\n");
        assert!(eur.is_empty(), "a concrete tag is legal: {eur:?}");
        let qualified = diagnostics_for("mod M\nfn f(m: Money<Currency::USD>) -> Unit { }\n");
        assert!(
            qualified.is_empty(),
            "a qualified tag is legal: {qualified:?}"
        );
        // A non-variant name in the tag slot is still the gated non-literal.
        let bad = diagnostics_for("mod M\nfn f(m: Money<n>) -> Unit { }\n");
        assert_eq!(bad.len(), 1, "a binder is still E0742: {bad:?}");
        assert_eq!(bad[0].code, "E0742");
    }

    #[test]
    fn a_folded_const_in_a_value_slot_is_not_e0742() {
        // `Name<SIZE>` where the closure's fold settled `SIZE` to 5 — a number
        // the compiler computed from source, so the slot is filled, not gated.
        let name = diagnostics_for("mod M\nfn f(s: Name<SIZE>) -> Unit { }\n");
        assert!(name.is_empty(), "a folded const is a size: {name:?}");
        let pair = diagnostics_for("mod M\nfn f(p: Pair<Int, SIZE>) -> Unit { }\n");
        assert!(pair.is_empty(), "type + const slots are clean: {pair:?}");
    }

    #[test]
    fn an_unfoldable_const_in_a_value_slot_still_fires_e0742() {
        // `WOBBLY` is declared but the fold could not settle it, so the
        // compiler has no number for the slot. A size it cannot compute is a
        // refusal, never a guess — the gated non-literal, exactly as a binder.
        let diags = diagnostics_for("mod M\nfn f(s: Name<WOBBLY>) -> Unit { }\n");
        assert_eq!(diags.len(), 1, "one offending slot: {diags:?}");
        assert_eq!(diags[0].code, "E0742");
    }

    #[test]
    fn a_const_in_a_type_slot_is_not_read_as_a_size() {
        // `Pair<SIZE, 4>` — `SIZE` fills the TYPE parameter `T`. The const rule
        // is keyed on the slot's declared KIND, so it never fires here; the
        // slot fails as the unresolved type it is, elsewhere.
        let diags = diagnostics_for("mod M\nfn f(p: Pair<SIZE, 4>) -> Unit { }\n");
        assert!(diags.is_empty(), "no value-slot diagnostic: {diags:?}");
    }

    #[test]
    fn unparameterized_heads_are_ignored() {
        // `Unknown<9>` resolves to nothing in scope — other checks' concern.
        let diags = diagnostics_for("mod M\nfn f(x: Unknown<9>) -> Unit { }\n");
        assert!(diags.is_empty(), "unexpected: {diags:?}");
    }
}
