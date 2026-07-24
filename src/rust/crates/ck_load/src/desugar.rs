//! The **§2a actor desugar** — `actor Foo { … }` expands to `record Foo` plus a
//! network of ordinary trait impls (`plan_actor_state.md` §2a), at load time.
//!
//! The `actor` keyword stays in the surface grammar (the parser produces the
//! `ActorDecl` CST from what the user wrote — the `data`-is-sugar precedent:
//! keyword in the CST, expansion at a semantic stage); this pass then rewrites
//! the page **source-to-source** and re-parses, so every later stage (resolve,
//! type check, lowering, codegen) consumes only ordinary CkLang — a record, a
//! trait, impls — through the machinery it already has. The desugar is purely
//! structural and its output is hand-writable (`plan_actor_state.md` §2a): you
//! can build an actor by writing the record and impls directly, or use the
//! keyword; the sugar adds nothing you couldn't.
//!
//! The §2a table, mechanically:
//!
//! | in `actor Foo { }`      | desugars to                              |
//! |-------------------------|------------------------------------------|
//! | `let mut x: T = e;`     | field `x: T = e` of `record Foo`         |
//! | `fn spawn`              | `impl ActorSpawn<Foo>`                   |
//! | `fn receive<M>`         | `impl Receive<Foo, M>` (one per `M`)     |
//! | any other `fn` (helper) | `trait FooOps<T>` + `impl FooOps<Foo>`   |
//! | *(compiler adds)*       | `impl Actor<Foo>` — `start`/`stop`       |
//!
//! Receiver passing is the trait `receiver-first` the compiler already has
//! (§2a): a fn takes `c: Foo` iff it transitively touches an actor-scope
//! binding or an ambient binder (`stop`); `spawn` and every `receive` always
//! do. Inside each body, a bare binding `count` becomes `c.count`, `stop()`
//! becomes `Actor::stop(c)`, and an actor-local helper call `tally()` becomes
//! `FooOps::tally(c)` — foreign calls are untouched. Dispatch of every
//! generated impl rides the EXISTING coherence law (one row per
//! `(Trait, TypeArity)`), zero new dispatch kinds.
//!
//! The ROUTING slice (plan §3a/§4/§5/§8 steps 2–3/6/7, `desugar/lifecycle.rs`)
//! completes the lifecycle: `Actor::start` acquires record + mailbox ring in
//! ONE region, seats the field init over it, registers the instance into the
//! Supervisor registry cell and stamps the minted id into the header;
//! `Actor::stop` is the §3a hard kill (deregister by `c.id` + munmap the one
//! region). Send sites rewrite to the generated per-(actor, message) enqueue
//! primitives over the registry route, and a receive-less root's spawn body
//! carries the §3a pump that drains the spawned refs until the registry
//! empties — the lawful end of a spawn-only `Main`. See `lifecycle.rs` for
//! the honest staging that remains (tag-only envelopes, the synchronous pump
//! standing in for the unbuilt `Floor.tick` grain).

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxNode};
use std::collections::HashSet;
use std::fmt::Write as _;

/// One desugared page: the regenerated source (every `actor` block replaced by
/// its §2a expansion, all other bytes verbatim) plus the desugar's own honest
/// diagnostics (surfaces the expansion cannot carry yet).
pub struct DesugaredModule {
    pub src: String,
    pub diagnostics: Vec<Diagnostic>,
    /// The desugared actors' names — each is the name of the §2a record the
    /// expansion declared (the `--mem` sizing and the driver's entry probe
    /// read them; the keyword itself is gone from the re-parsed page).
    pub actor_names: Vec<String>,
    /// The generated `Actor::start` region seats (the region law, §5/§6):
    /// each marks the default-init record literal that lays over the acquired
    /// region base instead of a fresh frame.
    pub seats: Vec<RegionSeat>,
    /// The generated arg-0 base rewrites: `Actor::stop`'s munmap over the
    /// receiver's base, the transient start's munmap over its region word,
    /// and the drain's dispatch call over the instance base — each marks a
    /// call whose first argument IS a marked local's base word.
    pub releases: Vec<ReleaseSeat>,
    /// The generated Supervisor-cell calls (the routing slice, §4): each
    /// marks a call whose first argument is the program-global registry
    /// cell's base (`ck_lower::supervisor_cell`).
    pub cells: Vec<CellSeat>,
}

