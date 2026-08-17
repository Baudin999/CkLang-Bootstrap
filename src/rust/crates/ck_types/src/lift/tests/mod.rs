//! Unit tests for the [`TypeRef → Ty`](super) lift — split out of `lift.rs`
//! so the module file stays under architectural rule R3's file line-count
//! cap.

use super::*;
use ck_hir::{ItemRef, ModuleData, ParamKind, SymbolEntry, Visibility};
use ck_lex::lex;
use ck_parser::parse;
use ck_span::{BytePos, FileId};

fn span() -> Span {
    Span::new(FileId(0), BytePos(0), BytePos(0))
}

/// The declared leaf `name` resolves to, as a [`Ty`] (the fixtures'
/// shorthand for "the i64 nominal", "the Bool nominal", …).
fn scalar(interner: &mut Interner, name: &str) -> Ty {
    let sym = interner.intern(name);
    Ty::nominal(
        interner.well_known_scalar(sym).expect("leaf registered"),
        Vec::new(),
    )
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

/// The first `TypeExpr` node in pre-order — the outer return type in the
/// fixtures below (its inner type arguments nest beneath it).
fn first_type_expr(node: &SyntaxNode) -> Option<&SyntaxNode> {
    if node.kind == SyntaxKind::TypeExpr {
        return Some(node);
    }
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Node(n) => first_type_expr(n.as_ref()),
        SyntaxChild::Token(_) => None,
    })
}

/// A module scope with `Size` (id 30) and `newtype List<T, size: Size>`
/// (id 20, params `[Type T, Value size: Size]`) registered — the minimal
/// shape the bounded-collection value-argument lift reads.
fn list_scope(interner: &mut Interner) -> ModuleScope {
    crate::scalar::tests::register_test_leaves(interner);
    let m_sym = interner.intern("M");
    let module = interner.alloc_module(ModuleData {
        name: m_sym,
        span: span(),
    });
    let size_sym = interner.intern("Size");
    let size_id = interner.alloc_type(ck_hir::TypeData {
        name: size_sym,
        span: span(),
    });
    let list_sym = interner.intern("List");
    let list_id = interner.alloc_type(ck_hir::TypeData {
        name: list_sym,
        span: span(),
    });
    let t_sym = interner.intern("T");
    let size_param_sym = interner.intern("size");
    interner.register_type_params(
        list_id,
        vec![
            GenericParamDecl {
                name: t_sym,
                kind: ParamKind::Type,
            },
            GenericParamDecl {
                name: size_param_sym,
                kind: ParamKind::Value { ty: size_sym },
            },
        ],
    );
    let mut scope = ModuleScope::new(module);
    scope.insert(type_entry(size_sym, size_id)).unwrap();
    scope.insert(type_entry(list_sym, list_id)).unwrap();
    // A list literal reaches `List` by its CANONICAL id, exactly as a string
    // literal reaches `String` — never by this scope's own view of the name
    // (architectural rule V6). The fixture must therefore register the id the
    // resolver's roster collection binds in a real build.
    interner.register_list_id(list_id);
    scope
}

fn lift_return_type(src: &str, scope: &ModuleScope, interner: &mut Interner) -> Ty {
    let out = parse(FileId(0), lex(FileId(0), src));
    assert!(
        out.diagnostics.is_empty(),
        "parse diags: {:?}",
        out.diagnostics
    );
    let te = first_type_expr(&out.tree).expect("a TypeExpr in the fixture");
    let tref = TypeRef::from_node(te).expect("TypeExpr is a TypeRef");
    lift_required_type_ref(tref, src, scope, interner, &[])
}

#[test]
fn bounded_collection_lifts_value_argument() {
    let mut interner = Interner::new();
    let scope = list_scope(&mut interner);
    let ty = lift_return_type(
        "mod M\nfn f() -> List<Int, 12> { x }\n",
        &scope,
        &mut interner,
    );
    let Ty::Nominal { args, .. } = &ty else {
        panic!("expected a nominal `List<...>`, got {ty:?}");
    };
    assert_eq!(args.len(), 2, "List<Int, 12> has two arguments");
    assert_eq!(args[0], scalar(&mut interner, "Int"));
    let Ty::Value { value, .. } = &args[1] else {
        panic!(
            "second argument should be a value argument, got {:?}",
            args[1]
        );
    };
    assert_eq!(*value, ConstValue::Int(12));
}

#[test]
fn bounded_collections_differ_by_size() {
    let mut interner = Interner::new();
    let scope = list_scope(&mut interner);
    let a = lift_return_type(
        "mod M\nfn f() -> List<Int, 12> { x }\n",
        &scope,
        &mut interner,
    );
    let b = lift_return_type(
        "mod M\nfn f() -> List<Int, 13> { x }\n",
        &scope,
        &mut interner,
    );
    assert_ne!(a, b, "List<Int, 12> and List<Int, 13> are distinct types");
    assert!(!crate::assignable(&a, &b));
}

