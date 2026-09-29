//! The **`LiteralClaims` settle pass** (`plan_literals` §5, slice 8c) — the
//! sibling of `maps::build_variant_tags`, one rung up: it walks every
//! `impl Literal<T>` claim in the app-owned closure and settles, per claim, the
//! `(markers, pattern, from_literal FnId, claimed type)` fact table the lexer /
//! checker / lower stages read (this slice consumes only the checker half).
//!
//! Two things it does that no other pass can:
//!
//! - **Marker uniqueness / presence** (`plan_literals` §6·1/§6·3): one marker
//!   claimed by two DIFFERENT types is **E0754**; a claim with no marker at all
//!   is **E0755**. Same-type dual markers (`$` and `USD` → `Money<USD>`) are
//!   legal — the key is the marker string, scoped by the claimed type's written
//!   form.
//! - **Capture synthesis** — the FIRST production consumption of the CkLang
//!   matcher: it runs `LiteralDSL::capture_shape` over each claim's pattern
//!   THROUGH THE BOUNDED EVALUATOR (`crate::matcher_eval`), turns the emitted
//!   tag sequence + the pattern's `<name: …>` capture names into a synthesized
//!   `Captures` record type, and hands it to the impl-vs-trait conformance check
//!   (`ck_types::check_impl_conformance`) as the per-claim stand-in for trait
//!   `Literal`'s `Captures` placeholder. No literal/marker content lives in Rust
//!   — the markers and capture names are BYTES read off the source, the tags
//!   come from the CkLang matcher; this module holds only the generic mechanism.
//!
//! A claim-bearing impl is identified structurally — an `impl` block that
//! carries `const` members — never by matching the trait name `Literal`. Which
//! const holds the markers vs. the pattern is likewise read from the
//! initializer's SHAPE (a list of positioned-marker constructors vs. a backtick
//! pattern literal), not from the const's name.

// The evaluator/region API works in a bounded u64 address / i64 value domain;
// the small pattern lengths and capture counts here never approach the cast
// boundaries. Allowed module-wide with this justification (global rule 4).
#![allow(clippy::cast_possible_wrap, clippy::cast_sign_loss)]

use std::collections::HashMap;
use std::path::Path;

use ck_diag::Diagnostic;
use ck_hir::{FnId, Interner, ItemRef, ModuleScope, TypeId};
use ck_load::{DiskFs, LoadedKind, LoadedProject, load_project};
use ck_resolve::{FileRole, LinkedProject, ModuleFile, link_project};
use ck_span::Span;
use ck_syntax::{
    CallExpr, DeclHead, ImplDecl, ListExpr, LiteralExpr, PathExpr, SyntaxChild, SyntaxKind,
    SyntaxNode, child_nodes,
};
use ck_types::{BoundedEvaluator, Ty, Value, char_ty, default_float_ty, default_int_ty};

use crate::matcher_eval::{MatcherHarness, build_matcher_harness};

/// One positioned marker of a claim — `Marker::Prefix("#")` → `("Prefix", "#")`.
/// The `position` is the constructor's variant name (read off the path), the
/// `text` its string payload; both are source bytes, never a Rust table.
pub struct MarkerSpec {
    /// The marker constructor's variant name (`Prefix` / `Suffix` / `Embedded`)
    /// — read off the source; consumed by the lexer slice's dispatch.
    pub position: String,
    pub text: String,
    pub span: Span,
}

/// One settled `impl Literal<T>` claim.
pub struct LiteralClaim {
    /// The claimed type's WRITTEN form (`Money<USD>`) — the marker-uniqueness
    /// scope key and the display name. The written form distinguishes
    /// `Money<USD>` from `Money<EUR>` (whose head `TypeId` is the same `Money`).
    pub type_key: String,
    /// The claimed type's head `TypeId`, best-effort (for inspection / the lexer
    /// slice); `None` if the head does not resolve.
    pub type_id: Option<TypeId>,
    /// The `FnId`s of the impl's fold methods (`from_literal`) — the conformance
    /// substitution keys.
    pub fold_fns: Vec<FnId>,
    pub markers: Vec<MarkerSpec>,
    pub pattern: String,
    /// The impl head span — where a no-marker (E0755) diagnostic points.
    pub head_span: Span,
    /// The synthesized captures record (`(| rgb: Int, a: … |)`), if
    /// `capture_shape` ran (needs the matcher harness).
    pub captures: Option<Ty>,
}