/// One seated record literal in a generated `Actor::start` body — byte ranges
/// into the DESUGARED source (the driver turns them into spans + locals).
#[derive(Debug, Clone, Copy)]
pub struct RegionSeat {
    /// The full record-literal text (`Foo { … }`).
    pub literal: (usize, usize),
    /// The region binder's name token (`region` in `let region = …`).
    pub region_binder: (usize, usize),
}

/// One marked arg-0-is-a-local's-base call in generated lifecycle text: the
/// stop/transient munmap (the local is the receiver / the region word) and
/// the drain's dispatch (the local is the instance base the registry
/// resolved) — the one "the record IS the region" identity, span-keyed.
#[derive(Debug, Clone, Copy)]
pub struct ReleaseSeat {
    /// The full call text (`Floor::munmap(…)` / `ck_dispatch(…)`).
    pub call: (usize, usize),
    /// The bound local's name token (`c` in `fn stop(c: Foo)`, the `base`
    /// binder in the drain step).
    pub receiver_binder: (usize, usize),
}

/// One marked Supervisor-cell call in generated lifecycle text: its first
/// argument (an FE-clean `0::usize` placeholder) rewrites to the registry
/// cell's base (`ck_lower::supervisor_cell` — the generic `CellBase` law).
#[derive(Debug, Clone, Copy)]
pub struct CellSeat {
    /// The full call text (`Supervisor::register(…)`, `…::ck_send_…(…)`, …).
    pub call: (usize, usize),
}

/// Expand every `actor` declaration in `tree` (parsed from `src`) to its §2a
/// record + trait-impl network. `None` when the page declares no actor — the
/// caller then keeps the original parse untouched (byte-identical path).
#[must_use]
pub fn desugar_actors(src: &str, tree: &SyntaxNode) -> Option<DesugaredModule> {
    let actors: Vec<&SyntaxNode> = child_nodes(tree)
        .filter(|n| n.kind == SyntaxKind::ActorDecl)
        .collect();
    if actors.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(src.len() + 512);
    let mut diagnostics = Vec::new();
    let mut actor_names = Vec::new();
    let mut marks = Marks::default();
    let mut cursor = 0usize;
    for actor in actors {
        let start = actor.span.start.to_usize();
        let end = actor.span.end.to_usize();
        out.push_str(&src[cursor..start]);
        if let Some(name) = first_ident(src, actor) {
            actor_names.push(name.to_owned());
        }
        expand_actor(src, actor, &mut out, &mut diagnostics, &mut marks);
        cursor = end;
    }
    out.push_str(&src[cursor..]);
    Some(DesugaredModule {
        src: out,
        diagnostics,
        actor_names,
        seats: marks.seats,
        releases: marks.releases,
        cells: marks.cells,
    })
}

/// The three span-keyed mark lists the generated lifecycle text carries into
/// lowering (`ck_lower::lower::seats` — the sanctioned synthesis channel).
#[derive(Default)]
pub(crate) struct Marks {
    pub(crate) seats: Vec<RegionSeat>,
    pub(crate) releases: Vec<ReleaseSeat>,
    pub(crate) cells: Vec<CellSeat>,
}

// ---------------------------------------------------------------------------
// CST access helpers (raw-node; the desugar predates every projection layer)
// ---------------------------------------------------------------------------

fn child_nodes(node: &SyntaxNode) -> impl Iterator<Item = &SyntaxNode> {
    node.children.iter().filter_map(|c| match c {
        SyntaxChild::Node(n) => Some(n.as_ref()),
        SyntaxChild::Token(_) => None,
    })
}

fn child_node_of(node: &SyntaxNode, kind: SyntaxKind) -> Option<&SyntaxNode> {
    child_nodes(node).find(|n| n.kind == kind)
}

fn child_token_span(node: &SyntaxNode, kind: SyntaxKind) -> Option<Span> {
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == kind => Some(t.span),
        _ => None,
    })
}

fn has_child_token(node: &SyntaxNode, kind: SyntaxKind) -> bool {
    child_token_span(node, kind).is_some()
}

fn text(src: &str, span: Span) -> &str {
    src.get(span.start.to_usize()..span.end.to_usize())
        .unwrap_or("")
}

fn node_text<'a>(src: &'a str, node: &SyntaxNode) -> &'a str {
    text(src, node.span)
}

/// The first direct `Ident` token's text (a declaration's name slot).
fn first_ident<'a>(src: &'a str, node: &SyntaxNode) -> Option<&'a str> {
    child_token_span(node, SyntaxKind::Ident).map(|s| text(src, s))
}