#[test]
fn declared_type_wins_over_builtin_fallback() {
    // A module that declares `newtype String<size: Size>` names THAT type
    // at type position — the declaration-beats-fallback law. The lift
    // produces a parameterized nominal (not `Ty::String`, not `Unknown`),
    // and distinct size arguments are distinct types (invariant identity,
    // plan_parameters.md §3).
    let mut interner = Interner::new();
    let mut scope = list_scope(&mut interner);
    let string_sym = interner.intern("String");
    let string_id = interner.alloc_type(ck_hir::TypeData {
        name: string_sym,
        span: span(),
    });
    let size_param_sym = interner.intern("size");
    let size_sym = interner.intern("Size");
    interner.register_type_params(
        string_id,
        vec![GenericParamDecl {
            name: size_param_sym,
            kind: ParamKind::Value { ty: size_sym },
        }],
    );
    scope.insert(type_entry(string_sym, string_id)).unwrap();
    let five = lift_return_type("mod M\nfn f() -> String<5> { x }\n", &scope, &mut interner);
    let Ty::Nominal { id, args } = &five else {
        panic!("declared `String<5>` should lift to its nominal, got {five:?}");
    };
    assert_eq!(*id, string_id);
    assert!(matches!(
        args.as_slice(),
        [Ty::Value {
            value: ConstValue::Int(5),
            ..
        }]
    ));
    let eight = lift_return_type("mod M\nfn f() -> String<8> { x }\n", &scope, &mut interner);
    assert_ne!(five, eight, "String<5> and String<8> are distinct types");
    assert!(!crate::assignable(&five, &eight));
    // A module that does NOT declare `String` no longer has a `Ty`-level
    // fallback (values V4 deleted the `builtin_ty` `String` row): an undeclared
    // `String` lifts to `Ty::Unknown`, exactly like any other undeclared name.
    let mut fresh = Interner::new();
    let fallback_scope = list_scope(&mut fresh);
    let plain = lift_return_type(
        "mod M\nfn f() -> String { x }\n",
        &fallback_scope,
        &mut fresh,
    );
    assert_eq!(plain, Ty::Unknown);
}

#[test]
fn bare_head_lifts_to_its_arity_default_transparently() {
    // The same-name-by-arity law: with `type Name = Name<64>` paired
    // beside `newtype Name<size: Size>` (the resolver registered the
    // default), bare `Name` lifts to the IDENTICAL type the explicit
    // `Name<64>` spelling does — same TypeId, same args (alias
    // transparency, never a wrapper) — while `Name<8>` stays distinct.
    let mut interner = Interner::new();
    let mut scope = list_scope(&mut interner);
    let name_sym = interner.intern("Name");
    let name_id = interner.alloc_type(ck_hir::TypeData {
        name: name_sym,
        span: span(),
    });
    let size_param_sym = interner.intern("size");
    let size_sym = interner.intern("Size");
    interner.register_type_params(
        name_id,
        vec![GenericParamDecl {
            name: size_param_sym,
            kind: ParamKind::Value { ty: size_sym },
        }],
    );
    interner.register_arity_default(name_id, vec![64]);
    scope.insert(type_entry(name_sym, name_id)).unwrap();
    let bare = lift_return_type("mod M\nfn f() -> Name { x }\n", &scope, &mut interner);
    let explicit = lift_return_type("mod M\nfn f() -> Name<64> { x }\n", &scope, &mut interner);
    assert_eq!(bare, explicit, "bare `Name` IS `Name<64>`");
    assert!(crate::assignable(&bare, &explicit));
    let Ty::Nominal { id, args } = &bare else {
        panic!("expected the parameterized nominal, got {bare:?}");
    };
    assert_eq!(*id, name_id);
    assert!(matches!(
        args.as_slice(),
        [Ty::Value {
            value: ConstValue::Int(64),
            ..
        }]
    ));
    let eight = lift_return_type("mod M\nfn f() -> Name<8> { x }\n", &scope, &mut interner);
    assert_ne!(bare, eight, "`Name<8>` stays a distinct type");
    assert!(!crate::assignable(&eight, &bare));
}

#[test]
fn list_literal_nominal_builds_bounded_list() {
    let mut interner = Interner::new();
    let scope = list_scope(&mut interner);
    let elem = scalar(&mut interner, "Int");
    let ty = list_literal_nominal(elem, 3, &scope, &mut interner);
    let Ty::Nominal { args, .. } = &ty else {
        panic!("expected a nominal `List<...>`, got {ty:?}");
    };
    assert_eq!(args.len(), 2, "a list literal types as `List<Elem, Bound>`");
    assert_eq!(args[0], scalar(&mut interner, "Int"));
    let Ty::Value { value, .. } = &args[1] else {
        panic!("the bound should be a value argument, got {:?}", args[1]);
    };
    assert_eq!(
        *value,
        ConstValue::Int(3),
        "the bound is the literal's length"
    );
}

