//! The **value-parameter argument-form check** — a value slot takes a NUMBER
//! the compiler computed from source, enforced as an ordinary type error.
//!
//! A named lowercase parameter (`newtype Name<size: Size>`,
//! `record Car<passengers: u8>`) is a **value slot** at every instantiation
//! site, and the rule for what may fill it is one sentence:
//!
//! > **A name in a value slot is legal iff it is BOUND** — by an enclosing
//! > generic scope (a type declaration's `<…>` list, an `impl` head, or a `fn`'s
//! > binder list), by a module `const` the fold settled, or as a concrete tag.
//! > Otherwise **E0742** (a numeric slot) or **E0757** (a closed-`data`-tag
//! > slot), chosen by the slot's DECLARED ascription — see below.
//!
//! Four spellings satisfy it. A literal (`Name<5>`); a module `const` whose
//! initializer folded (`Name<CAP>` — Law 1, since a size must be spellable by the
//! `const` that derives it); ARITHMETIC over those (`Name<PAGE + 1>`,
//! `List<byte, 64 * 2>`), which reads one number out of one frame
//! (`ck_resolve::const_values`); and a **bound binder** (`List<Int, n>` inside
//! `impl Collection<List<Int, n>, Int>`), whose number arrives when
//! monomorphisation substitutes a literal at each concrete instantiation — so
//! every concrete layout is still a number the compiler computed from source.
//! A `fn`'s own value binder, `fn f<n: Size>`, is refused where it is declared
//! (E0768, [`crate::param_bound::refuse_fn_value_binders`]); it still binds
//! here, so its uses draw no second diagnostic for the one cause.
//!
//! Anything else — a FREE binder (`Name<n>` with `n` bound nowhere), a type
//! (`Name<Int>`, and a TYPE binder in a value slot is the same mistake), a
//! `const` the fold could not settle, arithmetic it could not settle — is
//! **E0742**: a normal diagnostic, never a panic and never a silent `Unknown`
//! absorption.
//!
//! **Two codes, chosen by the DECLARED ascription** ([`closed_tag_slot`]). The
//! sentence above is the *numeric* slot's rule — the one whose declaration reads
//! `size: Size`, and whose admissible set is "a number the compiler has". A slot
//! ascribed a closed `data` sum (`Money<currency: Currency>`) has a different
//! admissible set: exactly that sum's nullary variants, of which `USD` is one
//! and `ZZZ` is not, and no number is in it at all. That refusal is **E0757**.
//! The rule the walk applies is still one sentence — *the ascription says what
//! may fill the slot, and this argument is not it* — but the two admissible sets
//! are disjoint, so one message cannot state both without saying two different
//! things depending on where it landed (Law 2: no diagnostic carrying two
//! facts). Nothing else about the walk branches: the same four recognisers run
//! in the same order, and only the code the refusal is *spelled* with differs.
//!
//! **Nothing here is keyed on position.** The walk carries a binder scope and
//! asks one question at every slot; it does not ask whether the slot sits in an
//! impl head, a signature, a field, or a `where`-clause. An earlier revision did
//! ask — it skipped an impl head's argument list wholesale, because a lowercase
//! binder there is legal — and the cost was that the same binder stayed illegal
//! in the very method signatures the head was written to serve.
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
//! "The same slotting" is load-bearing and was once only nearly true: this walk
//! advanced its cursor per *type reference* while the lift advanced per
//! *argument*, so a `GenericValueExpr` argument (`Pair2<1 + 1, Int>`) advanced
//! neither and every later argument was read against the wrong parameter — the
//! `Int` filling `T` drew `size`'s E0742. Both cursors now advance once per
//! argument node, unconditionally.
//!
//! A `GenericArgs` list with no wrapping `TypeExpr` is out of reach by
//! construction, not by exemption: a `composes Collection<T, size>` clause and
//! an `impl Show<Cat>` head hang theirs beside a bare name token, and the head's
//! own parameter kinds are a trait's, which the interner records per `TypeId`
//! and not per `TraitId`. The head's ARGUMENTS are ordinary `TypeExpr`s and are
//! checked like any other — `impl Collection<List<Int, n>, Int>` reaches this
//! walk at `List<Int, n>`, and passes because the head bound `n`, not because
//! anything skipped it.