/// The single bare identifier of a `PathExpr` — exactly one `Ident` segment,
/// no turbofish / generic-argument suffix. `None` for a qualified path
/// (`Mod::f`), a specialized head (`f::<T>`), or a non-path node.
fn bare_path_ident<'a>(src: &'a str, node: &SyntaxNode) -> Option<&'a str> {
    if node.kind != SyntaxKind::PathExpr {
        return None;
    }
    let idents: Vec<Span> = node
        .children
        .iter()
        .filter_map(|c| match c {
            SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => Some(t.span),
            _ => None,
        })
        .collect();
    let has_suffix = child_nodes(node)
        .any(|n| matches!(n.kind, SyntaxKind::Turbofish | SyntaxKind::GenericArgs));
    match (idents.as_slice(), has_suffix) {
        ([one], false) => Some(text(src, *one)),
        _ => None,
    }
}

/// The head (first) `Ident` segment of a `PathExpr`, span + text. A binding
/// read may carry a postfix coercion that parses path-shaped (`index::u64` is
/// a two-segment `PathExpr` until semantics splits value from type), so the
/// binding rewrite keys on the HEAD segment, not the whole path.
fn path_head_ident<'a>(src: &'a str, node: &SyntaxNode) -> Option<(Span, &'a str)> {
    if node.kind != SyntaxKind::PathExpr {
        return None;
    }
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == SyntaxKind::Ident => Some((t.span, text(src, t.span))),
        _ => None,
    })
}

/// Every identifier a pattern subtree binds (its `IdentPattern` idents) — the
/// shadow set a `match` arm / `let` / lambda / `for` introduces.
fn pattern_binders(src: &str, node: &SyntaxNode, out: &mut HashSet<String>) {
    if node.kind == SyntaxKind::IdentPattern
        && let Some(name) = first_ident(src, node)
    {
        out.insert(name.to_owned());
    }
    for child in child_nodes(node) {
        pattern_binders(src, child, out);
    }
}

// ---------------------------------------------------------------------------
// The actor's parts
// ---------------------------------------------------------------------------

/// One actor-scope `let mut` binding — a field of the desugared record.
struct Binding {
    /// The binding's name (`count`).
    name: String,
    /// The written `name: Type` text (the §2 manifest-typing surface).
    field_text: String,
    /// The initializer text — the record field's default.
    init_text: String,
}

/// One fn-shaped member (spawn / helper): its declaration node plus the slots
/// the generation reads.
struct FnParts<'a> {
    name: String,
    /// The parameter list's inner text (between the parens), e.g. `line: String`.
    params_text: &'a str,
    /// The `-> Ret` text, or `-> Unit` when omitted.
    ret_text: String,
    /// Everything between the param list and the body (`-> Ret effect E`),
    /// carried verbatim onto the impl method.
    tail_text: String,
    /// The body block node.
    body: Option<&'a SyntaxNode>,
}

/// Split a `FnDecl` node into the slots the §2a generation reads.
fn fn_parts<'a>(src: &'a str, node: &'a SyntaxNode) -> Option<FnParts<'a>> {
    let name = first_ident(src, node)?.to_owned();
    let params = child_node_of(node, SyntaxKind::ParamList);
    let body = child_node_of(node, SyntaxKind::Block);
    let params_text = params.map_or("", |p| {
        let t = node_text(src, p);
        t.strip_prefix('(')
            .and_then(|t| t.strip_suffix(')'))
            .unwrap_or("")
    });
    let ret_text = child_node_of(node, SyntaxKind::ReturnType)
        .map_or_else(|| "-> Unit".to_owned(), |r| node_text(src, r).to_owned());
    let tail_text = match (params, body) {
        (Some(p), Some(b)) => src[p.span.end.to_usize()..b.span.start.to_usize()]
            .trim()
            .to_owned(),
        _ => ret_text.clone(),
    };
    Some(FnParts {
        name,
        params_text,
        ret_text,
        tail_text,
        body,
    })
}

/// One `receive<M>(pattern)` slot's generation inputs.
struct ReceiveParts<'a> {
    /// The message type text (`Inc`) — the `<…>` argument, verbatim.
    msg_text: String,
    /// The message binder as a typed parameter (`m: Inc`).
    binder_text: String,
    /// The binder's bound name (`m`), for the body's shadow scope.
    binder_name: Option<String>,
    /// `-> Ret effect E` (a `-> Unit` is prepended when the slot wrote none).
    tail_text: String,
    body: Option<&'a SyntaxNode>,
}

