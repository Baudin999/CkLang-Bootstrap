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
//! | helper reaching the actor | `trait FooOps<T>` + `impl FooOps<Foo>` |
//! | helper reaching nothing | a plain module-level `fn`                  |
//! | *(compiler adds)*       | `impl Actor<Foo>` — `start`/`stop` — and |
//! |                         | `impl Spawn<Foo>` — the one spawn law    |
//!
//! Receiver passing is the trait `receiver-first` the compiler already has
//! (§2a): a fn takes `c: Foo` iff it transitively touches an actor-scope
//! binding or an ambient binder (`stop`); `spawn` and every `receive` always
//! do. Inside each body, a bare binding `count` becomes `c.count`, `stop()`
//! becomes `Actor::stop(c)`, and an actor-local helper call `tally()` becomes
//! `FooOps::tally(c)` — foreign calls are untouched. Dispatch of every
//! generated impl rides the EXISTING coherence law (one row per
//! `(Trait, TypeArity)`), zero new dispatch kinds. A helper the analysis says
//! takes NO receiver is not a trait method at all: with no `T` in its signature
//! there is nothing for coherence to select on, so it is emitted as a plain
//! module-level fn and called by its bare name.
//!
//! The lifecycle (plan §3a/§4/§5/§8, `desugar/lifecycle.rs`): the generated
//! `ck_start(sup)` acquires record + every mailbox in ONE region, seats the
//! field init, registers the instance under the passed `sup`, and stamps the
//! minted id; `Actor::stop` is the §3a hard kill (deregister by `c.id` + munmap,
//! reaching the base as `c.sup`). The Supervisor IS an ordinary actor (owner
//! topology 2026-07-24) and its address has NO global home: the niladic
//! `Actor::start()` impl is the ROOT doorway (`sup = 0` — nothing above; the
//! Supervisor's register/deregister carry that one degenerate fact as a VALUE),
//! Bootstrap's `Spawn::spawn::<T>(sup)` is the ONE spawn law (the generated
//! `impl Spawn<T>` forwards `h.id` — the root's ref carries its region address
//! as its id), and the word travels as an ordinary value — `sup` through
//! `ck_start`, `c.sup` everywhere the receiver reaches. Child starts rewrite to
//! `Mod::ck_start(c.sup)` (the same law, receiver threaded), sends to
//! `Mod::ck_send_M(c.sup, …)`; a receive-less root's spawn body carries the §3a
//! pump. See `lifecycle.rs` for the staging that remains (the synchronous pump
//! for the tick grain).

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;
use ck_span::Span;
use ck_syntax::{SyntaxChild, SyntaxNode};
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
    /// The generated TYPE seats (the checker-visible half of the channel,
    /// `ck_types::SeatTypes`): a routing expression whose value IS a record's
    /// base word, typed as the `TypeRef` written elsewhere on this page — the
    /// enqueue hand-off (`m` seated `usize`) and the dispatch delivery (`mp`
    /// seated at the receive row's message type).
    pub type_seats: Vec<TypeSeat>,
    /// The generated WIDTH seats (`ck_lower::SeatFacts::width`): a `0::usize`
    /// placeholder the lowering rewrites to the ABI byte width of the type at
    /// `type_ref` — the slot sizing surface text cannot spell.
    pub width_seats: Vec<WidthSeat>,
    /// One entry per `receive` slot of every actor this page expanded, in
    /// generation order — the mailbox the expansion reserved for it. The
    /// driver's arena sizing reads the SAME `concurrency` the emitted text was
    /// sized from (`ck_types::Mailbox`), so the slot count has exactly one
    /// source: the clause the author wrote.
    pub mailboxes: Vec<MailboxSpec>,
    /// Which of [`src`](Self::src) the expansion wrote, and which of *that* the
    /// author had written — see [`Expansions`].
    pub expansions: Expansions,
    /// Every `<target>.send(<payload>)` the rewrite recognized on this page —
    /// **E0736**'s raw material, settled once the whole closure has loaded
    /// (see [`SendSite`]).
    pub send_sites: Vec<SendSite>,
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

