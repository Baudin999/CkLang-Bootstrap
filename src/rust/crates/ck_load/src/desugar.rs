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
//! | `fn despawn`            | `fn ck_despawn(c: Foo)`, run by `stop`   |
//! | *(compiler adds)*       | `impl Actor<Foo>` — `start`/`stop` — and |
//! |                         | `impl Spawn<Foo>` — the one spawn law,   |
//! |                         | plus the per-actor drive (`drive.rs`)    |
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
//! `Mod::ck_send_M(c.sup, …)`. NOTHING is appended to a user body: every actor
//! with a receive set registers ONE `Floor::tick` in its own `ck_start` and
//! drains its OWN mailboxes (owner decision D4 — `desugar/drive.rs`), which is
//! what makes a grandchild identical to a child, and the author's `despawn`
//! runs from the generated `stop` before anything is released.

use ck_diag::Diagnostic;
use ck_lex::SyntaxKind;
use ck_span::Span;
use ck_syntax::SyntaxNode;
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
    /// Generated actor RECEIVER binders (`c` in `c: Foo`), the one kind of
    /// parameter the checker admits as a `with mut` root (ruling R16).
    pub receivers: Vec<(usize, usize)>,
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
    /// Every `actor Name provides Effect` this page expanded — see
    /// [`ActorProvides`]. The desugared tree keeps no trace of the clause (the
    /// `actor` keyword is gone and the record carries no header), so this is
    /// the only record that the binding was ever written, exactly as
    /// [`Self::actor_names`] is for the keyword itself.
    pub actor_provides: Vec<ActorProvides>,
    /// The actors on this page that declare a `receive` set, and therefore
    /// REGISTER when they start — the fact `crate::program::Roster` takes as
    /// its `registered` input (a transient start consumes no instance id).
    pub registered_actors: Vec<String>,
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
///
/// `roster_paths` is what `instances` DECLARES — every `Module::Actor` path
/// with at least one instance (`crate::program::Roster`). An actor named there
/// that also registers is PLACED (owner ruling #43): its region is a field of
/// the program plex, so it lives for the program's life and its hard kill is a
/// deregistration with nothing to release (owner ruling #17 — "if an actor CAN
/// start, its memory already exists"). Empty on every closure whose roster
/// declares nothing, which is byte-identical to the pre-placement path.
#[must_use]
pub fn desugar_actors(
    src: &str,
    tree: &SyntaxNode,
    tick_ns: u64,
    roster_paths: &[String],
) -> Option<DesugaredModule> {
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
    let module = child_nodes(tree)
        .find_map(ck_syntax::ModuleHeader::from_node)
        .and_then(|h| h.name().map(|n| n.text(src).to_owned()));
    let mut cursor = 0usize;
    for actor in actors {
        let start = actor.span.start.to_usize();
        let end = actor.span.end.to_usize();
        out.push_str(&src[cursor..start]);
        if let Some(name) = first_ident(src, actor) {
            actor_names.push(name.to_owned());
        }
        let expansion_start = out.len();
        expand_actor(
            src,
            actor,
            &roster,
            (tick_ns, module.as_deref(), roster_paths),
            &mut out,
            &mut diagnostics,
            &mut marks,
        );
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
        receivers: marks.receivers,
        mailboxes: marks.mailboxes,
        expansions: marks.expansions,
        send_sites: marks.send_sites,
        actor_provides: marks.actor_provides,
        registered_actors: marks.registered_actors,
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
    pub(crate) receivers: Vec<(usize, usize)>,
    pub(crate) mailboxes: Vec<MailboxSpec>,
    pub(crate) expansions: Expansions,
    pub(crate) send_sites: Vec<SendSite>,
    pub(crate) actor_provides: Vec<ActorProvides>,
    pub(crate) registered_actors: Vec<String>,
}

impl Marks {
    /// Write the name token of a fn the AUTHOR wrote, and record where it
    /// landed. Called at the four sites that carry a user-written fn into the
    /// expansion (`spawn`, `despawn`, each `receive`, each helper); every other `fn` the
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
    /// Spliced VERBATIM into generated signatures — never read into.
    params_text: &'a str,
    /// The parameter list's bound NAMES, in order — a forwarder declares the
    /// op's own parameters and then passes them on, and a body's shadow scope
    /// is seeded from them. Read off the `Param` nodes `ck_parser` already
    /// produced, which is the whole point: `Tuple<u8, usize>`'s comma and
    /// `(| a: u8, b: usize |)`'s colon are boundaries the parser settled before
    /// this text existed, so nothing re-decides them and there is no second,
    /// weaker grammar to keep in step with the first.
    param_names: Vec<&'a str>,
    /// The `-> Ret` text, or `-> Unit` when omitted.
    ret_text: String,
    /// Everything between the param list and the body (`-> Ret effect E`),
    /// carried verbatim onto the impl method.
    tail_text: String,
    /// Whether the fn wrote an `effect` clause — its own DIRECT row
    /// (docs/effect-rows.md). One half of the D6 purity tier (`desugar::tier`).
    declares_effect: bool,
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
    // One `Param` node per written slot, its first direct `Ident` token the
    // bound name (`ck_parser::parse_param` starts the node ON it). A slot the
    // parser could not read is a parse ERROR, and the desugar runs only over a
    // cleanly parsed page (`loader.rs`), so nothing malformed arrives here.
    let param_names = params
        .into_iter()
        .flat_map(child_nodes)
        .filter(|n| n.kind == SyntaxKind::Param)
        .filter_map(|p| first_ident(src, p))
        .collect();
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
        param_names,
        ret_text,
        tail_text,
        declares_effect: !ck_syntax::effect_row_of(node).is_empty(),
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
    /// Whether the slot wrote an `effect` clause — its own DIRECT row
    /// (docs/effect-rows.md), one half of the D6 purity tier.
    declares_effect: bool,
    /// The handler's derived purity tier (D6, [`tier::receive_tier`]). Settled
    /// in [`expand_actor`] once the receiver analysis has run — `Mutating`
    /// until then, which is the conservative floor and today's uniform
    /// dispatch, so an unclassified slot can never READ as more permissive
    /// than it is.
    tier: ReceiveTier,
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
        declares_effect: !ck_syntax::effect_row_of(node).is_empty(),
        tier: ReceiveTier::Mutating,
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
    page: (u64, Option<&str>, &[String]),
    out: &mut String,
    diags: &mut Vec<Diagnostic>,
    marks: &mut Marks,
) {
    let (tick_ns, module, roster_paths) = page;
    let Some(name) = first_ident(src, actor).map(str::to_owned) else {
        // A nameless actor was already parser-diagnosed; drop the block.
        return;
    };
    // `actor Name provides Effect` — record the binding before the keyword is
    // expanded away. The clause contributes NOTHING to the emitted text (the
    // provider binding is a fact about the module, not a declaration the
    // record needs), so this side-table is the only place it survives.
    let provides = ck_syntax::ActorDecl::from_node(actor)
        .and_then(|a| a.provides())
        .map(|e| e.text(src).to_owned());
    let bindings = collect_bindings(src, actor, diags);
    let Members {
        spawn,
        despawn,
        helpers,
    } = collect_fn_members(src, actor, diags);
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

    let cx = TouchCx::analyze(src, &name, &bindings, &helpers);
    // T15/D6: the SAME analysis, no longer overridden for the receive set. It
    // settles metadata only — a `receive` is emitted with the receiver whatever
    // its tier, because `c: T` IS the dispatch ABI (`tier.rs`).
    for r in &mut receives {
        r.tier = tier::receive_tier(&cx, src, r);
    }

    let registered = !receives.is_empty();
    if registered {
        marks.registered_actors.push(name.clone());
    }
    // PLACED (owner ruling #43): the program declares this actor, and it
    // registers — so its region is a field of the program plex, acquired by
    // nothing and released by nothing.
    let placed = registered
        && module.is_some_and(|m| {
            let path = format!("{m}::{name}");
            roster_paths.contains(&path)
        });
    let record_span = emit_record(&name, &bindings, out);
    let body = slot_body(src, spawn.as_ref(), &cx, diags, marks);
    members::emit_spawn_impl(&name, spawn.as_ref().zip(body), out, marks);
    let despawn_body = slot_body(src, despawn.as_ref(), &cx, diags, marks);
    kill::emit_despawn_fn(&name, despawn.as_ref().zip(despawn_body), out, marks);
    members::emit_helper_trait(src, &name, &helpers, &cx, out, diags, marks);
    // The provider CALL SURFACE (owner ruling #37(b)): a state-reaching handler
    // of a provider actor gets a module-scope forwarder that resolves the
    // instance and calls it, so the provider table has an operation to bind.
    if let Some(effect) = provides {
        forward::provide(
            (&name, effect, record_span, registered),
            &bindings,
            &helpers,
            &cx,
            out,
            marks,
        );
    }
    members::emit_receive_impls(src, &name, &receives, &cx, out, diags, marks);
    lifecycle::emit_runtime_fns(&name, &bindings, &receives, out, marks);
    drive::emit_drive_fns(&name, !receives.is_empty(), tick_ns, out);
    let concurrencies: Vec<u64> = receives.iter().map(|r| r.concurrency).collect();
    lifecycle::emit_actor_impl(&name, &bindings, (&concurrencies, placed), out, marks);
}

/// The fn-shaped members the §2a desugar recognizes by name, split out of the
/// actor block: the two lifecycle slots and everything else.
struct Members<'a> {
    /// `fn spawn` — the user initializer (`impl ActorSpawn<T>`).
    spawn: Option<FnParts<'a>>,
    /// `fn despawn` — the user finalizer, run by the generated `Actor::stop`
    /// before anything is released (`plan_actor.md` §1b).
    despawn: Option<FnParts<'a>>,
    /// Every other `fn`: a per-actor `Ops` method or a plain module fn.
    helpers: Vec<(FnParts<'a>, &'a SyntaxNode)>,
}