/// The settled claim table: the per-claim facts plus the fold-`FnId` → synthesized
/// captures record map the conformance check substitutes for the `Captures`
/// placeholder.
pub struct LiteralClaimTable {
    claims: Vec<LiteralClaim>,
    captures_by_fn: HashMap<FnId, Ty>,
}

impl LiteralClaimTable {
    /// The empty table — the single-file path and any closure with no claims.
    pub(crate) fn empty() -> Self {
        Self {
            claims: Vec::new(),
            captures_by_fn: HashMap::new(),
        }
    }

    /// Assemble a table from already-extracted claims and their synthesized
    /// captures map — the entry the unified builder ([`crate::matcher_eval::build_matcher_and_claims`])
    /// uses so the claims' fold `FnId`s and the harness provider share ONE
    /// interner (debt #72). `settle_literal_claims` builds its own via the
    /// closure interner for conformance; this is the harness-interner twin the
    /// fold drives.
    #[must_use]
    pub(crate) fn from_parts(claims: Vec<LiteralClaim>, captures_by_fn: HashMap<FnId, Ty>) -> Self {
        Self {
            claims,
            captures_by_fn,
        }
    }

    /// The settled claims, in discovery order (inspectable by the settle-pass
    /// test + the lexer slice).
    #[must_use]
    pub fn claims(&self) -> &[LiteralClaim] {
        &self.claims
    }

    /// The fold-`FnId` → synthesized captures record map handed to
    /// [`ck_types::check_impl_conformance`].
    pub(crate) fn captures_by_fn(&self) -> &HashMap<FnId, Ty> {
        &self.captures_by_fn
    }
}

/// Load, link, and settle the `LiteralClaims` table for the freestanding closure
/// rooted at `root` (its own stdlib) — the self-contained entry the settle-pass
/// test drives, and the one place the whole extraction + capture-synthesis runs
/// against a real on-disk root without the surrounding compile. Returns the
/// settled table plus the settle-pass diagnostics (marker uniqueness / presence).
#[must_use]
pub fn settle_stdlib_claims(root: &Path) -> (LiteralClaimTable, Vec<Diagnostic>) {
    let fs = DiskFs::new();
    let loaded = load_project(&fs, root, Some(root));
    let mut interner = Interner::new();
    let linked = link_project(
        loaded.module_files().map(|f| ModuleFile {
            tree: &f.tree,
            src: &f.src,
            role: match f.kind {
                LoadedKind::Module { is_header: true } => FileRole::Header,
                _ => FileRole::Impl,
            },
        }),
        &mut interner,
    );
    let mut diags = Vec::new();
    // The self-contained entry has no caller-supplied harness, so it compiles the
    // matcher itself — the one place that build is not a duplicate.
    let harness = build_matcher_harness(root);
    let table = settle_literal_claims(
        &loaded,
        root,
        Some(&harness),
        &linked,
        &mut interner,
        &mut diags,
    );
    (table, diags)
}

/// Settle every `impl Literal<T>` claim in the app-owned closure: extract the
/// facts, run `capture_shape` to synthesize each claim's captures record, and
/// enforce marker uniqueness / presence (diagnostics into `diags`). `harness` is
/// the compiled CkLang matcher (`LiteralDSL.ck`) the synthesis evaluates through;
/// `None` (or a harness with no `capture_shape`) skips synthesis — the claim
/// table still settles and the uniqueness checks still fire, but the captures map
/// is empty (the caller's stdlib-internal E0751s are app-filtered out on the run
/// path).
///
/// The harness is **taken, never built here.** Every caller that supplies one
/// already compiled the stdlib closure to get it ([`crate::load`]'s check path
/// builds it for the exotic-literal lexer); building a second one costs a
/// complete extra load + link + cascade + typecheck of the whole stdlib
/// (~11 ms), for a table the caller is already holding.
pub(crate) fn settle_literal_claims(
    loaded: &LoadedProject,
    app_root: &Path,
    harness: Option<&MatcherHarness>,
    linked: &LinkedProject,
    interner: &mut Interner,
    diags: &mut Vec<Diagnostic>,
) -> LiteralClaimTable {
    let mut claims = extract_claims(loaded, app_root, linked, interner);
    if claims.is_empty() {
        return LiteralClaimTable::empty();
    }
    let mut captures_by_fn = HashMap::new();
    if let Some(harness) = harness {
        for claim in &mut claims {
            let Some(tags) = shape_tags(harness, &claim.pattern) else {
                continue;
            };
            let names = capture_names(&claim.pattern);
            let record = synth_captures(&tags, &names, interner);
            for &fold in &claim.fold_fns {
                captures_by_fn.insert(fold, record.clone());
            }
            claim.captures = Some(record);
        }
    }
    check_marker_rules(&claims, diags);
    LiteralClaimTable {
        claims,
        captures_by_fn,
    }
}