/// One generated expression compiler-seated at the TYPE written at
/// `type_ref` on the SAME page (never a name probe) — the checker-visible
/// "the record IS its base word" identity: the enqueue's `m` (a message-typed
/// parameter seated `usize`, its value the frame base the copy loop reads)
/// and the dispatch's `mp` (the ring block's payload address seated at the
/// receive row's message type, so coherence selects the row and codegen
/// passes the word as the by-ref record base).
#[derive(Debug, Clone, Copy)]
pub struct TypeSeat {
    /// The seated expression's byte range (`m` / `mp` at its use).
    pub expr: (usize, usize),
    /// The byte range of the `TypeRef` the expression is seated at (a generated
    /// parameter annotation on this page: `m: Msg` / `src: usize`).
    pub type_ref: (usize, usize),
}

/// One generated `0::usize` placeholder the LOWERING rewrites to the ABI byte
/// width of the type at `type_ref` — the message-record block sizing
/// (`sizeof` is the arena-footprint fold and refuses a String-bearing record,
/// so the value width rides the mark channel instead).
#[derive(Debug, Clone, Copy)]
pub struct WidthSeat {
    /// The placeholder's byte range (the `0::usize` literal).
    pub expr: (usize, usize),
    /// The byte range of the `TypeRef` whose ABI width the placeholder takes.
    pub type_ref: (usize, usize),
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
    let roster = variant_parents(src, tree);
    let mut cursor = 0usize;
    for actor in actors {
        let start = actor.span.start.to_usize();
        let end = actor.span.end.to_usize();
        out.push_str(&src[cursor..start]);
        if let Some(name) = first_ident(src, actor) {
            actor_names.push(name.to_owned());
        }
        let expansion_start = out.len();
        expand_actor(src, actor, &roster, &mut out, &mut diagnostics, &mut marks);
        marks.expansions.blocks.push((expansion_start, out.len()));
        cursor = end;
    }
    out.push_str(&src[cursor..]);
    Some(DesugaredModule {
        src: out,
        diagnostics,
        actor_names,
        seats: marks.seats,
        releases: marks.releases,
        type_seats: marks.type_seats,
        width_seats: marks.width_seats,
        mailboxes: marks.mailboxes,
        expansions: marks.expansions,
        send_sites: marks.send_sites,
    })
}

/// The two span-keyed mark lists the generated lifecycle text carries into
/// lowering (`ck_lower::lower::seats` — the sanctioned synthesis channel):
/// the region seats (the record IS the region) and the arg-0 base rewrites.
#[derive(Default)]
pub(crate) struct Marks {
    pub(crate) seats: Vec<RegionSeat>,
    pub(crate) releases: Vec<ReleaseSeat>,
    pub(crate) type_seats: Vec<TypeSeat>,
    pub(crate) width_seats: Vec<WidthSeat>,
    pub(crate) mailboxes: Vec<MailboxSpec>,
    pub(crate) expansions: Expansions,
    pub(crate) send_sites: Vec<SendSite>,
}

