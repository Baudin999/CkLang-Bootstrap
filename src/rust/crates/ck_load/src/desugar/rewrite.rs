//! The §2a **receiver-first analysis + body rewrite** — the half of the actor
//! desugar (`super`) that decides which fns take the receiver `c` and rewrites
//! each body's bare binding / `stop()` / helper-call references through it.
//! Split from `desugar.rs` for the R3 file-LoC cap.

use super::{
    Binding, FnParts, bare_path_ident, child_node_of, child_nodes, child_token_span, node_text,
    path_head_ident, pattern_binders,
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
/// and the three per-helper facts the expansion reads — each closed over the
/// helper call graph.
///
/// `takes_c` is the §2a receiver rule (a fn takes `c: T` iff it transitively
/// touches a binding or an ambient binder (`stop`); `spawn` and every `receive`
/// always do). `mutates` and `effectful` are the D6 purity-tier inputs
/// ([`super::tier`]); they ride here rather than in a second pass because they
/// are read off the SAME body walk — one probe, three facts.
pub(super) struct TouchCx {
    actor: String,
    bindings: HashSet<String>,
    helper_names: HashSet<String>,
    /// helper name → takes `c`.
    helpers: HashMap<String, bool>,
    /// helper name → transitively WRITES actor state (`with mut` / `stop`).
    mutates: HashMap<String, bool>,
    /// helper name → transitively reaches a written `effect` row.
    effects: HashMap<String, bool>,
}

/// One body's direct facts, as [`TouchProbe`] reads them off the written CST —
/// the raw material for both the receiver rule and the tier rule.
pub(super) struct BodyFacts {
    /// Reads or writes an actor-scope binding / `self` / `stop`, or reaches the
    /// registry (a send, a child start).
    pub(super) touches: bool,
    /// WRITES actor state: a `with mut` whose target reaches a binding or
    /// `self`, or a `stop()` — the terminal write.
    pub(super) mutates: bool,
    /// The sibling helpers this body calls by bare name.
    pub(super) called: HashSet<String>,
}

impl TouchCx {
    pub(super) fn analyze(
        src: &str,
        actor: &str,
        bindings: &[Binding],
        helpers: &[(FnParts<'_>, &SyntaxNode)],
    ) -> Self {
        let binding_names: HashSet<String> = bindings.iter().map(|b| b.name.clone()).collect();
        let helper_names: HashSet<String> = helpers.iter().map(|(p, _)| p.name.clone()).collect();
        // Per-helper direct facts: touches a binding / `stop`, writes one, owns
        // an `effect` row, and which sibling helpers it calls — then the
        // transitive fixpoint of each.
        let mut direct: HashMap<String, bool> = HashMap::new();
        let mut mutates: HashMap<String, bool> = HashMap::new();
        let mut effects: HashMap<String, bool> = HashMap::new();
        let mut calls: HashMap<String, HashSet<String>> = HashMap::new();
        for (parts, node) in helpers {
            let facts = probe_facts(
                src,
                &binding_names,
                &helper_names,
                child_node_of(node, SyntaxKind::Block),
            );
            direct.insert(parts.name.clone(), facts.touches);
            mutates.insert(parts.name.clone(), facts.mutates);
            effects.insert(parts.name.clone(), parts.declares_effect);
            calls.insert(parts.name.clone(), facts.called);
        }
        Self {
            actor: actor.to_owned(),
            bindings: binding_names,
            helper_names,
            helpers: close_over_calls(direct, &calls),
            mutates: close_over_calls(mutates, &calls),
            effects: close_over_calls(effects, &calls),
        }
    }

    pub(super) fn takes_c(&self, helper: &str) -> bool {
        self.helpers.get(helper).copied().unwrap_or(false)
    }

    /// Does `helper` transitively WRITE actor state? (D6's mutating test.)
    pub(super) fn mutates(&self, helper: &str) -> bool {
        self.mutates.get(helper).copied().unwrap_or(false)
    }

    /// Does `helper` transitively reach a written `effect` row? (D6's
    /// order-freedom test — see [`super::tier`] for why it must be transitive.)
    pub(super) fn effectful(&self, helper: &str) -> bool {
        self.effects.get(helper).copied().unwrap_or(false)
    }

    /// Run the same direct-fact probe over an arbitrary body (a `receive`
    /// handler), against this actor's bindings and helper set.
    pub(super) fn probe_body(&self, src: &str, body: Option<&SyntaxNode>) -> BodyFacts {
        probe_facts(src, &self.bindings, &self.helper_names, body)
    }

    /// The receiver-relative text a bare name reads as, or `None` for a name
    /// that is neither: `self` (docs/actors.md — "the current actor") IS the
    /// receiver `c`; an actor-scope binding reads through it (`count` →
    /// `c.count`). One law, two names — a self-send is not a special case,
    /// it is the SAME receiver-first rewrite an ordinary binding gets.
    pub(super) fn receiver_ref(&self, name: &str) -> Option<String> {
        if name == "self" {
            Some("c".to_owned())
        } else if self.bindings.contains(name) {
            Some(format!("c.{name}"))
        } else {
            None
        }
    }

    /// Rewrite one body block to its §2a receiver-first form and return its
    /// text: bare binding → `c.x`, `stop()` → `Actor::stop(c)`, helper call →
    /// `FooOps::h(c, …)` / `FooOps::h(…)`, and — the routing slice (§4/§5) —
    /// `h.send(Mod::Msg { … })` → `Mod::ck_send_Msg(c.sup, h.id)` and a child
    /// `Actor::start::<Mod::Ty>()` → `Mod::ck_start(c.sup)`. The Supervisor
    /// registry base rides in through the receiver as `c.sup` (the compiler-
    /// appended field), never a global cell. `params_text` + `extra_binder`
    /// seed the shadow scope (a param shadows a binding of the same name,
    /// exactly as the lexical rule reads).
    pub(super) fn rewrite_body(
        &self,
        src: &str,
        body: Option<&SyntaxNode>,
        params_text: &str,
        extra_binder: Option<&str>,
        diags: &mut Vec<Diagnostic>,
        send_sites: &mut Vec<super::SendSite>,
    ) -> String {
        let Some(body) = body else {
            return "{}".to_owned();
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
            send_sites,
        };
        rw.walk(body);
        let mut edits = rw.edits;
        edits.sort_by_key(|e| e.start);
        let base = body.span.start.to_usize();
        let end = body.span.end.to_usize();
        let mut text = String::with_capacity(end - base + 64);
        let mut cursor = base;
        for e in edits {
            if e.start < cursor {
                continue; // overlapping edit — first (outermost) wins
            }
            text.push_str(&src[cursor..e.start]);
            text.push_str(&e.text);
            cursor = e.end;
        }
        text.push_str(&src[cursor..end]);
        text
    }
}

/// Propagate a per-helper direct fact along the helper call graph to its
/// fixpoint: a helper inherits the fact from anything it calls — a helper that
/// reads no binding itself still takes `c` when something it calls does.
fn close_over_calls(
    mut fact: HashMap<String, bool>,
    calls: &HashMap<String, HashSet<String>>,
) -> HashMap<String, bool> {
    loop {
        let mut changed = false;
        for (name, called) in calls {
            if !fact[name] && called.iter().any(|h| fact.get(h).copied().unwrap_or(false)) {
                fact.insert(name.clone(), true);
                changed = true;
            }
        }
        if !changed {
            return fact;
        }
    }
}

/// One collected byte edit over the original body text: absolute offsets and
/// the replacement. Every registry-reaching rewrite (send / child-start)
/// carries `c.sup` in its replacement text — no out-of-band mark channel.
struct Edit {
    start: usize,
    end: usize,
    text: String,
}

impl Edit {
    fn plain(start: usize, end: usize, text: String) -> Self {
        Self { start, end, text }
    }
}

/// The head identifier a `with mut` TARGET is rooted at: the target itself when
/// it is a bare path (`count with mut …`), else the leftmost path of its base
/// chain (`self.count with mut …` — a `MemberExpr` over a `PathExpr`). `None`
/// for a target rooted at anything else, which is then not an actor-state write
/// this analysis can name.
fn target_head_ident<'a>(src: &'a str, target: &SyntaxNode) -> Option<&'a str> {
    let mut node = target;
    loop {
        if let Some((_, head)) = path_head_ident(src, node) {
            return Some(head);
        }
        node = child_nodes(node).next()?;
    }
}

/// Run [`TouchProbe`] over one body (or none) and reduce it to its facts.
fn probe_facts(
    src: &str,
    bindings: &HashSet<String>,
    helper_names: &HashSet<String>,
    body: Option<&SyntaxNode>,
) -> BodyFacts {
    let mut probe = TouchProbe {
        src,
        bindings,
        helper_names,
        touches: false,
        mutates: false,
        called: HashSet::new(),
    };
    if let Some(body) = body {
        probe.walk(body);
    }
    BodyFacts {
        touches: probe.touches,
        mutates: probe.mutates,
        called: probe.called,
    }
}

/// The direct-touch probe over one body: does it read a binding or an ambient
/// binder, does it WRITE one, and which sibling helpers does it call?
/// (Shadowing is not modelled here — a shadowed hit only over-approximates
/// `takes_c`, which is harmless (an unused receiver param is legal), and
/// over-approximates the tier toward `Mutating`, which is today's uniform
/// dispatch and therefore never a weakening.)
struct TouchProbe<'a> {
    src: &'a str,
    bindings: &'a HashSet<String>,
    helper_names: &'a HashSet<String>,
    touches: bool,
    mutates: bool,
    called: HashSet<String>,
}