/// Walk every app-owned page's `impl` blocks and extract the claim facts. A
/// claim-bearing impl is one carrying `const` members (only `Literal` impls do);
/// nothing here matches the trait name.
pub(crate) fn extract_claims(
    loaded: &LoadedProject,
    app_root: &Path,
    linked: &LinkedProject,
    interner: &mut Interner,
) -> Vec<LiteralClaim> {
    let mut claims = Vec::new();
    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        let Some(scope) = f
            .module_name()
            .and_then(|m| linked.modules.module(interner.intern(m)))
            .and_then(|m| linked.modules.scope(m))
        else {
            continue;
        };
        for node in child_nodes(&f.tree) {
            let Some(DeclHead::Impl(impl_decl)) = DeclHead::from_node(node) else {
                continue;
            };
            if impl_decl.consts().next().is_none() {
                continue; // not a claim-bearing impl
            }
            if let Some(claim) = extract_one(impl_decl, &f.src, scope, interner) {
                claims.push(claim);
            }
        }
    }
    claims
}

/// Extract one claim-bearing impl's facts. The markers vs. pattern split is by
/// initializer shape: a `ListExpr` is the markers, a backtick `PatternLit`
/// literal is the pattern.
fn extract_one(
    impl_decl: ImplDecl<'_>,
    src: &str,
    scope: &ModuleScope,
    interner: &mut Interner,
) -> Option<LiteralClaim> {
    let head = impl_decl.type_args().next()?;
    let type_key = src[head.node().span.start.to_usize()..head.node().span.end.to_usize()]
        .trim()
        .to_owned();
    let type_id = impl_decl
        .self_type_name()
        .and_then(|n| resolve_type_head(n.text(src), scope, interner));
    let fold_fns = impl_decl
        .methods()
        .filter_map(|m| m.name().and_then(|n| interner.impl_method_fn(n.span)))
        .collect();
    let mut markers = Vec::new();
    let mut pattern = String::new();
    for const_slot in impl_decl.consts() {
        let Some(value) = const_slot.value() else {
            continue;
        };
        if let Some(list) = ListExpr::from_node(value) {
            markers = read_markers(list, src);
        } else if let Some(text) = pattern_literal_text(value, src) {
            pattern = text;
        }
    }
    Some(LiteralClaim {
        type_key,
        type_id,
        fold_fns,
        markers,
        pattern,
        head_span: head.node().span,
        captures: None,
    })
}

/// Resolve a written type head to its `TypeId` — a scalar leaf, a same-scope
/// type, or the project-global nominal roster (a cross-unit `data`/newtype).
fn resolve_type_head(name: &str, scope: &ModuleScope, interner: &mut Interner) -> Option<TypeId> {
    let sym = interner.intern(name);
    if let Some(id) = interner.well_known_scalar(sym) {
        return Some(id);
    }
    if let Some(entry) = scope.lookup(sym)
        && let ItemRef::Type(id) = entry.item
    {
        return Some(id);
    }
    interner.nominal_id(sym)
}

/// Read a `const markers = [ Marker::Prefix("#"), … ]` list into positioned
/// markers. Each element is a constructor call `Position("text")`; the position
/// is the callee path's last segment, the text the string-literal argument.
fn read_markers(list: ListExpr<'_>, src: &str) -> Vec<MarkerSpec> {
    list.elements()
        .filter_map(|el| {
            let call = CallExpr::from_node(el)?;
            let position = PathExpr::from_node(call.callee()?)?
                .segments()
                .last()?
                .text(src)
                .to_owned();
            let arg = call.args().next()?;
            let text = string_literal_content(LiteralExpr::from_node(arg)?, src)?;
            Some(MarkerSpec {
                position,
                text,
                span: el.span,
            })
        })
        .collect()
}