use ck_diag::Diagnostic;
use ck_hir::{GenericParamDecl, Interner, ModuleScope, ParamKind};
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode};

use crate::diag::{e0742, e0752, e0757};
use crate::lift::GenericParam;
use crate::param_scope::{ParamScope, SlotReading};

/// Walk `tree` and diagnose every unbound name in a value-parameter slot
/// (**E0742**). Called once per module by the type-check drivers; the walk is
/// read-only and independent of the body-checking cursor.
pub fn check_value_param_args(
    tree: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let params = ParamScope::default();
    walk(tree, &[], params, src, scope, interner, diagnostics);
}

/// Walk one node under the binder scope `binders`, extending that scope with
/// whatever the node itself binds before descending.
///
/// **There is no position here.** The walk does not ask whether it is inside an
/// impl head, a signature, a field, or a `where`-clause; it asks only what is in
/// scope. That is the whole correction: the old walk skipped an `impl` head's
/// argument list wholesale, because a lowercase binder there is legal — which
/// made legality a fact about POSITION, and left the same binder illegal in the
/// very method signatures the head was written to serve.
fn walk(
    node: &SyntaxNode,
    binders: &[GenericParam],
    params: ParamScope<'_, '_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // What this node binds, appended to what encloses it — a binder scope nests.
    // `next_var` is local and discarded: this walk asks only WHICH names are
    // bound and with what kind, never which type variable a type binder drew.
    let mut next_var = 0u32;
    let introduced = crate::lift::decl_binders(node, src, scope, interner, &mut next_var);
    let nested: Vec<GenericParam>;
    let here: &[GenericParam] = if introduced.is_empty() {
        binders
    } else {
        nested = [binders, introduced.as_slice()].concat();
        &nested
    };
    if node.kind == SyntaxKind::TypeExpr {
        check_type_expr(node, (here, params), src, scope, interner, diagnostics);
    }
    if let Some(list) = crate::param_scope::param_list(node) {
        walk_signature(node, list, here, src, scope, interner, diagnostics);
        return;
    }
    for child in &node.children {
        if let SyntaxChild::Node(n) = child {
            walk(n.as_ref(), here, params, src, scope, interner, diagnostics);
        }
    }
}

/// Walk a declaration that has parameters: a parameter is in scope for the
/// parameters after it, the return type and the body, and nowhere before
/// itself ([`crate::param_scope`]). Children before the list see none.
#[allow(clippy::too_many_arguments)] // the walk's own threading (binders, source, scope, interner, sink) plus the declaration and its list.
fn walk_signature(
    node: &SyntaxNode,
    list: &SyntaxNode,
    binders: &[GenericParam],
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let all = crate::param_scope::sig_params(list, src, interner);
    let ret = node.children.iter().find_map(|c| match c {
        SyntaxChild::Node(n) if n.kind == SyntaxKind::ReturnType => {
            n.children.iter().find_map(|c| match c {
                SyntaxChild::Node(t) => ck_syntax::TypeRef::from_node(t.as_ref()),
                SyntaxChild::Token(_) => None,
            })
        }
        _ => None,
    });
    let named = crate::param_scope::named_params(&all, ret, (binders, src, scope), interner);
    let mut past_list = false;
    for child in &node.children {
        let SyntaxChild::Node(n) = child else {
            continue;
        };
        if std::ptr::eq(n.as_ref(), list) {
            past_list = true;
            let mut index = 0;
            for p in &list.children {
                let SyntaxChild::Node(p) = p else { continue };
                let here = ParamScope::new(&all, index, false, &named);
                walk(p.as_ref(), binders, here, src, scope, interner, diagnostics);
                index += usize::from(p.kind == SyntaxKind::Param);
            }
            continue;
        }
        let visible = if past_list { all.len() } else { 0 };
        let in_body = past_list && n.kind != SyntaxKind::ReturnType;
        let here = ParamScope::new(&all, visible, in_body, &named);
        walk(n.as_ref(), binders, here, src, scope, interner, diagnostics);
    }
}

