//! The §2a expansion of an actor's fn-shaped MEMBERS — `fn spawn` and the
//! helpers — split out of [`super`] for the R3 file-LoC cap, which that file
//! sat exactly at when the provider call surface needed room.
//!
//! Nothing here is new: [`emit_spawn_impl`] and [`emit_helper_trait`] moved
//! verbatim, along with the two receiver-joining helpers they share with the
//! `receive` slots and `ck_despawn`. What IS new is that each site now writes
//! its receiver binder as its own marked token ([`receiver_param`]) instead of
//! interpolating it into a format string — see that fn for why.

use std::fmt::Write as _;

use ck_diag::Diagnostic;
use ck_syntax::SyntaxNode;

use super::{FnParts, Marks, TouchCx};

/// Write one generated fn's RECEIVER parameter (`c: Foo`) — the `c` an
/// author's own code reads its state through, in every body the §2a rewrite
/// produces (`spawn`, each `receive`, each `Ops` method, `despawn`).
///
/// It carried a span MARK until owner ruling #47: the caller's receiver was
/// what a stateful provider operation reached the Supervisor through, so the
/// lowering had to know which local it was. The Supervisor is placed now, the
/// forwarder takes no caller context, and the mark channel died with its one
/// consumer — the parameter is just a parameter again.
pub(super) fn receiver_param(out: &mut String, _marks: &mut Marks, ty: &str) {
    let _ = write!(out, "c: {ty}");
}

/// The user spawn → `impl ActorSpawn<Foo>` (an empty one is generated for a
/// spawn-less actor so `Actor::start`'s `ActorSpawn::spawn(c)` resolves).
pub(super) fn emit_spawn_impl(
    name: &str,
    spawn: Option<(&FnParts<'_>, String)>,
    out: &mut String,
    marks: &mut Marks,
) {
    let _ = writeln!(out, "impl ActorSpawn<{name}> {{");
    match spawn {
        Some((parts, body)) => {
            out.push_str("  fn ");
            marks.authored_fn(out, "spawn");
            out.push('(');
            receiver_param(out, marks, name);
            let rest = parts.params_text.trim();
            if !rest.is_empty() {
                let _ = write!(out, ", {rest}");
            }
            let _ = write!(out, ") {} ", parts.tail_text);
            out.push_str(&body);
            out.push('\n');
        }
        None => {
            let _ = writeln!(out, "  fn spawn(c: {name}) -> Unit {{}}");
        }
    }
    out.push_str("}\n\n");
}

/// Helpers → the per-actor `FooOps` trait + its sole impl (§2a: CkLang has no
/// overloads and no inherent impls, so a per-actor trait is how a type gets
/// its own functions; the strict orphan rule makes it sole). The receiver
/// rides LAST — the machine-enforced trailing-`T` law (E0730, data-last
/// receiver binding): a sole-`T`-input trait method must carry its subject as
/// the final parameter. (§2a's prose spells the receiver first; the landed
/// trait law is data-last, and the desugar follows the law the compiler
/// enforces.)
///
/// **A helper that takes no receiver is not a method — it is a fn.** The
/// receiver analysis (`takes_c`) says exactly which is which: a helper reaches
/// the actor or it does not. One that does not has no `T` anywhere in its
/// signature, so the trait row it used to land in was *unselectable* — coherence
/// had nothing to key on, the call never settled, and lowering emitted
/// `Unsupported` for it, which codegen then refused (`unsupported Floor IR
/// form`, from clean-checking source). Giving it a receiver it never reads would
/// have hidden that by making every helper touch the actor, which is the wrong
/// direction: the same analysis is the purity tier test. So it is emitted as
/// what it is — a plain module-level `fn`, called by its bare name, exactly as
/// the author wrote it (`CLAUDE.md` · the actor model: "inside the actor,
/// functions are just functions").
///
/// A helper that DOES take the receiver is also the provider-operation case:
/// [`super::forward`] emits a forwarder for it when the actor carries a
/// `provides` clause, which is what makes it reachable as `E::op(…)`.
pub(super) fn emit_helper_trait(
    src: &str,
    name: &str,
    helpers: &[(FnParts<'_>, &SyntaxNode)],
    cx: &TouchCx,
    out: &mut String,
    diags: &mut Vec<Diagnostic>,
    marks: &mut Marks,
) {
    let (methods, frees): (Vec<_>, Vec<_>) = helpers
        .iter()
        .partition(|(parts, _)| cx.takes_c(&parts.name));
    for (parts, _) in &frees {
        let body = cx.rewrite_body(
            src,
            parts.body,
            &parts.param_names,
            None,
            diags,
            &mut marks.send_sites,
        );
        out.push_str("fn ");
        marks.authored_fn(out, &parts.name);
        let _ = write!(
            out,
            "({params}) {tail} ",
            params = parts.params_text.trim(),
            tail = parts.tail_text
        );
        out.push_str(&body);
        out.push_str("\n\n");
    }
    if methods.is_empty() {
        return;
    }
    let _ = writeln!(out, "trait {name}Ops<T> {{");
    for (parts, _) in &methods {
        let params = join_trailing_receiver("c: T", parts.params_text);
        let _ = writeln!(out, "  fn {}({params}) {}", parts.name, parts.ret_text);
    }
    let _ = writeln!(out, "}}\n\nimpl {name}Ops<{name}> {{");
    for (parts, _) in &methods {
        let body = cx.rewrite_body(
            src,
            parts.body,
            &parts.param_names,
            None,
            diags,
            &mut marks.send_sites,
        );
        out.push_str("  fn ");
        marks.authored_fn(out, &parts.name);
        out.push('(');
        let rest = parts.params_text.trim();
        if !rest.is_empty() {
            let _ = write!(out, "{rest}, ");
        }
        receiver_param(out, marks, name);
        let _ = write!(out, ") {} ", parts.tail_text);
        out.push_str(&body);
        out.push('\n');
    }
    out.push_str("}\n\n");
}

/// Each `receive<M>` slot → `impl Receive<Foo, M>` (§2a: one impl per message
/// type, selected by the EXISTING coherence law). The receiver rides FIRST here
/// — that is `Actor.ck`'s own `receive(c: T, m: M)` shape, legal under E0730 by
/// the two-input exemption — and it carries a mark, because a `receive` body is
/// the author's own code and may call a stateful provider operation.
pub(super) fn emit_receive_impls(
    src: &str,
    name: &str,
    receives: &[super::ReceiveParts<'_>],
    cx: &TouchCx,
    out: &mut String,
    diags: &mut Vec<Diagnostic>,
    marks: &mut Marks,
) {
    for r in receives {
        let body = cx.rewrite_body(
            src,
            r.body,
            &[],
            r.binder_name.as_deref(),
            diags,
            &mut marks.send_sites,
        );
        let _ = write!(
            out,
            "impl Receive<{name}, {msg}> {{\n  fn ",
            msg = r.msg_text
        );
        marks.authored_fn(out, "receive");
        out.push('(');
        receiver_param(out, marks, name);
        let _ = write!(
            out,
            ", {binder}) {tail} ",
            binder = r.binder_text,
            tail = r.tail_text,
        );
        out.push_str(&body);
        out.push_str("\n}\n\n");
    }
}

/// Join the injected receiver with the declared parameter text, receiver
/// LAST — the trailing-`T` law (E0730) a sole-`T`-input per-actor Ops method
/// must satisfy.
pub(super) fn join_trailing_receiver(receiver: &str, params: &str) -> String {
    let params = params.trim();
    if params.is_empty() {
        receiver.to_owned()
    } else {
        format!("{params}, {receiver}")
    }
}