fn receive_parts<'a>(src: &'a str, node: &'a SyntaxNode) -> Option<ReceiveParts<'a>> {
    let generics = child_node_of(node, SyntaxKind::GenericArgs)?;
    let msg_text = {
        let t = node_text(src, generics);
        t.strip_prefix('<')
            .and_then(|t| t.strip_suffix('>'))
            .unwrap_or(t)
            .trim()
            .to_owned()
    };
    let body = child_node_of(node, SyntaxKind::Block);
    let pattern = child_nodes(node).find(|n| {
        !matches!(
            n.kind,
            SyntaxKind::GenericArgs | SyntaxKind::Block | SyntaxKind::ReturnType
        )
    });
    // The binder becomes an ordinary typed parameter. A `m: Inc` type-assert
    // binder carries its text; a bare `m` takes the `<M>` argument as its type;
    // `_` (or a parser-recovered slot) binds a fresh `m`.
    let mut binder_name = None;
    let binder_text = match pattern {
        Some(p) if p.kind == SyntaxKind::TypeAssertPattern => {
            let mut names = HashSet::new();
            pattern_binders(src, p, &mut names);
            binder_name = names.into_iter().next();
            node_text(src, p).to_owned()
        }
        Some(p) if p.kind == SyntaxKind::IdentPattern => {
            let name = first_ident(src, p).unwrap_or("m").to_owned();
            binder_name = Some(name.clone());
            format!("{name}: {msg_text}")
        }
        _ => format!("m: {msg_text}"),
    };
    let tail_text = {
        let rparen = child_token_span(node, SyntaxKind::RParen);
        let raw = match (rparen, body) {
            (Some(r), Some(b)) => src[r.end.to_usize()..b.span.start.to_usize()].trim(),
            _ => "",
        };
        if raw.contains("->") {
            raw.to_owned()
        } else if raw.is_empty() {
            "-> Unit".to_owned()
        } else {
            format!("-> Unit {raw}")
        }
    };
    Some(ReceiveParts {
        msg_text,
        binder_text,
        binder_name,
        tail_text,
        body,
    })
}

// ---------------------------------------------------------------------------
// The expansion
// ---------------------------------------------------------------------------

fn expand_actor(
    src: &str,
    actor: &SyntaxNode,
    out: &mut String,
    diags: &mut Vec<Diagnostic>,
    marks: &mut Marks,
) {
    let Some(name) = first_ident(src, actor).map(str::to_owned) else {
        // A nameless actor was already parser-diagnosed; drop the block.
        return;
    };
    let bindings = collect_bindings(src, actor, diags);
    let (spawn, helpers) = collect_fn_members(src, actor, diags);
    let receives: Vec<ReceiveParts<'_>> = child_nodes(actor)
        .filter(|n| n.kind == SyntaxKind::ReceiveSlot)
        .filter_map(|n| receive_parts(src, n))
        .collect();

    let cx = TouchCx::analyze(src, &name, &bindings, &helpers, spawn.as_ref(), &receives);

    emit_record(&name, &bindings, out);
    // A receive-less actor is the driver seat: its spawn body carries the
    // §3a registry pump when it starts children (lifecycle::build_pump).
    let pump = if receives.is_empty() {
        spawn
            .as_ref()
            .and_then(|s| lifecycle::build_pump(src, s.body))
    } else {
        None
    };
    emit_spawn_impl(src, &name, spawn.as_ref(), &cx, out, diags, (pump, marks));
    emit_helper_trait(src, &name, &helpers, &cx, out, diags, marks);
    for r in &receives {
        let body = cx.rewrite_body(src, r.body, "", r.binder_name.as_deref(), diags);
        let _ = write!(
            out,
            "impl Receive<{name}, {msg}> {{\n  fn receive(c: {name}, {binder}) {tail} ",
            msg = r.msg_text,
            binder = r.binder_text,
            tail = r.tail_text,
        );
        push_body(out, body, marks);
        out.push_str("\n}\n\n");
    }
    if !receives.is_empty() {
        lifecycle::emit_runtime_fns(&name, &bindings, &receives, out, marks);
    }
    lifecycle::emit_actor_impl(&name, &bindings, !receives.is_empty(), out, marks);
}