/// Check one `TypeExpr`'s argument list against its head's declared parameter
/// kinds. A head with no `GenericArgs`, no single-segment path, no scope
/// entry, or no registered parameters contributes nothing — those shapes are
/// other checks' concerns (or fail-soft by the lift's contract).
fn check_type_expr(
    node: &SyntaxNode,
    (binders, params): (&[GenericParam], ParamScope<'_, '_>),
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
    // The head resolves exactly as the LIFT resolves it — module scope first,
    // then the project-global nominal roster (`crate::lift::resolve_head_type_id`).
    // While this was a bare `scope.lookup`, a stdlib head missed in every app
    // module and the whole slot check was skipped: `record Holder { bytes:
    // List<byte, WOBBLY> }` checked clean and the field absorbed to unbounded — a
    // Law 1 breach with no diagnostic, of the same class as `list_literal_nominal`'s
    // lost size determinism (rule V6b). Closing it is only safe once the walk
    // knows what is BOUND, which it now does; before that it refused the stdlib's
    // own size-generic signatures.
    let Some(type_id) = crate::lift::resolve_head_type_id(head, scope, interner) else {
        return;
    };
    let sig = params;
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
            // EVERY argument node fills its own slot, whatever it is — the same
            // cursor rule `lift_generic_args` keeps. Gating the advance on
            // `TypeRef::from_node` skipped the shapes that are not type
            // references at all (a `GenericValueExpr`), which slid every later
            // argument one slot left and blamed a type argument for a value
            // parameter it never filled.
            SyntaxChild::Node(n) => {
                check_value_slot_node(
                    n.as_ref(),
                    params.get(slot),
                    head,
                    (binders, sig),
                    src,
                    scope,
                    interner,
                    diagnostics,
                );
                slot += 1;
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
/// **E0742** unless the slot names a number the compiler has, or a name that is
/// BOUND.
///
/// One rule, and it holds in every position: *a name in a value slot is legal iff
/// it is bound.* Four spellings satisfy it, and each is recognised by the SAME
/// predicate the lift applies, so what checks and what lifts can never disagree:
///
/// - a bare (or declared-type-qualified) nullary variant of the parameter's
///   declared `data` type is a concrete tag (`Money<USD>`, debt #32) —
///   [`crate::lift::value_slot_tag`];
/// - a bare name binding a module `const` that folded to a non-negative integer
///   is that number (`List<byte, WINDOW>`) — [`crate::lift::value_slot_const`].
///   A const that did NOT fold (outside the initializer frame, a cycle, an
///   overflow, a negative size) is still unbound and still fires: the compiler
///   has no number for it, and a size it cannot compute is a refusal, never a
///   guess;
/// - a **type-level value expression** the same fold settles (`List<byte,
///   64 * 2>`, `Slot<PAGE + 1>`) — [`crate::lift::value_slot_expr`]. One that
///   does not settle fires for the same reason a wobbly `const` does;
/// - a name an enclosing generic scope **binds** — a type declaration's or a
///   `fn`'s `<n: Size>` binder, or an `impl` head's `n` — including arithmetic
///   over such names (`String<sa + sb>`), which is bound iff each of its names is
///   ([`crate::lift::value_slot_names_are_bound`]). Monomorphisation substitutes
///   a literal at each concrete instantiation, so Law 1 still holds: every
///   concrete layout is a number the compiler computed from source.
///
/// Only a genuinely FREE name (`n` under no binder) or a type in a value slot
/// (`List<Int, T>` — a type binder is not a value binder) fires. A non-value slot
/// (a type parameter filled by a type) is fine and contributes nothing.
#[allow(clippy::too_many_arguments)] // the slot check threads the arg node, its declared param, the head name for the message and the binder scope, plus source/scope/interner and the diagnostic sink.
fn check_value_slot_node(
    node: &SyntaxNode,
    param: Option<&GenericParamDecl>,
    head: &str,
    (binders, sig): (&[GenericParam], ParamScope<'_, '_>),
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
    // An earlier parameter is the innermost scope, as it is in the lift.
    match sig.read_slot(node, param_decl, (binders, src, scope), interner) {
        SlotReading::Bound => return,
        SlotReading::Refused(d) => {
            diagnostics.push(d);
            return;
        }
        SlotReading::NotAParam => {}
    }
    if crate::lift::value_slot_tag(node, Some(param_decl), src, scope, interner).is_some()
        || crate::lift::value_slot_const(node, Some(param_decl), src, scope, interner).is_some()
        || crate::lift::value_slot_expr(node, Some(param_decl), src, scope, interner).is_some()
        || crate::lift::value_slot_names_are_bound(node, src, scope, interner, binders)
    {
        return;
    }
    let param_name = interner.resolve(*name).to_owned();
    let arg = &src[node.span.start.to_usize()..node.span.end.to_usize()];
    // WHICH refusal this is comes off the parameter's DECLARED ascription, never
    // off the argument or the position: a `data`-ascribed slot admits that sum's
    // nullary variants (E0757), any other value slot admits a number (E0742).
    // Two disjoint admissible sets, two codes, one fact each (Law 2).
    diagnostics.push(match closed_tag_slot(param_decl, scope, interner) {
        Some((tag, variants)) => e0757(&param_name, head, &tag, &variants, arg, node.span),
        None => e0742(&param_name, head, arg, node.span),
    });
}

/// The `(tag type name, its nullary variant names)` of a value slot whose
/// declared ascription is a closed `data` sum — `Money<currency: Currency>` →
/// `("Currency", ["USD", "EUR"])`. `None` for every other value slot, which is
/// then a numeric one.
///
/// Reads the SAME `(name, declared type)` pair [`crate::lift::value_slot_tag`]
/// reads before it looks for a variant, so the code that fires and the
/// recogniser that did not match can never disagree about what the slot is.
/// Variants come out in declaration order — the message is deterministic.
fn closed_tag_slot(
    param: &GenericParamDecl,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<(String, Vec<String>)> {
    let (_, decl_ty) = crate::lift::value_param_binding(Some(param), scope, interner);
    let crate::Ty::Nominal { id: parent, .. } = decl_ty else {
        return None;
    };
    let nullary: Vec<ck_hir::Symbol> = interner
        .data_info(parent)?
        .variants
        .iter()
        .filter(|v| v.payload_arity == 0)
        .map(|v| v.name)
        .collect();
    let tag = interner.resolve(interner.type_data(parent).name).to_owned();
    let variants = nullary
        .into_iter()
        .map(|s| interner.resolve(s).to_owned())
        .collect();
    Some((tag, variants))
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
pub(crate) mod tests {
    use super::*;
    use ck_hir::{ItemRef, ModuleData, Symbol, SymbolEntry, TypeData, Visibility};
    use ck_lex::lex;
    use ck_parser::parse;
    use ck_span::{BytePos, FileId, Span};

    fn span() -> Span {
        Span::new(FileId(0), BytePos(0), BytePos(0))
    }

    fn type_data(name: Symbol) -> TypeData {
        TypeData { name, span: span() }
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
        // `Size` is the `u16` leaf a value slot's arithmetic runs at.
        let size_id = interner.alloc_type(type_data(size_sym));
        interner.register_leaf(size_id, size_sym, ck_hir::LeafRepr::unsigned_word(16));
        let mut scope = ModuleScope::new(module);
        let name_sym = interner.intern("Name");
        let name_id = interner.alloc_type(type_data(name_sym));
        interner.register_type_params(
            name_id,
            vec![GenericParamDecl {
                name: size_param,
                kind: ParamKind::Value { ty: size_sym },
            }],
        );
        scope.insert(type_entry(name_sym, name_id)).unwrap();
        let pair_sym = interner.intern("Pair");
        let pair_id = interner.alloc_type(type_data(pair_sym));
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
        // `newtype Pair2<size: Size, T>` — the VALUE slot first. The order is the
        // whole point: it is the shape that catches a cursor which fails to
        // advance, because a dropped first argument re-reads the second against
        // slot 0 and blames a type argument for the value parameter.
        let value_first_sym = interner.intern("Pair2");
        let value_first_id = interner.alloc_type(type_data(value_first_sym));
        interner.register_type_params(
            value_first_id,
            vec![
                GenericParamDecl {
                    name: size_param,
                    kind: ParamKind::Value { ty: size_sym },
                },
                GenericParamDecl {
                    name: t_sym,
                    kind: ParamKind::Type,
                },
            ],
        );
        scope
            .insert(type_entry(value_first_sym, value_first_id))
            .unwrap();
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

    pub(crate) fn diagnostics_for(src: &str) -> Vec<Diagnostic> {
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
        // `n` names nothing here; the parameter is `m` (an earlier `Size`
        // parameter would bound the slot, `param_scope`'s tests).
        let diags = diagnostics_for("mod M\nfn f(m: Size, s: Name<n>) -> Unit { }\n");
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
    fn concrete_tag_in_a_value_slot_is_accepted() {
        // `Money<USD>` / `Money<EUR>` — a nullary variant of the parameter's
        // declared `data Currency` type is a CONCRETE TAG (debt #32), legal in a
        // value slot; the qualified `Money<Currency::USD>` spelling too.
        let usd = diagnostics_for("mod M\nfn f(m: Money<USD>) -> Unit { }\n");
        assert!(usd.is_empty(), "a concrete tag is legal: {usd:?}");
        let eur = diagnostics_for("mod M\nfn f(m: Money<EUR>) -> Unit { }\n");
        assert!(eur.is_empty(), "a concrete tag is legal: {eur:?}");
        let qualified = diagnostics_for("mod M\nfn f(m: Money<Currency::USD>) -> Unit { }\n");
        assert!(
            qualified.is_empty(),
            "a qualified tag is legal: {qualified:?}"
        );
    }

    /// A TAG slot's refusal is **E0757**, not E0742, and the two are chosen by
    /// the DECLARED ascription — `Money<currency: Currency>` admits variants,
    /// `Name<size: Size>` admits numbers, and neither message would be true of
    /// the other's slot (Law 2: no diagnostic carrying two facts).
    #[test]
    fn a_tag_slot_refuses_with_its_own_code() {
        let bad = diagnostics_for("mod M\nfn f(m: Money<ZZZ>) -> Unit { }\n");
        assert_eq!(bad.len(), 1, "one diagnostic per slot: {bad:?}");
        assert_eq!(bad[0].code, "E0757");
        // The closed set is named in full — it IS the answer, not a hint — and
        // the number wording E0742 carries never appears here.
        assert!(
            bad[0].message.contains("`Currency`"),
            "{:?}",
            bad[0].message
        );
        assert!(bad[0].message.contains("`USD`"), "{:?}", bad[0].message);
        assert!(!bad[0].message.contains("number"), "{:?}", bad[0].message);
        // A free binder in a tag slot is the same refusal: it is not a variant,
        // and nothing binds it. It is NOT "a size binder", which is exactly the
        // wrong fact the single-code spelling used to tell here.
        let binder = diagnostics_for("mod M\nfn f(m: Money<n>) -> Unit { }\n");
        assert_eq!(binder.len(), 1, "one diagnostic per slot: {binder:?}");
        assert_eq!(binder[0].code, "E0757");
        // The numeric slot keeps E0742, unchanged.
        let size = diagnostics_for("mod M\nfn f(s: Name<n>) -> Unit { }\n");
        assert_eq!(size.len(), 1, "one diagnostic per slot: {size:?}");
        assert_eq!(size[0].code, "E0742");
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
    fn a_folded_value_expression_in_a_value_slot_is_not_e0742() {
        // Arithmetic is the third spelling of a number the compiler has, and it
        // folds through the SAME frame a `const` initializer does — literals,
        // other consts, parentheses, `+ - * / %` with checked arithmetic.
        for src in [
            "mod M\nfn f(s: Name<2 * 3>) -> Unit { }\n",
            "mod M\nfn f(s: Name<SIZE + 1>) -> Unit { }\n",
            "mod M\nfn f(s: Name<(SIZE - 1) * 2>) -> Unit { }\n",
            "mod M\nfn f(p: Pair<Int, SIZE + SIZE>) -> Unit { }\n",
        ] {
            let diags = diagnostics_for(src);
            assert!(diags.is_empty(), "`{src}` is a number: {diags:?}");
        }
    }

    #[test]
    fn an_unfoldable_value_expression_still_fires_e0742() {
        // `WOBBLY` has no value behind it, so arithmetic over it has none
        // either; and division by zero is checked, so it does not settle. A size
        // the compiler cannot compute is a refusal, never a guess — the same
        // gate the bare unfoldable `const` gets.
        for src in [
            "mod M\nfn f(s: Name<WOBBLY + 1>) -> Unit { }\n",
            "mod M\nfn f(s: Name<1 / 0>) -> Unit { }\n",
            "mod M\nfn f(s: Name<n * 2>) -> Unit { }\n",
        ] {
            let diags = diagnostics_for(src);
            assert_eq!(diags.len(), 1, "one offending slot for `{src}`: {diags:?}");
            assert_eq!(diags[0].code, "E0742");
        }
    }

    #[test]
    fn a_value_expression_argument_does_not_shift_the_slots_beside_it() {
        // The lead defect: `Pair2<1 + 1, Int>` is CORRECT — `1 + 1` fills the
        // value parameter `size` and `Int` fills the type parameter `T`. The
        // value expression used to advance no cursor, so `Int` was re-read
        // against slot 0 and drew `size`'s E0742. Correct code, wrong span,
        // wrong parameter.
        let clean = diagnostics_for("mod M\nfn f(s: Pair2<1 + 1, Int>) -> Unit { }\n");
        assert!(clean.is_empty(), "correct code must not fire: {clean:?}");
        // And when the value slot genuinely does not fold, the blame lands on
        // the expression itself — never on its innocent neighbour.
        let bad = diagnostics_for("mod M\nfn f(s: Pair2<WOBBLY + 1, Int>) -> Unit { }\n");
        assert_eq!(bad.len(), 1, "the value slot only: {bad:?}");
        assert_eq!(bad[0].code, "E0742");
        assert!(
            bad[0].message.contains("`WOBBLY + 1`"),
            "the argument blamed must be the expression: {}",
            bad[0].message
        );
        assert!(
            bad[0].message.contains("`size`"),
            "and the parameter must be the one it fills: {}",
            bad[0].message
        );
    }

    #[test]
    fn a_fn_size_binder_is_not_also_free_at_its_uses() {
        // `fn f<n: Size>(s: Name<n>)` — the binder list is the SAME production
        // every type declaration uses, and the `: Size` ascription is what makes
        // `n` a value binder. A fn binds no size, so the binder is E0768 where
        // it is declared (`param_bound`); this walk still reads it as bound, so
        // one cause draws one diagnostic, not an E0742 at every use as well.
        let clean = diagnostics_for("mod M\nfn f<n: Size>(s: Name<n>) -> Name<n> { s }\n");
        assert!(clean.is_empty(), "a declared binder is bound: {clean:?}");
        // Arithmetic over a declared binder is bound for the same reason each of
        // its names is.
        let arith = diagnostics_for("mod M\nfn f<n: Size>(s: Name<n + 1>) -> Unit { }\n");
        assert!(arith.is_empty(), "bound arithmetic: {arith:?}");
        // Mixed with a settled const, likewise.
        let mixed = diagnostics_for("mod M\nfn f<n: Size>(s: Name<SIZE + n>) -> Unit { }\n");
        assert!(mixed.is_empty(), "a const plus a binder: {mixed:?}");
    }

    #[test]
    fn a_type_binder_in_a_value_slot_is_still_e0742() {
        // `<T>` binds a TYPE. A type is not a number, so `Name<T>` is the same
        // refusal a free `n` draws — the rule reads the binder's KIND, never its
        // spelling or its position.
        let diags = diagnostics_for("mod M\nfn f<T>(s: Name<T>) -> Unit { }\n");
        assert_eq!(diags.len(), 1, "one offending slot: {diags:?}");
        assert_eq!(diags[0].code, "E0742");
    }

    #[test]
    fn a_binder_does_not_escape_the_declaration_that_bound_it() {
        // `n` is bound inside `g` and free in `f`. A binder scope is lexical; a
        // walk that pooled binders module-wide would silence the real defect.
        let diags = diagnostics_for(
            "mod M\nfn g<n: Size>(s: Name<n>) -> Unit { }\nfn f(s: Name<n>) -> Unit { }\n",
        );
        assert_eq!(diags.len(), 1, "only the free one: {diags:?}");
        assert_eq!(diags[0].code, "E0742");
    }

    #[test]
    fn an_impl_head_binds_the_size_its_methods_spell() {
        // The rule that used to be a POSITION carve-out. `impl Show<Name<n>>`
        // binds `n` by appearance in `Name`'s value slot; the head and the method
        // signature inside it are then legal for the SAME reason, rather than the
        // head being skipped and the signature refused.
        let clean =
            diagnostics_for("mod M\nimpl Show<Name<n>> {\n  fn f(s: Name<n>) -> Unit { }\n}\n");
        assert!(clean.is_empty(), "the head binds `n`: {clean:?}");
        // And the binder does not leak past the block that introduced it.
        let leaked = diagnostics_for(
            "mod M\nimpl Show<Name<n>> {\n  fn f(s: Name<n>) -> Unit { }\n}\n\
             fn g(s: Name<n>) -> Unit { }\n",
        );
        assert_eq!(leaked.len(), 1, "only the module-level one: {leaked:?}");
        assert_eq!(leaked[0].code, "E0742");
    }

    #[test]
    fn a_stdlib_head_no_longer_escapes_the_check_entirely() {
        // The head resolves as the LIFT resolves it. While this walk used a bare
        // `scope.lookup`, a head the module did not itself declare missed and the
        // whole slot check was skipped — a size the compiler could not compute,
        // absorbed silently into an unbounded field. `Name` is in scope here, so
        // the case is pinned by its unfoldable sibling instead: an argument with
        // no number behind it must reach the diagnostic, never the absorption.
        let diags = diagnostics_for("mod M\nrecord Holder { bytes: Name<WOBBLY> }\n");
        assert_eq!(diags.len(), 1, "the field's slot refuses: {diags:?}");
        assert_eq!(diags[0].code, "E0742");
    }

    #[test]
    fn unparameterized_heads_are_ignored() {
        // `Unknown<9>` resolves to nothing in scope — other checks' concern.
        let diags = diagnostics_for("mod M\nfn f(x: Unknown<9>) -> Unit { }\n");
        assert!(diags.is_empty(), "unexpected: {diags:?}");
    }
}