impl TouchProbe<'_> {
    fn walk(&mut self, node: &SyntaxNode) {
        // A binding read may hide behind a path-shaped postfix coercion
        // (`index::u64`), so the binding/`stop`/`self` probe keys on the HEAD
        // segment; a helper CALL is always a bare single-segment callee.
        if let Some((_, head)) = path_head_ident(self.src, node)
            && (self.bindings.contains(head) || head == "stop" || head == "self")
        {
            self.touches = true;
            // `stop()` is the TERMINAL write: `Actor::stop(c)` deregisters the
            // instance and munmaps the region the state IS, so a handler that
            // reaches it is a mutator, not a reader (D6, `super::tier`).
            if head == "stop" {
                self.mutates = true;
            }
        }
        // `with mut` is the language's SINGLE mutation operator, so an actor
        // state WRITE is exactly a `WithMutExpr` whose target reaches a binding
        // (or `self` — the receiver itself). The value operand is walked by the
        // ordinary recursion below and never counts as a write.
        if node.kind == SyntaxKind::WithMutExpr
            && let Some(target) = child_nodes(node).next()
            && let Some(head) = target_head_ident(self.src, target)
            && (self.bindings.contains(head) || head == "self")
        {
            self.touches = true;
            self.mutates = true;
        }
        if let Some(name) = bare_path_ident(self.src, node)
            && self.helper_names.contains(name)
        {
            self.called.insert(name.to_owned());
        }
        // A send or child start reaches the registry base as `c.sup` (§4/§5), so
        // a helper doing either must take `c` — the same reason `stop` forces it.
        if node.kind == SyntaxKind::CallExpr
            && let Some(callee) = child_nodes(node).next()
        {
            let is_send = callee.kind == SyntaxKind::MemberExpr
                && child_token_span(callee, SyntaxKind::Ident).is_some_and(|s| {
                    self.src.get(s.start.to_usize()..s.end.to_usize()) == Some("send")
                });
            let is_start = callee.kind == SyntaxKind::PathExpr
                && node_text(self.src, callee)
                    .trim_start()
                    .starts_with("Actor::start");
            if is_send || is_start {
                self.touches = true;
            }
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
    /// Every recognized send this body's rewrite routed — **E0736**'s raw
    /// material, settled once the whole closure has loaded (`super::SendSite`).
    send_sites: &'d mut Vec<super::SendSite>,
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
                        let mut binders: Vec<String> = Vec::new();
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
                let mut binders: Vec<String> = Vec::new();
                for child in child_nodes(node) {
                    if child.kind != SyntaxKind::Block {
                        pattern_binders(self.src, child, &mut binders);
                    }
                }
                self.scopes.push(binders.into_iter().collect());
                for child in child_nodes(node) {
                    self.walk(child);
                }
                self.scopes.pop();
            }
            SyntaxKind::CallExpr => {
                if !self.try_rewrite_send(node) && !self.try_rewrite_start(node) {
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

    /// The routing-slice send rewrite (§4, payload slice): `h.send(<payload>)`
    /// becomes `Mod::ck_send_Msg(c.sup, h.id, <payload>)` — the generated
    /// per-(actor, message) enqueue primitive in the TARGET actor's module,
    /// handed the registry base via `c.sup` (no global cell) and the message
    /// VALUE verbatim (the payload law: copy-in at enqueue). Purely
    /// structural: the target module and message come from the payload's own
    /// qualified head — a record literal (`Counter::Inc {}` /
    /// `Mutator::Update { … }`) or a variant-constructor call
    /// (`Counter::CounterMessage::Inc(2)` — the owner's three-segment
    /// cross-module spelling, leaf = the variant). The payload's own bytes
    /// stay IN PLACE (only the callee text ahead of them is replaced), so the
    /// ordinary walk still rewrites bindings inside it (`{ n: count }` →
    /// `{ n: c.count }`). Anything else (an unqualified head, a local
    /// variable, any non-constructor payload) is **E0316** — see
    /// [`send_payload_head`].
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
        let Some((module, msg)) = send_payload_head(self.src, arg) else {
            // A payload that is not a module-qualified constructor — a local
            // variable (`let m = Mod::Msg { }; h.send(m)`), a bare
            // unqualified literal, anything else. §4's rewrite has no target
            // module/message to route through without a qualified head, and
            // leaving it unrewritten used to fall all the way to LOWERING,
            // which reported a stale pre-routing message ("there is no
            // transport to enqueue onto yet") that has not been true since
            // routing landed — an honest front-end error, at the payload the
            // author wrote, replaces it.
            self.diags.push(Diagnostic::error(
                "E0316",
                "a message send's payload must be a module-qualified constructor expression \
                 (`Mod::Msg { … }` or `Mod::Union::Variant(…)`), written inline at the send \
                 site — never a local variable or any other value. The desugar routes a send by \
                 reading the payload's own qualified head; there is nothing to route through \
                 once that head is gone"
                    .to_owned(),
                arg.span,
            ));
            return false;
        };
        self.send_sites.push(super::SendSite {
            module: module.clone(),
            message: msg.clone(),
            payload: (arg.span.start.to_usize(), arg.span.end.to_usize()),
        });
        // A bare actor-scope binding as the handle reads through the receiver;
        // `self` (docs/actors.md: "the current actor") IS the receiver, so a
        // self-send (`self.send(Mod::Msg { … })`) reads it bare.
        let mut recv_text = node_text(self.src, recv).trim().to_owned();
        if let Some(n) = bare_path_ident(self.src, recv)
            && !self.shadowed(n)
            && let Some(rewritten) = self.cx.receiver_ref(n)
        {
            recv_text = rewritten;
        }
        // Replace only the `h.send(` head; the payload bytes and the closing
        // paren stay, so the payload subtree rewrites through the normal walk.
        // The symbol is spelled through the SAME derivation the receiving
        // page's `fn ck_send_<…>` was generated with (`super::msg_name`), so
        // the two ends of a send can never drift apart on the name.
        self.edits.push(Edit::plain(
            node.span.start.to_usize(),
            arg.span.start.to_usize(),
            format!(
                "{module}::ck_send_{ident}(c.sup, {recv_text}.id, ",
                ident = super::msg_name::msg_ident(&msg),
            ),
        ));
        self.walk(arg);
        true
    }

    /// The routing-slice CHILD-start rewrite (§4/§5): `Actor::start::<Mod::Ty>()`
    /// inside an actor body becomes
    /// `{ let ckid = Mod::ck_start(c.sup); Actor::ActorRef::<Mod::Ty> { id: ckid } }` — the
    /// ONE spawn law (`Supervisor.ck`'s `Spawn<T>`) with the receiver already
    /// threaded: `c.sup` IS the Supervisor's address, so this is exactly
    /// `Spawn::spawn::<Mod::Ty>` short-circuited past the ref unwrap. The id is
    /// wrapped in an `ActorRef` HERE, carrying the SAME `::<Mod::Ty>` pin the
    /// source wrote — `ActorRef<T>` is phantom in `T`, so nothing but the
    /// turbofish can say which `T` the ref is (an unpinned literal is E0706).
    /// The `let` keeps the may-raise call out of operand position (LC10).
    /// `Mod::ck_start` is an ordinary cross-module call — it lowers like
    /// `ck_send`/`ck_drain`, no turbofish trait dispatch. The niladic
    /// `Actor::start` is thereby invoked only for a ROOT start (nothing above —
    /// Bootstrap starting the Supervisor), never inside an actor body.
    fn try_rewrite_start(&mut self, node: &SyntaxNode) -> bool {
        let Some(callee) = child_nodes(node).next() else {
            return false;
        };
        if callee.kind != SyntaxKind::PathExpr {
            return false;
        }
        let text = node_text(self.src, callee);
        let Some((head, pin)) = text.split_once("::<") else {
            return false;
        };
        if head.trim() != "Actor::start" {
            return false;
        }
        // The turbofish `<Mod::Ty>` — `Mod` (its head segment) is the target
        // actor's module, where its generated `ck_start` free fn lives.
        let inner = pin.split('>').next().unwrap_or("").trim();
        let Some(module) = inner.split("::").next().map(str::trim) else {
            return false;
        };
        if module.is_empty() {
            return false;
        }
        self.edits.push(Edit::plain(
            node.span.start.to_usize(),
            node.span.end.to_usize(),
            format!(
                "{{ let ckid = {module}::ck_start(c.sup); Actor::ActorRef::<{inner}> {{ id: ckid }} }}"
            ),
        ));
        true
    }

    /// A bare reference in value position: a binding reads through the
    /// receiver (`count` → `c.count`), and `self` (docs/actors.md: "the
    /// current actor") reads as the receiver itself; `sender` has no §2a
    /// replacement yet — refuse honestly rather than invent one
    /// (`plan_actor_state.md` §2a).
    fn rewrite_bare_ref(&mut self, name: &str, span: Span) {
        if self.shadowed(name) {
            return;
        }
        if let Some(rewritten) = self.cx.receiver_ref(name) {
            self.edits.push(Edit::plain(
                span.start.to_usize(),
                span.end.to_usize(),
                rewritten,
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
            } else if self.cx.takes_c(name) {
                // `tally()` → `FooOps::tally(c)` — a helper that REACHES the
                // actor dispatches through the per-actor trait (§2a). The
                // receiver rides LAST (the trailing-`T` law, E0730 — see the
                // trait generation above), so it appends before the `RParen`.
                //
                // A helper that reaches nothing is emitted as a plain
                // module-level fn instead (`emit_helper_trait`), so its call
                // site is already what it should be: the bare name, untouched.
                // Qualifying it was the bug — the trait row it named carried no
                // `T`, so coherence could never select it.
                self.edits
                    .push(Edit::plain(cs, ce, format!("{}Ops::{name}", self.cx.actor)));
                let append_at = arg_list
                    .and_then(|a| child_token_span(a, SyntaxKind::RParen))
                    .map_or(insert_at, |s| s.start.to_usize());
                self.edits.push(Edit::plain(
                    append_at,
                    append_at,
                    if has_args { ", c" } else { "c" }.to_owned(),
                ));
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

/// The send payload's `(module, message-leaf)` — from a qualified record
/// literal's head (`Mod::Msg { … }` / `Mod::Union::Variant { … }`), a
/// qualified variant-constructor call (`Mod::Union::Variant(args)` — the
/// owner's three-segment cross-module spelling), or a qualified bare-variant
/// VALUE (`Mod::Union::Variant` — the payload-free case, the `match_payload`
/// value spelling). Module = the FIRST segment (where the receiving actor's
/// generated `ck_send_*` lives), leaf = the LAST (matching the `msg_leaf`
/// convention of the generated send fns). `None` for anything else —
/// honestly unsupported, never guessed.
fn send_payload_head(src: &str, arg: &SyntaxNode) -> Option<(String, String)> {
    let head = match arg.kind {
        SyntaxKind::RecordExpr => node_text(src, arg)
            .split('{')
            .next()
            .unwrap_or("")
            .trim()
            .to_owned(),
        SyntaxKind::CallExpr => {
            let callee = child_nodes(arg).next()?;
            if callee.kind != SyntaxKind::PathExpr {
                return None;
            }
            node_text(src, callee).trim().to_owned()
        }
        SyntaxKind::PathExpr => node_text(src, arg).trim().to_owned(),
        _ => return None,
    };
    let segs: Vec<&str> = head.split("::").map(str::trim).collect();
    if segs.len() < 2 || segs.iter().any(|s| s.is_empty()) {
        return None;
    }
    let module = (*segs.first()?).to_owned();
    let leaf = (*segs.last()?).to_owned();
    Some((module, leaf))
}