/// Splice one rewritten body into `out`, promoting its relative cell-mark
/// ranges (`TouchCx::rewrite_body`) to absolute offsets in the page.
fn push_body(out: &mut String, body: (String, Vec<(usize, usize)>), marks: &mut Marks) {
    let base = out.len();
    out.push_str(&body.0);
    for (s, e) in body.1 {
        marks.cells.push(CellSeat {
            call: (base + s, base + e),
        });
    }
}

/// Collect the actor's fn-shaped members: the one `fn spawn` (E0306 on a
/// duplicate, keep-first) and the helper fns; refuse the members the §2a
/// desugar has no target for (actor consts, bodied test blocks).
fn collect_fn_members<'a>(
    src: &'a str,
    actor: &'a SyntaxNode,
    diags: &mut Vec<Diagnostic>,
) -> (Option<FnParts<'a>>, Vec<(FnParts<'a>, &'a SyntaxNode)>) {
    let mut spawn: Option<FnParts<'_>> = None;
    let mut helpers: Vec<(FnParts<'_>, &SyntaxNode)> = Vec::new();
    for node in child_nodes(actor) {
        match node.kind {
            SyntaxKind::FnDecl => {
                let Some(parts) = fn_parts(src, node) else {
                    continue;
                };
                if parts.name == "spawn" {
                    if spawn.is_some() {
                        diags.push(Diagnostic::error(
                            "E0306",
                            "duplicate `spawn` — an actor declares at most one `fn spawn`"
                                .to_owned(),
                            node.span,
                        ));
                        continue;
                    }
                    spawn = Some(parts);
                } else {
                    helpers.push((parts, node));
                }
            }
            SyntaxKind::ActorConst => diags.push(Diagnostic::error(
                "E0307",
                "actor-scope `const` has no §2a desugar target — declare a module-level `const`"
                    .to_owned(),
                node.span,
            )),
            // An EMPTY `test {}` is pure ceremony and drops with the sugar;
            // a bodied one would vanish silently — refuse honestly.
            SyntaxKind::TestBlock if child_nodes(node).next().is_some() => {
                diags.push(Diagnostic::error(
                    "E0307",
                    "a bodied actor `test { … }` block has no §2a desugar target yet".to_owned(),
                    node.span,
                ));
            }
            _ => {}
        }
    }
    (spawn, helpers)
}

/// The record: bindings → fields, initializers → defaults; the compiler
/// appends the `id` header field. The mailbox ring lives directly BEHIND the
/// record inside the actor's one region (`lifecycle::RING_BYTES` past
/// `sizeof::<T>()` — one mmap, one free), so the record itself stays the
/// bindings + header.
fn emit_record(name: &str, bindings: &[Binding], out: &mut String) {
    let _ = writeln!(
        out,
        "// §2a desugar of `actor {name}` (generated at load — plan_actor_state.md §2a).\n\
         record {name} {{\n  id: ActorId,"
    );
    for b in bindings {
        let _ = writeln!(out, "  {} = {},", b.field_text, b.init_text);
    }
    out.push_str("}\n\n");
}

/// The user spawn → `impl ActorSpawn<Foo>` (an empty one is generated for a
/// spawn-less actor so `Actor::start`'s `ActorSpawn::spawn(c)` resolves).
/// A receive-less root's body additionally carries the §3a registry pump
/// (`lifecycle::build_pump`), spliced in before the closing brace.
fn emit_spawn_impl(
    src: &str,
    name: &str,
    spawn: Option<&FnParts<'_>>,
    cx: &TouchCx,
    out: &mut String,
    diags: &mut Vec<Diagnostic>,
    extras: (Option<lifecycle::Pump>, &mut Marks),
) {
    let (pump, marks) = extras;
    let _ = writeln!(out, "impl ActorSpawn<{name}> {{");
    match spawn {
        Some(parts) => {
            let params = join_receiver(&format!("c: {name}"), parts.params_text);
            let (mut body, mut cells) =
                cx.rewrite_body(src, parts.body, parts.params_text, None, diags);
            if let Some(p) = pump
                && let Some(close) = body.rfind('}')
            {
                for (s, e) in p.cells {
                    cells.push((close + s, close + e));
                }
                body.insert_str(close, &p.text);
            }
            let _ = write!(out, "  fn spawn({params}) {} ", parts.tail_text);
            push_body(out, (body, cells), marks);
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
fn emit_helper_trait(
    src: &str,
    name: &str,
    helpers: &[(FnParts<'_>, &SyntaxNode)],
    cx: &TouchCx,
    out: &mut String,
    diags: &mut Vec<Diagnostic>,
    marks: &mut Marks,
) {
    if helpers.is_empty() {
        return;
    }
    let _ = writeln!(out, "trait {name}Ops<T> {{");
    for (parts, _) in helpers {
        let params = if cx.takes_c(&parts.name) {
            join_trailing_receiver("c: T", parts.params_text)
        } else {
            parts.params_text.trim().to_owned()
        };
        let _ = writeln!(out, "  fn {}({params}) {}", parts.name, parts.ret_text);
    }
    let _ = writeln!(out, "}}\n\nimpl {name}Ops<{name}> {{");
    for (parts, _) in helpers {
        let params = if cx.takes_c(&parts.name) {
            join_trailing_receiver(&format!("c: {name}"), parts.params_text)
        } else {
            parts.params_text.trim().to_owned()
        };
        let body = cx.rewrite_body(src, parts.body, parts.params_text, None, diags);
        let _ = write!(out, "  fn {}({params}) {} ", parts.name, parts.tail_text);
        push_body(out, body, marks);
        out.push('\n');
    }
    out.push_str("}\n\n");
}

/// Collect the actor-scope `let mut` bindings (§2's surface). A non-`mut`
/// `let` at actor scope is refused honestly — actor state is mutable by
/// definition (`plan_actor_state.md` §2); an un-annotated binder violates
/// manifest typing (every type visible in the syntax).
fn collect_bindings(src: &str, actor: &SyntaxNode, diags: &mut Vec<Diagnostic>) -> Vec<Binding> {
    let mut out = Vec::new();
    for node in child_nodes(actor).filter(|n| n.kind == SyntaxKind::LetStmt) {
        if !has_child_token(node, SyntaxKind::Mut) {
            diags.push(Diagnostic::error(
                "E0307",
                "an actor-scope binding must be `let mut` — it is the actor's persistent state \
                 (plan_actor_state.md §2)"
                    .to_owned(),
                node.span,
            ));
            continue;
        }
        let pattern = child_nodes(node).next();
        let value = node
            .children
            .iter()
            .skip_while(|c| !matches!(c, SyntaxChild::Token(t) if t.kind == SyntaxKind::Eq))
            .find_map(|c| match c {
                SyntaxChild::Node(n) => Some(n.as_ref()),
                SyntaxChild::Token(_) => None,
            });
        let (Some(pattern), Some(value)) = (pattern, value) else {
            continue; // parser-recovered; already diagnosed
        };
        if pattern.kind != SyntaxKind::TypeAssertPattern {
            diags.push(Diagnostic::error(
                "E0307",
                "an actor-scope `let mut` binding needs a written type (`let mut x: T = e;`) — \
                 manifest typing"
                    .to_owned(),
                node.span,
            ));
            continue;
        }
        let mut names = HashSet::new();
        pattern_binders(src, pattern, &mut names);
        let Some(name) = names.into_iter().next() else {
            continue;
        };
        out.push(Binding {
            name,
            field_text: node_text(src, pattern).trim().to_owned(),
            init_text: node_text(src, value).trim().to_owned(),
        });
    }
    out
}

/// Join the injected receiver with the declared parameter text, receiver
/// FIRST — the shared-trait shape (`Actor.ck`'s `spawn(c: T)` /
/// `receive(c: T, m: M)`, legal under E0730 by arity or the two-input
/// exemption).
fn join_receiver(receiver: &str, params: &str) -> String {
    let params = params.trim();
    if params.is_empty() {
        receiver.to_owned()
    } else {
        format!("{receiver}, {params}")
    }
}

/// Join the injected receiver with the declared parameter text, receiver
/// LAST — the trailing-`T` law (E0730) a sole-`T`-input per-actor Ops method
/// must satisfy.
fn join_trailing_receiver(receiver: &str, params: &str) -> String {
    let params = params.trim();
    if params.is_empty() {
        receiver.to_owned()
    } else {
        format!("{params}, {receiver}")
    }
}

#[path = "desugar/rewrite.rs"]
mod rewrite;
use rewrite::TouchCx;

#[path = "desugar/lifecycle.rs"]
mod lifecycle;

#[cfg(test)]
#[path = "desugar/tests.rs"]
mod tests;