/// Collect the actor's fn-shaped members: the two lifecycle slots recognized by
/// NAME (`plan_actor.md` §2 — `despawn` is an ordinary `fn`, not a keyword),
/// E0306 on a duplicate of either, keep-first; and the helper fns. Refuse the
/// members the §2a desugar has no target for (actor consts, bodied test blocks).
fn collect_fn_members<'a>(
    src: &'a str,
    actor: &'a SyntaxNode,
    diags: &mut Vec<Diagnostic>,
) -> Members<'a> {
    let mut spawn: Option<FnParts<'_>> = None;
    let mut despawn: Option<FnParts<'_>> = None;
    let mut helpers: Vec<(FnParts<'_>, &SyntaxNode)> = Vec::new();
    for node in child_nodes(actor) {
        match node.kind {
            SyntaxKind::FnDecl => {
                let Some(parts) = fn_parts(src, node) else {
                    continue;
                };
                let slot = match parts.name.as_str() {
                    "spawn" => Some(&mut spawn),
                    "despawn" => Some(&mut despawn),
                    _ => None,
                };
                if let Some(slot) = slot {
                    if slot.is_some() {
                        diags.push(Diagnostic::error(
                            "E0306",
                            format!(
                                "duplicate `{}` — an actor declares at most one `fn {}`",
                                parts.name, parts.name
                            ),
                            node.span,
                        ));
                        continue;
                    }
                    *slot = Some(parts);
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
    Members {
        spawn,
        despawn,
        helpers,
    }
}

/// The record: bindings → fields, initializers → defaults; the compiler appends
/// THREE header fields — `id`, `sup` (the Supervisor registry base, plan §4,
/// stored at `ck_start` and reached thereafter as `c.sup`, no global cell) and
/// `tick` (the drive's registration receipt, `plan_actor.md` §1b's
/// `state { tickHandle: Handle }` — armed at the end of `ck_start`, torn down
/// in the generated `stop`). The mailboxes — one per `receive` fn — lie
/// directly BEHIND the record inside the actor's one region
/// (`lifecycle::ck_mbbytes` past `sizeof::<T>()` — one mmap, one free), so the
/// record itself stays the bindings + header.
///
/// The header is UNIFORM: a receive-less actor carries the `tick` word too and
/// leaves it the zero its fresh mapping came with. Making the field conditional
/// would make the record layout depend on the receive set, and `Supervisor.ck`
/// addresses its own state by that layout's byte offsets.
fn emit_record(name: &str, bindings: &[Binding], out: &mut String) -> (usize, usize) {
    let _ = writeln!(
        out,
        "// §2a desugar of `actor {name}` (generated at load — plan_actor_state.md §2a)."
    );
    out.push_str("record ");
    let name_at = (out.len(), out.len() + name.len());
    let _ = writeln!(
        out,
        "{name} {{\n  id: ActorId,\n  sup: usize,\n  tick: TickHandle,"
    );
    for b in bindings {
        let _ = writeln!(out, "  {} = {},", b.field_text, b.init_text);
    }
    out.push_str("}\n\n");
    name_at
}

/// One lifecycle slot's rewritten body (`spawn` / `despawn`), or `None` when
/// the actor declares no such slot.
///
/// **Nothing is appended to it.** The receive-less root's registry pump — the
/// `while<1024>` block over the registry's live count that this used to splice in
/// before the closing brace — is gone, and with it the E0313 refusal that
/// existed because generated code reading `c.sup` could not compose with a
/// `stop()` that had already freed the region `c` IS. Every actor now drives
/// itself off its own `Floor::tick` (`desugar/drive.rs`, owner decision D4), so
/// there is no appended text, no receiver read after the author's last
/// statement, and no pair to refuse.
fn slot_body(
    src: &str,
    slot: Option<&FnParts<'_>>,
    cx: &TouchCx,
    diags: &mut Vec<Diagnostic>,
    marks: &mut Marks,
) -> Option<String> {
    let parts = slot?;
    Some(cx.rewrite_body(
        src,
        parts.body,
        &parts.param_names,
        None,
        diags,
        &mut marks.send_sites,
    ))
}

/// The boot expansion — `Program::boot(cell)` becomes the declared instance
/// roster (owner ruling #34). Keyed on the written call, never on a module
/// name; see the module docs for the opt-in deletion law.
#[path = "desugar/boot.rs"]
pub(crate) mod boot;

/// The kill half of the generated lifecycle — the two ways an actor ends, and
/// why a PLACED instance has nothing to release (owner rulings #17/#43).
#[path = "desugar/kill.rs"]
mod kill;
pub use boot::PlexSeat;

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

#[path = "desugar/tier.rs"]
mod tier;
pub use tier::ReceiveTier;

#[path = "desugar/expansions.rs"]
mod expansions;

/// The actor-provider binding an `actor … provides …` head recorded — split
/// out for the R3 file-LoC cap, exactly as `expansions` is.
mod provides;
pub use expansions::Expansions;
pub use provides::{ActorProvides, ReceiverOp};

/// The fn-shaped members' expansion (`spawn`, the helpers) — split out for the
/// R3 file-LoC cap this file sat exactly at.
mod members;

/// The provider call surface — a forwarder per state-reaching handler of a
/// provider actor (owner ruling #37(b)).
mod forward;

#[path = "desugar/msg_name.rs"]
pub(crate) mod msg_name;

#[path = "desugar/lifecycle.rs"]
mod lifecycle;

#[path = "desugar/drive.rs"]
mod drive;

#[path = "desugar/parts.rs"]
mod parts;
pub use drive::{DEFAULT_TICK_INTERVAL_NS, MIN_TICK_INTERVAL_NS};
use parts::{collect_bindings, variant_parents};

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

#[cfg(test)]
#[path = "desugar/forward_tests.rs"]
mod forward_tests;