impl Marks {
    /// Write the name token of a fn the AUTHOR wrote, and record where it
    /// landed. Called at the three sites that carry a user-written fn into the
    /// expansion (`spawn`, each `receive`, each helper); every other `fn` the
    /// expansion emits is the compiler's own and stays unmarked.
    ///
    /// The name is written *here* rather than marked afterwards so the range
    /// cannot drift from the text — the mark and the bytes are one statement.
    pub(crate) fn authored_fn(&mut self, out: &mut String, name: &str) {
        let start = out.len();
        out.push_str(name);
        self.expansions.authored_fns.push((start, out.len()));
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
    /// The `<…>` argument's own span — E0737's anchor (a duplicate `receive`
    /// for the same message type points here, never at the whole slot).
    msg_span: Span,
    /// The declared `concurrency N` — how many slots this receive's mailbox
    /// reserves ([`DEFAULT_CONCURRENCY`] when the slot wrote no clause).
    concurrency: u64,
    /// The message binder as a typed parameter (`m: Inc`).
    binder_text: String,
    /// The binder's bound name (`m`), for the body's shadow scope.
    binder_name: Option<String>,
    /// `-> Ret effect E` (a `-> Unit` is prepended when the slot wrote none).
    tail_text: String,
    body: Option<&'a SyntaxNode>,
}

fn receive_parts<'a>(
    src: &'a str,
    node: &'a SyntaxNode,
    diags: &mut Vec<Diagnostic>,
) -> Option<ReceiveParts<'a>> {
    let generics = child_node_of(node, SyntaxKind::GenericArgs)?;
    let msg_span = generics.span;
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
            SyntaxKind::GenericArgs
                | SyntaxKind::Block
                | SyntaxKind::ReturnType
                | SyntaxKind::EffectClause
                | SyntaxKind::ConcurrencyClause
        )
    });
    let concurrency = read_concurrency(src, node, diags);
    // The binder becomes an ordinary typed parameter. A `m: Inc` type-assert
    // binder carries its text; a bare `m` takes the `<M>` argument as its type;
    // `_` (or a parser-recovered slot) binds a fresh `m`.
    let mut binder_name = None;
    let binder_text = match pattern {
        Some(p)
            if matches!(
                p.kind,
                SyntaxKind::TypeAssertPattern | SyntaxKind::IdentPattern
            ) =>
        {
            // The binder becomes the generated `fn receive` PARAMETER, so it must
            // be a plain binder (E0312 — `sole_binder`). On the error the slot is
            // still generated with the fresh-`m` fallback, so ONE honest
            // diagnostic replaces the parse cascade the spliced pattern caused.
            if let Some(name) = sole_binder(src, p) {
                let text = if p.kind == SyntaxKind::TypeAssertPattern {
                    node_text(src, p).to_owned()
                } else {
                    format!("{name}: {msg_text}")
                };
                binder_name = Some(name);
                text
            } else {
                diags.push(destructuring_binder_error(
                    "a `receive` slot's message binder",
                    "`fn receive<M>(<name>: M)` — the binder becomes the generated receive \
                     fn's parameter",
                    p,
                ));
                format!("m: {msg_text}")
            }
        }
        _ => format!("m: {msg_text}"),
    };
    let tail_text = {
        let rparen = child_token_span(node, SyntaxKind::RParen);
        // The tail the generated `fn receive` carries VERBATIM stops at the
        // `concurrency` clause: that clause is slot METADATA read here, not part
        // of the method's signature — copying it onto an ordinary `fn` would
        // spell a keyword the fn grammar has no production for.
        let tail_end = child_node_of(node, SyntaxKind::ConcurrencyClause)
            .map(|c| c.span.start.to_usize())
            .or_else(|| body.map(|b| b.span.start.to_usize()));
        let raw = match (rparen, tail_end) {
            (Some(r), Some(end)) => src[r.end.to_usize()..end].trim(),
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
        msg_span,
        concurrency,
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
    roster: &std::collections::HashMap<String, String>,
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
    let mut receives: Vec<ReceiveParts<'_>> = child_nodes(actor)
        .filter(|n| n.kind == SyntaxKind::ReceiveSlot)
        .filter_map(|n| receive_parts(src, n, diags))
        .collect();
    // A SINGLE-SEGMENT message type naming a page-local `data` variant is
    // generated at its FULL `Parent::Variant` path — the docs/types.md
    // type-position law ("refer to a variant by its full path anywhere a
    // type is expected"); a bare variant name lifts to nothing. Purely
    // structural, page-local (the roster is the page's own `data` decls).
    for r in &mut receives {
        if !r.msg_text.contains("::")
            && let Some(parent) = roster.get(&r.msg_text)
        {
            r.msg_text = format!("{parent}::{}", r.msg_text);
            let binder = r.binder_name.as_deref().unwrap_or("m");
            r.binder_text = format!("{binder}: {}", r.msg_text);
        }
    }
    check_duplicate_receives(&name, &mut receives, diags);

    let cx = TouchCx::analyze(src, &name, &bindings, &helpers, spawn.as_ref(), &receives);

    emit_record(&name, &bindings, out);
    let body = spawn_body(src, spawn.as_ref(), &cx, diags, receives.is_empty(), marks);
    emit_spawn_impl(&name, spawn.as_ref().zip(body), out, marks);
    emit_helper_trait(src, &name, &helpers, &cx, out, diags, marks);
    for r in &receives {
        let body = cx.rewrite_body(
            src,
            r.body,
            "",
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
        let _ = write!(
            out,
            "(c: {name}, {binder}) {tail} ",
            binder = r.binder_text,
            tail = r.tail_text,
        );
        out.push_str(&body);
        out.push_str("\n}\n\n");
    }
    lifecycle::emit_runtime_fns(&name, &bindings, &receives, out, marks);
    let concurrencies: Vec<u64> = receives.iter().map(|r| r.concurrency).collect();
    lifecycle::emit_actor_impl(&name, &bindings, &concurrencies, out, marks);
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
                } else if parts.name == "despawn" {
                    // The `despawn` lifecycle slot has NO §2a desugar target:
                    // nothing generated calls it. Left alone it became an
                    // ordinary helper — declared, expanded, never reached — so a
                    // program that put its cleanup there did no cleanup and said
                    // nothing. Refuse it rather than keep that promise unkept.
                    diags.push(Diagnostic::error(
                        "E0314",
                        "the `despawn` lifecycle slot is not implemented — nothing calls it, so \
                         this body would never run. Put the work at the end of the life it \
                         belongs to (beside the `stop()` that ends this actor) until `despawn` \
                         has a home to run from"
                            .to_owned(),
                        node.span,
                    ));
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
/// appends the `id` header AND the `sup` field — the Supervisor registry base
/// (plan §4), stored at `ck_start` and reached thereafter as `c.sup` (no global
/// cell). The mailboxes — one per `receive` fn — lie directly BEHIND the record
/// inside the actor's one region (`lifecycle::ck_mbbytes` past `sizeof::<T>()`
/// — one mmap, one free), so the record itself stays the bindings + header.
fn emit_record(name: &str, bindings: &[Binding], out: &mut String) {
    let _ = writeln!(
        out,
        "// §2a desugar of `actor {name}` (generated at load — plan_actor_state.md §2a).\n\
         record {name} {{\n  id: ActorId,\n  sup: usize,"
    );
    for b in bindings {
        let _ = writeln!(out, "  {} = {},", b.field_text, b.init_text);
    }
    out.push_str("}\n\n");
}

/// The user spawn's rewritten body, or `None` when the actor declares no
/// `spawn`. A **receive-less** actor is the driver seat, so its body
/// additionally carries the §3a registry pump (`lifecycle::build_pump`),
/// spliced in before the closing brace.
///
/// The pump and `stop()` do not compose (E0313). The pump is appended AFTER
/// the user's body and reads the receiver — `Supervisor::live(c.sup)` — while
/// `stop` is the §3a hard kill that `munmap`s the region `c` IS. A
/// receive-less actor has exactly one entry, `spawn`, so any `stop` it reaches
/// runs strictly before the appended pump: the pair is a use-after-free by
/// construction, not by interleaving. Refuse it here rather than emit it (the
/// pump itself is scheduled for deletion — the per-actor `Floor::tick` law).
fn spawn_body(
    src: &str,
    spawn: Option<&FnParts<'_>>,
    cx: &TouchCx,
    diags: &mut Vec<Diagnostic>,
    receiveless: bool,
    marks: &mut Marks,
) -> Option<String> {
    let parts = spawn?;
    let mut body = cx.rewrite_body(
        src,
        parts.body,
        parts.params_text,
        None,
        diags,
        &mut marks.send_sites,
    );
    if let Some(p) = receiveless
        .then(|| lifecycle::build_pump(src, parts.body, diags))
        .flatten()
    {
        if let Some(at) = cx.reaches_stop(src, parts.body) {
            diags.push(Diagnostic::error(
                "E0313",
                "a receive-less actor that starts child actors may not also `stop()` itself — \
                 the compiler appends the registry drain pump after this `spawn` body, and it \
                 reads the receiver (`c.sup`) that `stop` has already freed. Let this `spawn` \
                 return without stopping (the pump ends when the registry empties), or move the \
                 child-starting into an actor that does not stop itself"
                    .to_owned(),
                at,
            ));
        } else if let Some(close) = body.rfind('}') {
            body.insert_str(close, &p);
        }
    }
    Some(body)
}

/// The user spawn → `impl ActorSpawn<Foo>` (an empty one is generated for a
/// spawn-less actor so `Actor::start`'s `ActorSpawn::spawn(c)` resolves).
fn emit_spawn_impl(
    name: &str,
    spawn: Option<(&FnParts<'_>, String)>,
    out: &mut String,
    marks: &mut Marks,
) {
    let _ = writeln!(out, "impl ActorSpawn<{name}> {{");
    match spawn {
        Some((parts, body)) => {
            let params = join_receiver(&format!("c: {name}"), parts.params_text);
            out.push_str("  fn ");
            marks.authored_fn(out, "spawn");
            let _ = write!(out, "({params}) {} ", parts.tail_text);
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
fn emit_helper_trait(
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
            parts.params_text,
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
        let params = join_trailing_receiver(&format!("c: {name}"), parts.params_text);
        let body = cx.rewrite_body(
            src,
            parts.body,
            parts.params_text,
            None,
            diags,
            &mut marks.send_sites,
        );
        out.push_str("  fn ");
        marks.authored_fn(out, &parts.name);
        let _ = write!(out, "({params}) {} ", parts.tail_text);
        out.push_str(&body);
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
        // The pattern becomes a FIELD of the desugared state record, so it must
        // be a plain binder: a destructuring pattern would splice its whole text
        // into the record (E0312 — `sole_binder`).
        let Some(name) = sole_binder(src, pattern) else {
            diags.push(destructuring_binder_error(
                "an actor-scope `let mut` binding",
                "`let mut <name>: T = <init>;` — the binder becomes a field of the actor's \
                 state record",
                pattern,
            ));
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

/// The page-local `data` roster: variant name → parent `data` name, read
/// structurally off the page CST (raw nodes, the desugar's own access style).
/// The single-segment message-type qualifier above consults it; a page with
/// no `data` declarations yields an empty map.
fn variant_parents(src: &str, tree: &SyntaxNode) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for decl in child_nodes(tree).filter(|n| n.kind == SyntaxKind::DataDecl) {
        let Some(parent) = first_ident(src, decl) else {
            continue;
        };
        for variant in child_nodes(decl).filter(|n| n.kind == SyntaxKind::DataVariant) {
            if let Some(v) = first_ident(src, variant) {
                out.insert(v.to_owned(), parent.to_owned());
            }
        }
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

#[path = "desugar/cst.rs"]
mod cst;
// Re-exported at the parent so `rewrite.rs` and `lifecycle.rs` keep reaching for
// `super::child_nodes` — the split is a file boundary, not an API change.
use cst::{
    bare_path_ident, child_node_of, child_nodes, child_token_span, destructuring_binder_error,
    first_ident, has_child_token, node_text, path_head_ident, pattern_binders, sole_binder,
};

#[path = "desugar/rewrite.rs"]
mod rewrite;
use rewrite::TouchCx;

#[path = "desugar/expansions.rs"]
mod expansions;
pub use expansions::Expansions;

#[path = "desugar/lifecycle.rs"]
mod lifecycle;

#[path = "desugar/mailbox.rs"]
mod mailbox;
pub use mailbox::MailboxSpec;
use mailbox::read_concurrency;

#[path = "desugar/checks.rs"]
mod checks;
pub use checks::SendSite;
use checks::check_duplicate_receives;

#[cfg(test)]
#[path = "desugar/tests.rs"]
mod tests;