/// The content of a `StringLit` literal (`"#"` → `#`), stripped of its quotes.
fn string_literal_content(lit: LiteralExpr<'_>, src: &str) -> Option<String> {
    let raw = literal_token_text(lit.node(), src, SyntaxKind::StringLit)?;
    Some(raw.trim_matches('"').to_owned())
}

/// The content of a backtick `PatternLit` literal (`` `<rgb: hex{6}>` `` →
/// `<rgb: hex{6}>`), stripped of its backticks. `None` when `value` is not a
/// pattern literal.
fn pattern_literal_text(value: &SyntaxNode, src: &str) -> Option<String> {
    let lit = LiteralExpr::from_node(value)?;
    let raw = literal_token_text(lit.node(), src, SyntaxKind::PatternLit)?;
    Some(raw.trim_matches('`').to_owned())
}

/// The source text of the first `kind` token child of a `Literal` node.
fn literal_token_text<'a>(node: &SyntaxNode, src: &'a str, kind: SyntaxKind) -> Option<&'a str> {
    node.children.iter().find_map(|c| match c {
        SyntaxChild::Token(t) if t.kind == kind => {
            Some(&src[t.span.start.to_usize()..t.span.end.to_usize()])
        }
        _ => None,
    })
}

/// Each `<name: …>` capture name in a pattern, in order — a content-free byte
/// scan (the names are pattern BYTES, never a Rust list). Matches
/// `capture_shape`'s per-capture tag order.
pub(crate) fn capture_names(pattern: &str) -> Vec<String> {
    let bytes = pattern.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != b':' && bytes[j] != b'>' {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b':' {
                out.push(pattern[start..j].trim().to_owned());
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// Run `LiteralDSL::capture_shape` over `pattern` through the bounded evaluator,
/// returning the per-capture tag sequence (`0=Int 1=Float 2=Char 3=String`,
/// `+10` = Optional). `None` if the harness lacks the matcher or the run fails.
pub(crate) fn shape_tags(harness: &MatcherHarness, pattern: &str) -> Option<Vec<i64>> {
    let fn_id = harness.fn_id("LiteralDSL", "capture_shape")?;
    let mut ev = BoundedEvaluator::new(&harness.provider);
    ev.set_region_fields(harness.region_fields().0, harness.region_fields().1);
    let pat = ev.load_region(pattern.as_bytes()).ok()?;
    let out = ev.empty_region(256).ok()?;
    let count = ev
        .evaluate(
            fn_id,
            vec![pat, Value::Int(pattern.len() as i64), out.clone()],
        )
        .ok()?;
    let Value::Int(count) = count else {
        return None;
    };
    if count < 0 {
        return None;
    }
    (0..count as u64)
        .map(|k| ev.region_word(&out, k * 8).ok())
        .collect()
}

/// Synthesize the captures record from the tag sequence + capture names — one
/// `NamedTuple` field per tag. An Optional (`≥10`) or sub-pattern reference
/// (`<0`) tag synthesizes the absorbing `Ty::Unknown` (the honest fail-soft: the
/// scalar-shaped captures are pinned concretely and DO catch a mismatch; an
/// Option/sub-pattern reconstruction would need naming `Option` in Rust —
/// forbidden — so those positions are left to the conformance wildcard).
pub(crate) fn synth_captures(tags: &[i64], names: &[String], interner: &mut Interner) -> Ty {
    let mut components = Vec::with_capacity(tags.len());
    for (i, &tag) in tags.iter().enumerate() {
        let name = match names.get(i) {
            Some(n) => interner.intern(n),
            None => interner.intern(""),
        };
        components.push((name, tag_to_ty(tag, interner)));
    }
    Ty::named_tuple(components)
}

/// One capture tag → its synthesized `Ty` (the `LiteralDSL.ck` capture-typing
/// table; membership by leaf id, never a type name).
fn tag_to_ty(tag: i64, interner: &Interner) -> Ty {
    match tag {
        0 => default_int_ty(interner),
        1 => default_float_ty(interner),
        2 => char_ty(interner),
        3 => interner
            .string_id()
            .map_or(Ty::Unknown, |id| Ty::nominal(id, Vec::new())),
        _ => Ty::Unknown,
    }
}

/// Enforce marker presence (E0755) and uniqueness (E0754) across the claims.
fn check_marker_rules(claims: &[LiteralClaim], diags: &mut Vec<Diagnostic>) {
    for claim in claims {
        if claim.markers.is_empty() {
            diags.push(e0755_no_marker(&claim.type_key, claim.head_span));
        }
    }
    // Marker string → the first claiming type's written form; a second claimant
    // with a DIFFERENT written form is a collision.
    let mut owner: HashMap<String, String> = HashMap::new();
    for claim in claims {
        for marker in &claim.markers {
            match owner.get(&marker.text) {
                Some(prev) if *prev != claim.type_key => {
                    diags.push(e0754_marker_collision(
                        &marker.text,
                        prev,
                        &claim.type_key,
                        marker.span,
                    ));
                }
                Some(_) => {}
                None => {
                    owner.insert(marker.text.clone(), claim.type_key.clone());
                }
            }
        }
    }
}

/// **E0754** — a literal marker claimed by two DIFFERENT types (`plan_literals`
/// §6·3). One trigger cannot dispatch to two representations. Same-type dual
/// markers (`$` and `USD` → `Money<USD>`) are legal and never reach here.
/// FLAGGED for owner batch ratification (newly minted, next free after E0753).
fn e0754_marker_collision(marker: &str, first: &str, second: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0754",
        format!(
            "literal marker `{marker}` is claimed by two different types (`{first}` and \
             `{second}`) — one marker can name only one representation"
        ),
        primary,
    )
}

/// **E0755** — a `Literal` claim with NO marker (`plan_literals` §6·1). Every
/// literal needs an unambiguous lexical trigger; a markerless claim can never be
/// dispatched, so it is a settle-time error. FLAGGED for owner batch
/// ratification (newly minted alongside E0754).
fn e0755_no_marker(type_key: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0755",
        format!(
            "`impl Literal<{type_key}>` declares no marker — a literal claim needs at least \
             one lexically-unambiguous trigger (a prefix, suffix, or embedded marker)"
        ),
        primary,
    )
}

/// The exotic-literal **fold map** for the app-owned files (`plan_literals` §5,
/// slice 8d-i·b): each `TypedLit` side-record's span → the `(TypeId, bits)` its
/// claim folds to. The `bits` are the claim's `from_literal` const-fold over the
/// matched captures (run in the harness interner via `matcher`); the `TypeId` is
/// the claimed newtype re-resolved in THIS emit `interner` (the harness id would
/// be foreign to the lowered body). A literal whose fold or type-resolution does
/// not land is left out — it lowers fail-soft to `Unsupported` (never a silent
/// zero).
///
/// Lives here, beside the settle pass whose claims it reads, rather than in the
/// compile root: it is literal-claim machinery, and the root is the entry-emit
/// spine.
pub(super) fn build_typed_literal_map(
    loaded: &LoadedProject,
    app_root: &Path,
    matcher: &crate::literal_lex::ClaimMatcher<'_>,
    claims: &LiteralClaimTable,
    interner: &mut Interner,
) -> HashMap<Span, (TypeId, i64)> {
    let mut map = HashMap::new();
    for f in loaded.module_files() {
        if !f.path.starts_with(app_root) {
            continue;
        }
        for tl in &f.typed_literals {
            let Some(claim) = claims.claims().get(tl.claim as usize) else {
                continue;
            };
            let lexeme = &f.src[tl.span.start.to_usize()..tl.span.end.to_usize()];
            // An `Overflow` never reaches here: E0758 stopped the build at the
            // front end (`ClaimMatcher::add_fold_overflow_refusals`).
            let (Ok(bits), Some(tid)) = (
                matcher.fold(lexeme, claim),
                resolve_claim_type(&claim.type_key, interner),
            ) else {
                continue;
            };
            map.insert(tl.span, (tid, bits));
        }
    }
    map
}

/// Re-resolve a claim's written type key (`Date`, `Money<USD>`) to its
/// [`TypeId`] in `interner` — the claimed newtype's HEAD name (before any
/// `<…>`), a well-known scalar or a project-global nominal. The claim carries a
/// `TypeId` too, but from the harness interner; the lowered body needs THIS
/// interner's id.
fn resolve_claim_type(type_key: &str, interner: &mut Interner) -> Option<TypeId> {
    let head = type_key.split('<').next().unwrap_or(type_key).trim();
    let sym = interner.intern(head);
    interner
        .well_known_scalar(sym)
        .or_else(|| interner.nominal_id(sym))
}
