//! The §2a **receiver-first analysis + body rewrite** — the half of the actor
//! desugar (`super`) that decides which fns take the receiver `c` and rewrites
//! each body's bare binding / `stop()` / helper-call references through it.
//! Split from `desugar.rs` for the R3 file-LoC cap.

use super::{
    Binding, FnParts, ReceiveParts, bare_path_ident, child_node_of, child_nodes, child_token_span,
    node_text, path_head_ident, pattern_binders,
};
use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxNode};
use std::collections::{HashMap, HashSet};

// ---------------------------------------------------------------------------
// Receiver analysis + body rewriting (§2a receiver-first)
// ---------------------------------------------------------------------------

/// The per-actor rewrite context: which names are bindings, which are helpers,
/// and which helpers take the receiver (`c: T`) — a fn takes `c` iff it
/// transitively touches a binding or an ambient binder (`stop`); `spawn` and
/// every `receive` always do (§2a).
pub(super) struct TouchCx {
    actor: String,
    bindings: HashSet<String>,
    /// helper name → takes `c`.
    helpers: HashMap<String, bool>,
}

impl TouchCx {
    pub(super) fn analyze(
        src: &str,
        actor: &str,
        bindings: &[Binding],
        helpers: &[(FnParts<'_>, &SyntaxNode)],
        _spawn: Option<&FnParts<'_>>,
        _receives: &[ReceiveParts<'_>],
    ) -> Self {
        let binding_names: HashSet<String> = bindings.iter().map(|b| b.name.clone()).collect();
        let helper_names: HashSet<String> = helpers.iter().map(|(p, _)| p.name.clone()).collect();
        // Per-helper direct facts: touches a binding / `stop`, and which
        // sibling helpers it calls — then the transitive fixpoint.
        let mut direct: HashMap<String, bool> = HashMap::new();
        let mut calls: HashMap<String, HashSet<String>> = HashMap::new();
        for (parts, node) in helpers {
            let mut probe = TouchProbe {
                src,
                bindings: &binding_names,
                helper_names: &helper_names,
                touches: false,
                called: HashSet::new(),
            };
            if let Some(body) = child_node_of(node, SyntaxKind::Block) {
                probe.walk(body);
            }
            direct.insert(parts.name.clone(), probe.touches);
            calls.insert(parts.name.clone(), probe.called);
        }
        let mut takes: HashMap<String, bool> = direct.clone();
        loop {
            let mut changed = false;
            for (name, called) in &calls {
                if !takes[name]
                    && called
                        .iter()
                        .any(|h| takes.get(h).copied().unwrap_or(false))
                {
                    takes.insert(name.clone(), true);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        Self {
            actor: actor.to_owned(),
            bindings: binding_names,
            helpers: takes,
        }
    }

    pub(super) fn takes_c(&self, helper: &str) -> bool {
        self.helpers.get(helper).copied().unwrap_or(false)
    }

    /// Rewrite one body block to its §2a receiver-first form and return its
    /// text: bare binding → `c.x`, `stop()` → `Actor::stop(c)`, helper call →
    /// `FooOps::h(c, …)` / `FooOps::h(…)`, and — the routing slice (§4) —
    /// `h.send(Mod::Msg { … })` → `Mod::ck_send_Msg(0::usize, h.id)` (the
    /// registry route; the placeholder arg is cell-seated). `params_text` +
    /// `extra_binder` seed the shadow scope (a param shadows a binding of the
    /// same name, exactly as the lexical rule reads). Returns the text plus
    /// the cell-marked call ranges, relative to the text's start.
    pub(super) fn rewrite_body(
        &self,
        src: &str,
        body: Option<&SyntaxNode>,
        params_text: &str,
        extra_binder: Option<&str>,
        diags: &mut Vec<Diagnostic>,
    ) -> (String, Vec<(usize, usize)>) {
        let Some(body) = body else {
            return ("{}".to_owned(), Vec::new());
        };
        let mut top = HashSet::new();
        for p in params_text.split(',') {
            if let Some(name) = p.split(':').next().map(str::trim)
                && !name.is_empty()
            {
                top.insert(name.to_owned());
            }
        }
        if let Some(b) = extra_binder {
            top.insert(b.to_owned());
        }
        let mut rw = Rewriter {
            src,
            cx: self,
            scopes: vec![top],
            edits: Vec::new(),
            diags,
        };
        rw.walk(body);
        let mut edits = rw.edits;
        edits.sort_by_key(|e| e.start);
        let base = body.span.start.to_usize();
        let end = body.span.end.to_usize();
        let mut text = String::with_capacity(end - base + 64);
        let mut cells = Vec::new();
        let mut cursor = base;
        for e in edits {
            if e.start < cursor {
                continue; // overlapping edit — first (outermost) wins
            }
            text.push_str(&src[cursor..e.start]);
            if e.cell {
                cells.push((text.len(), text.len() + e.text.len()));
            }
            text.push_str(&e.text);
            cursor = e.end;
        }
        text.push_str(&src[cursor..end]);
        (text, cells)
    }
}

/// One collected byte edit over the original body text: absolute offsets, the
/// replacement, and whether the replacement is a Supervisor-cell call whose
/// final range must be reported to the mark channel.
struct Edit {
    start: usize,
    end: usize,
    text: String,
    cell: bool,
}

impl Edit {
    fn plain(start: usize, end: usize, text: String) -> Self {
        Self {
            start,
            end,
            text,
            cell: false,
        }
    }
}

/// The direct-touch probe over one helper body: does it read a binding or an
/// ambient binder, and which sibling helpers does it call? (Shadowing is not
/// modelled here — a shadowed hit only over-approximates `takes_c`, which is
/// harmless: an unused receiver param is legal.)
struct TouchProbe<'a> {
    src: &'a str,
    bindings: &'a HashSet<String>,
    helper_names: &'a HashSet<String>,
    touches: bool,
    called: HashSet<String>,
}

impl TouchProbe<'_> {
    fn walk(&mut self, node: &SyntaxNode) {
        // A binding read may hide behind a path-shaped postfix coercion
        // (`index::u64`), so the binding/`stop` probe keys on the HEAD segment;
        // a helper CALL is always a bare single-segment callee.
        if let Some((_, head)) = path_head_ident(self.src, node)
            && (self.bindings.contains(head) || head == "stop")
        {
            self.touches = true;
        }
        if let Some(name) = bare_path_ident(self.src, node)
            && self.helper_names.contains(name)
        {
            self.called.insert(name.to_owned());
        }
        for child in child_nodes(node) {
            self.walk(child);
        }
    }
}

/// The scope-tracking body rewriter (see [`TouchCx::rewrite_body`]).
struct Rewriter<'a, 'd> {
    src: &'a str,
    cx: &'a TouchCx,
    scopes: Vec<HashSet<String>>,
    /// Collected byte edits, absolute offsets over the original source.
    edits: Vec<Edit>,
    diags: &'d mut Vec<Diagnostic>,
}

impl Rewriter<'_, '_> {
    fn shadowed(&self, name: &str) -> bool {
        self.scopes.iter().any(|s| s.contains(name))
    }

    fn walk(&mut self, node: &SyntaxNode) {
        match node.kind {
            SyntaxKind::Block => {
                self.scopes.push(HashSet::new());
                for child in &node.children {
                    let SyntaxChild::Node(child) = child else {
                        continue;
                    };
                    if child.kind == SyntaxKind::LetStmt {
                        // Initializer resolves BEFORE the binder enters scope.
                        for grand in child_nodes(child) {
                            self.walk(grand);
                        }
                        let mut binders = HashSet::new();
                        if let Some(p) = child_nodes(child).next() {
                            pattern_binders(self.src, p, &mut binders);
                        }
                        if let Some(scope) = self.scopes.last_mut() {
                            scope.extend(binders);
                        }
                    } else {
                        self.walk(child);
                    }
                }
                self.scopes.pop();
            }
            // A binder-introducing sub-scope: its patterns shadow for the
            // node's whole subtree.
            SyntaxKind::MatchArm
            | SyntaxKind::LambdaExpr
            | SyntaxKind::ForStmt
            | SyntaxKind::TrapStmt => {
                let mut binders = HashSet::new();
                for child in child_nodes(node) {
                    if child.kind != SyntaxKind::Block {
                        pattern_binders(self.src, child, &mut binders);
                    }
                }
                self.scopes.push(binders);
                for child in child_nodes(node) {
                    self.walk(child);
                }
                self.scopes.pop();
            }
            SyntaxKind::CallExpr => {
                if !self.try_rewrite_send(node) {
                    self.walk_call(node);
                }
            }
            SyntaxKind::PathExpr => {
                // The binding rewrite keys on the HEAD segment: a binding read
                // may carry a path-shaped postfix coercion (`index::u64` →
                // `c.index::u64`). A genuinely qualified path (`Mod::item`)
                // only matches when its head collides with a binding name —
                // the lexical rule already makes that a shadowing question.
                if let Some((span, head)) = path_head_ident(self.src, node) {
                    self.rewrite_bare_ref(head, span);
                }
                // A qualified path's segments are tokens; nothing to descend.
            }
            _ => {
                for child in child_nodes(node) {
                    self.walk(child);
                }
            }
        }
    }

    /// The routing-slice send rewrite (§4): `h.send(Mod::Msg { … })` becomes
    /// the registry-route call `Mod::ck_send_Msg(0::usize, h.id)` — the
    /// generated per-(actor, message) enqueue primitive in the TARGET actor's
    /// module, with the placeholder arg 0 cell-seated. Purely structural: the
    /// target module and message come from the literal's own qualified head
    /// (message types live in the receiving actor's module — the corpus
    /// convention `Counter::Inc`). Anything else (a non-literal payload, an
    /// unqualified head) is left for the honest `SendUnsupported` lowering.
    /// The dropped literal is the v0 tag-only envelope: only empty message
    /// records route; a payloaded message fails typecheck at the generated
    /// dispatch literal, never silently.
    fn try_rewrite_send(&mut self, node: &SyntaxNode) -> bool {
        let Some(callee) = child_nodes(node).next() else {
            return false;
        };
        if callee.kind != SyntaxKind::MemberExpr {
            return false;
        }
        let Some(sel) = child_token_span(callee, SyntaxKind::Ident) else {
            return false;
        };
        if &self.src[sel.start.to_usize()..sel.end.to_usize()] != "send" {
            return false;
        }
        let Some(recv) = child_nodes(callee).next() else {
            return false;
        };
        let args: Vec<&SyntaxNode> = child_node_of(node, SyntaxKind::ArgList)
            .map(|a| child_nodes(a).collect())
            .unwrap_or_default();
        let [arg] = args.as_slice() else {
            return false;
        };
        if arg.kind != SyntaxKind::RecordExpr {
            return false;
        }
        let head = node_text(self.src, arg)
            .split('{')
            .next()
            .unwrap_or("")
            .trim()
            .to_owned();
        let segs: Vec<&str> = head.split("::").map(str::trim).collect();
        let [module, msg] = segs.as_slice() else {
            return false;
        };
        if module.is_empty() || msg.is_empty() {
            return false;
        }
        // A bare actor-scope binding as the handle reads through the receiver.
        let mut recv_text = node_text(self.src, recv).trim().to_owned();
        if let Some(n) = bare_path_ident(self.src, recv)
            && !self.shadowed(n)
            && self.cx.bindings.contains(n)
        {
            recv_text = format!("c.{n}");
        }
        self.edits.push(Edit {
            start: node.span.start.to_usize(),
            end: node.span.end.to_usize(),
            text: format!("{module}::ck_send_{msg}(0::usize, {recv_text}.id)"),
            cell: true,
        });
        true
    }

    /// A bare reference in value position: a binding reads through the
    /// receiver (`count` → `c.count`); `sender` has no §2a replacement yet —
    /// refuse honestly rather than invent one (`plan_actor_state.md` §2a).
    fn rewrite_bare_ref(&mut self, name: &str, span: Span) {
        if self.shadowed(name) {
            return;
        }
        if self.cx.bindings.contains(name) {
            self.edits.push(Edit::plain(
                span.start.to_usize(),
                span.end.to_usize(),
                format!("c.{name}"),
            ));
        } else if name == "sender" {
            self.diags.push(Diagnostic::error(
                "E0307",
                "`sender` has no replacement under the §2a desugar yet (plan_actor_state.md §2a)"
                    .to_owned(),
                span,
            ));
        }
    }

    fn walk_call(&mut self, node: &SyntaxNode) {
        let mut children = child_nodes(node);
        let callee = children.next();
        let callee_name = callee.and_then(|c| bare_path_ident(self.src, c));
        let mut handled_callee = false;
        // The argument list is its own `ArgList` node (`( args… )`); the
        // injected receiver lands right after its `LParen`.
        let arg_list = child_node_of(node, SyntaxKind::ArgList);
        if let (Some(callee), Some(name)) = (callee, callee_name)
            && !self.shadowed(name)
        {
            let cs = callee.span.start.to_usize();
            let ce = callee.span.end.to_usize();
            let insert_at = arg_list
                .and_then(|a| child_token_span(a, SyntaxKind::LParen))
                .map_or(ce, |s| s.end.to_usize());
            let has_args = arg_list.is_some_and(|a| child_nodes(a).next().is_some());
            let receiver = |sole: bool| if sole { "c" } else { "c, " }.to_owned();
            if name == "stop" {
                // `stop()` → `Actor::stop(c)` — the ambient binder resolves
                // through the receiver by the ordinary trait law (§2a).
                self.edits
                    .push(Edit::plain(cs, ce, "Actor::stop".to_owned()));
                self.edits
                    .push(Edit::plain(insert_at, insert_at, receiver(!has_args)));
                handled_callee = true;
            } else if let Some(&takes_c) = self.cx.helpers.get(name) {
                // `tally()` → `FooOps::tally(c)` — the actor-local helper
                // dispatches through the per-actor trait (§2a). The receiver
                // rides LAST (the trailing-`T` law, E0730 — see the trait
                // generation above), so it appends before the `RParen`.
                self.edits
                    .push(Edit::plain(cs, ce, format!("{}Ops::{name}", self.cx.actor)));
                if takes_c {
                    let append_at = arg_list
                        .and_then(|a| child_token_span(a, SyntaxKind::RParen))
                        .map_or(insert_at, |s| s.start.to_usize());
                    self.edits.push(Edit::plain(
                        append_at,
                        append_at,
                        if has_args { ", c" } else { "c" }.to_owned(),
                    ));
                }
                handled_callee = true;
            }
        }
        for (i, child) in child_nodes(node).enumerate() {
            if i == 0 && handled_callee {
                continue;
            }
            self.walk(child);
        }
    }
}
