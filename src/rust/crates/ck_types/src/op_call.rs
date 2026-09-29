//! A call to an **effect operation**: `File::read(path, n)`.
//!
//! A caller names the effect, never the provider (`docs/10-effects.md`), so the
//! call is typed by the operation's declared signature
//! ([`crate::SignatureTable::op_signature`]) and by nothing a provider says.
//! Where the signature bounds a type by a parameter (`bytes: Size` in
//! `-> List<byte, bytes>`), the call supplies the bound exactly as a direct
//! call to a template `fn` does ([`Walker::supply_param_bounds`]), so the
//! result a `let` binds carries the number.
//!
//! The arguments are synthesized, not checked against the parameters. An
//! operation's arguments were never checked, and checking them is a separate
//! change: a bare string literal passed to `Assert::check`'s `String<64>` is
//! `String<N>`, and every such call in the corpus would become `E0702`.
//!
//! A generic operation's return type is kept only when it mentions none of the
//! operation's own type variables: the call does not instantiate them, and a
//! `Var` escaping into a `let` would type the binding by a name nothing binds.

use ck_hir::{ExprId, OpId};

use crate::Ty;
use crate::check::Walker;

impl Walker<'_> {
    /// Type `callee(args)` where `callee` resolves to the operation `op`.
    pub(crate) fn synth_op_call(&mut self, callee: ExprId, op: OpId, args: &[ExprId]) -> Ty {
        let callee_ty = self.synth(callee);
        let Some(sig) = self.signatures.op_signature(op).cloned() else {
            for arg in args {
                self.synth(*arg);
            }
            return Ty::Unknown;
        };
        let ret = if sig.params.len() == args.len() && !sig.named_bounds().is_empty() {
            let secondary = self.callee_secondary_span(callee);
            let (_, _, ret) =
                self.supply_param_bounds(callee, args, (&sig.params, &sig.ret), secondary);
            ret
        } else {
            for arg in args {
                self.synth(*arg);
            }
            sig.ret.clone()
        };
        if matches!(callee_ty, Ty::Unknown) || mentions_a_var(&ret) {
            return Ty::Unknown;
        }
        ret
    }
}

/// Whether `ty` mentions a type variable anywhere.
fn mentions_a_var(ty: &Ty) -> bool {
    match ty {
        Ty::Var(_) => true,
        Ty::Nominal { args: members, .. } | Ty::Union(members) | Ty::Tuple(members) => {
            members.iter().any(mentions_a_var)
        }
        Ty::NamedTuple(components) => components.iter().any(|(_, c)| mentions_a_var(c)),
        Ty::Fn { params, ret } => params.iter().any(mentions_a_var) || mentions_a_var(ret),
        Ty::Value { .. } | Ty::Nothing | Ty::Unit | Ty::Existential(_) | Ty::Unknown => false,
    }
}