#[test]
fn list_literal_type_is_identical_to_annotation() {
    // The synthesized type of `[1, 2, 3]` (List<Int, 3>) must be the *same*
    // type a `List<Int, 3>` annotation lifts to — same args, including the
    // size value parameter's name + declared type — so the literal is
    // assignable into the annotated slot under invariant equality.
    let mut interner = Interner::new();
    let scope = list_scope(&mut interner);
    let elem = scalar(&mut interner, "Int");
    let from_literal = list_literal_nominal(elem, 3, &scope, &mut interner);
    let from_annotation = lift_return_type(
        "mod M\nfn f() -> List<Int, 3> { x }\n",
        &scope,
        &mut interner,
    );
    assert_eq!(
        from_literal, from_annotation,
        "literal and annotation must produce the identical `List<Int, 3>` type"
    );
    assert!(crate::assignable(&from_literal, &from_annotation));
}

#[test]
fn list_literal_fail_softs_without_list_in_scope() {
    // Until the prelude/stdlib registers `List`, a list literal types to
    // `Unknown` — exactly the degradation a `List<Int, N>` annotation
    // suffers — rather than fabricating a nominal.
    let mut interner = Interner::new();
    crate::scalar::tests::register_test_leaves(&mut interner);
    let m_sym = interner.intern("M");
    let module = interner.alloc_module(ModuleData {
        name: m_sym,
        span: span(),
    });
    let scope = ModuleScope::new(module);
    let elem = scalar(&mut interner, "Int");
    let ty = list_literal_nominal(elem, 3, &scope, &mut interner);
    assert_eq!(ty, Ty::Unknown);
}

/// The first node of `kind` in pre-order — used to reach the `TupleType`
/// return node the tuple fixtures below carry.
fn first_of_kind(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    if node.kind == kind {
        return Some(node);
    }
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Node(n) => first_of_kind(n.as_ref(), kind),
        SyntaxChild::Token(_) => None,
    })
}

fn lift_tuple_return_type(src: &str, scope: &ModuleScope, interner: &mut Interner) -> Ty {
    let out = parse(FileId(0), lex(FileId(0), src));
    assert!(
        out.diagnostics.is_empty(),
        "parse diags: {:?}",
        out.diagnostics
    );
    let tt = first_of_kind(&out.tree, SyntaxKind::TupleType).expect("a TupleType in the fixture");
    let tref = TypeRef::from_node(tt).expect("TupleType is a TypeRef");
    lift_required_type_ref(tref, src, scope, interner, &[])
}

#[test]
fn positional_tuple_type_lifts_to_structural_tuple() {
    let mut interner = Interner::new();
    let scope = list_scope(&mut interner);
    let ty = lift_tuple_return_type(
        "mod M\nfn f() -> (| Int, Bool |) { x }\n",
        &scope,
        &mut interner,
    );
    let expected = Ty::tuple(vec![
        scalar(&mut interner, "Int"),
        scalar(&mut interner, "Bool"),
    ]);
    assert_eq!(ty, expected);
}

#[test]
fn labeled_tuple_type_lifts_to_named_tuple() {
    // Ruling 4 (`plan_values_02.md` §2a): a labeled tuple is the NAMED, sealed
    // spelling — its labels REACH the type as a `Ty::NamedTuple`, distinct from
    // the positional `Ty::Tuple` of the label-free twin.
    let mut interner = Interner::new();
    let scope = list_scope(&mut interner);
    let named = lift_tuple_return_type(
        "mod M\nfn f() -> (| a: Int, b: Bool |) { x }\n",
        &scope,
        &mut interner,
    );
    let a = interner.intern("a");
    let b = interner.intern("b");
    let expected = Ty::named_tuple(vec![
        (a, scalar(&mut interner, "Int")),
        (b, scalar(&mut interner, "Bool")),
    ]);
    assert_eq!(named, expected);
    // The labels are genuinely carried (not the positional shape).
    assert!(matches!(named, Ty::NamedTuple(_)), "labels reach the type");
}

#[test]
fn mixed_label_tuple_lifts_to_named_with_empty_slot() {
    // The parser allows a per-component optional label, so a MIXED tuple
    // (`(| a: Int, Bool |)`) parses. It is an unruled, unreachable corner; the
    // lift's decision is: any label present ⇒ `Ty::NamedTuple`, and an unlabeled
    // slot interns the EMPTY symbol — an unaddressable component (a `.field`
    // read carries a non-empty name, so it resolves Missing). No new diagnostic.
    let mut interner = Interner::new();
    let scope = list_scope(&mut interner);
    let mixed = lift_tuple_return_type(
        "mod M\nfn f() -> (| a: Int, Bool |) { x }\n",
        &scope,
        &mut interner,
    );
    let a = interner.intern("a");
    let empty = interner.intern("");
    let expected = Ty::named_tuple(vec![
        (a, scalar(&mut interner, "Int")),
        (empty, scalar(&mut interner, "Bool")),
    ]);
    assert_eq!(mixed, expected);
}
