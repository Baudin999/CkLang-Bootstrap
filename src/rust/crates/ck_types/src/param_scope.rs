//! The **parameter scope** of [`crate::param_args`]'s value-slot walk
//! (`docs/05-control.md`, "A type may name an earlier parameter" and "A bound
//! may be an argument").
//!
//! A parameter binds its name for what comes after it: the parameters after
//! it, the return type and the body. So a declaration with a `ParamList`
//! walks its children in order, and each parameter's type sees only the
//! parameters before it. A value slot may then be filled by:
//!
//! - a lone name, an earlier parameter whose type IS the slot's declared type
//!   (`bytes: Size` fills `List<byte, bytes>`, because `List`'s slot is
//!   `size: Size`);
//! - a projection `a.size`, an earlier parameter whose type declares that
//!   value parameter.
//!
//! A later parameter, or the parameter being declared, is **E0766**. In the
//! body a `Size` parameter is a constant only when the signature bounds a
//! type by it, because only then is the `fn` stamped per value; otherwise it
//! is a run-time value and **E0767**. Everything else falls through to the
//! ordinary E0742 rule.

use ck_diag::Diagnostic;
use ck_hir::{GenericParamDecl, Interner, ModuleScope, ParamKind, Symbol};
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxKind, SyntaxNode, TypeRef};

use crate::Ty;
use crate::lift::GenericParam;

/// One parameter of the enclosing declaration, as the walk reads it.
#[derive(Clone, Copy)]
pub(crate) struct SigParam<'a> {
    name: Symbol,
    span: Span,
    ty: Option<TypeRef<'a>>,
}

/// The parameters in scope at one point of the walk.
#[derive(Clone, Copy, Default)]
pub(crate) struct ParamScope<'s, 'a> {
    /// Every parameter of the enclosing declaration, in order.
    all: &'s [SigParam<'a>],
    /// How many of them are in scope here.
    visible: usize,
    /// Whether this point is in the body, where only a `Size` parameter the
    /// signature bounds a type by is a constant.
    in_body: bool,
    /// The parameters the signature bounds a type by, read as themselves.
    named: &'s [Symbol],
    /// Inside an `impl` or a `trait`: a method's parameters bind nothing
    /// here. The method-call path neither substitutes a parameter's bound
    /// nor stamps per call, so a method signature that read one would check
    /// and then stop in codegen; it keeps the E0742 refusal instead.
    in_methods: bool,
}

/// What the scope says about one value-slot argument.
pub(crate) enum SlotReading {
    /// The argument names no parameter; the ordinary rule decides.
    NotAParam,
    /// A legal bound read off a parameter.
    Bound,
    /// A refusal.
    Refused(Diagnostic),
}

/// The children of `node` that make up its `ParamList`, if it has one.
pub(crate) fn param_list(node: &SyntaxNode) -> Option<&SyntaxNode> {
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Node(n) if n.kind == SyntaxKind::ParamList => Some(n.as_ref()),
        _ => None,
    })
}

/// Every `Param` of `list`, in order.
pub(crate) fn sig_params<'a>(
    list: &'a SyntaxNode,
    src: &str,
    interner: &mut Interner,
) -> Vec<SigParam<'a>> {
    list.children
        .iter()
        .filter_map(|c| match c {
            SyntaxChild::Node(n) if n.kind == SyntaxKind::Param => Some(n.as_ref()),
            _ => None,
        })
        .filter_map(|p| {
            let tok = p.children.iter().find_map(|c| match c {
                SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => Some(t),
                _ => None,
            })?;
            let ty = p.children.iter().find_map(|c| match c {
                SyntaxChild::Node(n) => TypeRef::from_node(n.as_ref()),
                SyntaxChild::Token(_) => None,
            });
            let text = &src[tok.span.start.to_usize()..tok.span.end.to_usize()];
            Some(SigParam {
                name: interner.intern(text),
                span: tok.span,
                ty,
            })
        })
        .collect()
}

/// The `Size`-shaped parameters a signature bounds a type by: every lone-name
/// bound its lifted parameter and return types carry.
pub(crate) fn named_params(
    params: &[SigParam<'_>],
    ret: Option<TypeRef<'_>>,
    cx: (&[GenericParam], &str, &ModuleScope),
    interner: &mut Interner,
) -> Vec<Symbol> {
    let (binders, src, scope) = cx;
    let mut bounds = Vec::new();
    for i in 0..=params.len() {
        let here = [binders, &param_binders(&params[..i])].concat();
        let ty = match params.get(i) {
            Some(p) => {
                p.ty.map(|t| crate::lift::lift_required_type_ref(t, src, scope, interner, &here))
            }
            None => {
                ret.map(|t| crate::lift::lift_required_type_ref(t, src, scope, interner, &here))
            }
        };
        if let Some(ty) = ty {
            crate::param_bound::collect_param_bounds(&ty, &mut bounds);
        }
    }
    bounds
        .into_iter()
        .filter(|b| b.field.is_none())
        .map(|b| b.name)
        .collect()
}

/// The lift's binders for `params`, positions `0..params.len()`.
fn param_binders(params: &[SigParam<'_>]) -> Vec<GenericParam> {
    params
        .iter()
        .enumerate()
        .map(|(i, p)| GenericParam::param(p.name, i, p.span))
        .collect()
}

impl<'s, 'a> ParamScope<'s, 'a> {
    /// The scope inside a declaration whose parameters are `all`, with the
    /// first `visible` in scope.
    pub(crate) const fn new(
        all: &'s [SigParam<'a>],
        visible: usize,
        in_body: bool,
        named: &'s [Symbol],
    ) -> Self {
        Self {
            all,
            visible,
            in_body,
            named,
            in_methods: false,
        }
    }

    /// This scope, entering `node`: inside an `impl` or `trait` block no
    /// method's parameters bind ([`Self::binds_params`]).
    pub(crate) fn entering(self, node: &SyntaxNode) -> Self {
        Self {
            in_methods: self.in_methods
                || matches!(node.kind, SyntaxKind::ImplDecl | SyntaxKind::TraitDecl),
            ..self
        }
    }

    /// Whether a declaration's parameters bind their names here.
    pub(crate) const fn binds_params(&self) -> bool {
        !self.in_methods
    }

    /// Read one value-slot argument `node` against the slot `param` of `head`.
    pub(crate) fn read_slot(
        &self,
        node: &SyntaxNode,
        param: &GenericParamDecl,
        cx: (&[GenericParam], &str, &ModuleScope),
        interner: &mut Interner,
    ) -> SlotReading {
        let (binders, src, scope) = cx;
        let (head_span, field) = match ck_syntax::value_slot_projection(node) {
            Some((p, f)) => (
                p,
                Some(interner.intern(&src[f.start.to_usize()..f.end.to_usize()])),
            ),
            None => match lone_name_span(node) {
                Some(span) => (span, None),
                None => return SlotReading::NotAParam,
            },
        };
        let name = interner.intern(&src[head_span.start.to_usize()..head_span.end.to_usize()]);
        let Some(index) = self.all.iter().rposition(|p| p.name == name) else {
            return SlotReading::NotAParam;
        };
        let target = self.all[index];
        if index >= self.visible {
            let text = interner.resolve(name).to_owned();
            return SlotReading::Refused(crate::diag::e0766(&text, head_span, target.span));
        }
        let here = [binders, &param_binders(&self.all[..index])].concat();
        let Some(ty) = target
            .ty
            .map(|t| crate::lift::lift_required_type_ref(t, src, scope, interner, &here))
        else {
            return SlotReading::Bound;
        };
        let fits = if let Some(field) = field {
            declares_value_param(&ty, field, interner)
        } else {
            let (_, declared) = crate::lift::value_param_binding(Some(param), scope, interner);
            ty == declared
        };
        if !fits {
            return SlotReading::NotAParam;
        }
        if field.is_none() && self.in_body && !self.named.contains(&name) {
            let text = interner.resolve(name).to_owned();
            return SlotReading::Refused(crate::diag::e0767_in_body(&text, head_span, target.span));
        }
        SlotReading::Bound
    }
}

/// Whether `ty`'s head declares a value parameter named `field`, filled or
/// left off (`List<Int>`, `List<Int, 4>` and `List<Int, bytes>` all declare
/// `size`).
fn declares_value_param(ty: &Ty, field: Symbol, interner: &Interner) -> bool {
    let Ty::Nominal { id, .. } = ty else {
        return false;
    };
    interner
        .generic_params(*id)
        .iter()
        .any(|p| p.name == field && matches!(p.kind, ParamKind::Value { .. }))
}

/// The span of the one name a value slot spells as a bare `TypeExpr`.
fn lone_name_span(node: &SyntaxNode) -> Option<Span> {
    if node.kind != SyntaxKind::TypeExpr {
        return None;
    }
    if node
        .children
        .iter()
        .any(|c| matches!(c, SyntaxChild::Node(n) if n.kind == SyntaxKind::GenericArgs))
    {
        return None;
    }
    let path = node.children.iter().find_map(|c| match c {
        SyntaxChild::Node(n) if n.kind == SyntaxKind::TypePath => Some(n.as_ref()),
        _ => None,
    })?;
    let mut idents = path.children.iter().filter_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => Some(t.span),
        _ => None,
    });
    let first = idents.next()?;
    idents.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests {
    use crate::param_args::tests::diagnostics_for;

    fn codes(src: &str) -> Vec<&'static str> {
        diagnostics_for(src).iter().map(|d| d.code).collect()
    }

    #[test]
    fn an_earlier_parameter_bounds_a_later_type_and_the_return() {
        let src = "mod M\nfn f(n: Size, s: Name<n>) -> Name<n> { s }\n";
        assert!(codes(src).is_empty(), "{:?}", diagnostics_for(src));
        let src = "mod M\nfn f(a: Name<5>, b: Name<a.size>) -> Name<a.size> { b }\n";
        assert!(codes(src).is_empty(), "{:?}", diagnostics_for(src));
    }

    #[test]
    fn a_later_parameter_or_the_parameter_itself_is_e0766() {
        assert_eq!(
            codes("mod M\nfn f(s: Name<n>, n: Size) -> Unit { }\n"),
            ["E0766"]
        );
        assert_eq!(
            codes("mod M\nfn f(b: Name<a.size>, a: Name<5>) -> Unit { }\n"),
            ["E0766"]
        );
        assert_eq!(
            codes("mod M\nfn f(a: Name<a.size>) -> Unit { }\n"),
            ["E0766"]
        );
    }

    /// A method's parameters bind nothing: the method-call path does not
    /// stamp per call, so the signature keeps the E0742 it always had.
    #[test]
    fn a_methods_parameter_bounds_nothing() {
        let src = "mod M\nimpl Show<Name<5>> {\n  fn f(n: Size, s: Name<n>) -> Unit { }\n}\n";
        assert_eq!(codes(src), ["E0742"]);
    }

    #[test]
    fn a_size_parameter_the_signature_bounds_nothing_by_is_run_time_in_the_body() {
        let src = "mod M\nfn f(n: Size, s: Name<4>) -> Unit { let t: Name<n> = s; }\n";
        assert_eq!(codes(src), ["E0767"]);
        let src = "mod M\nfn f(n: Size, s: Name<n>) -> Unit { let t: Name<n> = s; }\n";
        assert!(codes(src).is_empty(), "{:?}", diagnostics_for(src));
    }
}
