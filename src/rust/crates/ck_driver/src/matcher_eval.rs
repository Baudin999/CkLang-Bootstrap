//! The **provider-capture harness** for the bounded evaluator (`plan_literals`
//! slice 8b-ii; the seam slice 8c's lexer integration reuses).
//!
//! The bounded evaluator ([`ck_types::BoundedEvaluator`]) interprets a resolved
//! HIR body but needs three type-checker facts the HIR does not carry, keyed by
//! `ExprId` / `Span`: a `MethodCall`'s resolved impl target (`a + b` → the `add`
//! impl), a floor-leaf `Call`'s turbofish scalar (`load::<u8>` → 1 byte), and each
//! fn's source (to decode a literal from its span). This harness compiles the
//! stdlib closure, type-checks every fn body, and fills those side-tables into a
//! [`ConstEvalBodies`] provider — so `LiteralDSL::match_literal` / `capture_shape`
//! run over real, compiled CkLang.
//!
//! It lives here (not in `ck_cktest`) because the closure loader (`ck_load`),
//! the resolution passes (`ck_resolve`), and the full type-table cascade
//! (`ck_types`) are all already reachable from `ck_driver` — this is where a
//! stdlib closure is turned into checked bodies today — and because slice 8c's
//! production lexer needs the same provider, not a test-only fixture path.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use ck_hir::{ExprId, ExprKind, FnId, Interner, ItemRef, ModuleScope, Resolution, Symbol};
use ck_load::{DiskFs, LoadedFile, LoadedProject, load_project, unit_fingerprint};
use ck_resolve::{
    LinkedProject, ModuleFile, ModuleSource, ProjectEffectTable, ResolvedModule,
    collect_project_effects, link_project, lower_body, resolve_module_bodies,
};
use ck_syntax::{DeclHead, FnDecl, SyntaxNode, child_nodes};
use ck_types::{
    CallScalar, ConstEvalBodies, FieldTypeTable, ParsedModule, PayloadTypeTable,
    ProjectCoherenceTable, SignatureTable, TraitMethodTable, Ty, build_coherence_table,
    build_field_types, build_payload_types, build_trait_methods, check_fn_body, lift_signatures,
    read_call_turbofish_type,
};

use crate::compile::literal_claims::{
    LiteralClaimTable, capture_names, extract_claims, shape_tags, synth_captures,
};

/// A compiled stdlib closure with its bounded-evaluator provider — the bodies,
/// opcodes, sources, method targets, and turbofish scalars a run of
/// `LiteralDSL::match_literal` needs — plus the fn-id and region-field lookups a
/// caller drives the evaluator with.
pub struct MatcherHarness {
    /// The evaluator provider (owned; hand `&provider` to `BoundedEvaluator`).
    pub provider: ConstEvalBodies,
    /// The interner the closure was compiled against (owns the symbols).
    pub interner: Interner,
    /// `module → name → FnId`, nested so a lookup borrows both keys — a flat
    /// `(String, String)` key would force an owned pair (two allocations) at
    /// every call site.
    fn_ids: HashMap<String, HashMap<String, FnId>>,
    region_fields: (Symbol, Symbol),
}

impl MatcherHarness {
    /// The [`FnId`] of `module::name`, if the closure declares it.
    #[must_use]
    pub fn fn_id(&self, module: &str, name: &str) -> Option<FnId> {
        self.fn_ids.get(module)?.get(name).copied()
    }

    /// The interned `(offset, size)` `Region`-field symbols — pass to
    /// [`ck_types::BoundedEvaluator::set_region_fields`] so a matcher's
    /// `base.offset` resolves against an injected region.
    #[must_use]
    pub fn region_fields(&self) -> (Symbol, Symbol) {
        self.region_fields
    }
}

/// Compile the stdlib closure at `stdlib_root` and build its bounded-evaluator
/// provider (see [`MatcherHarness`]). The closure is type-clean (the
/// `stdlib_type_clean` gate), so any check diagnostics are discarded — this is a
/// capture pass, not a reporting surface.
#[must_use]
pub fn build_matcher_harness(stdlib_root: &Path) -> MatcherHarness {
    let (harness, _loaded, _linked) = build_harness_core(stdlib_root);
    harness
}

/// The stdlib front-end artifact: the bounded-evaluator harness, the settled
/// claim table, and the loaded closure — everything a compile needs from the
/// stdlib before it can lex a single app byte.
///
/// The first two are handed out behind an [`Arc`] because every consumer only
/// *reads* them, so N compiles in one process share one copy. The
/// [`LoadedProject`] is owned: the caller **resumes** the closure walk into its
/// own app root ([`ck_load::load_project_resumed`]), which appends to it.
pub type StdlibArtifact = (Arc<MatcherHarness>, Arc<LiteralClaimTable>, LoadedProject);

/// Compile the stdlib closure ONCE and build **both** its bounded-evaluator
/// harness and its settled `LiteralClaims` table over the SAME load / link /
/// interner (debt #72). Because the claims are extracted from the very artifacts
/// the harness captured, every claim's `from_literal` fold `FnId` is a key the
/// harness provider resolves — so the driver can `evaluate` a claim's fold
/// (slice 8d-i·b) instead of tripping `EvalError::Unresolved` on a foreign id.
/// The captures records are synthesized here too (the same `capture_shape` run
/// the settle pass drives), so the returned table is complete.
///
/// **Memoized per process.** The artifact is a pure function of the stdlib
/// sources, and a process that compiles N projects — the corpus harness runs
/// ~113 in one — paid this whole front-end N times. The memo makes it once.
/// It is invisible by construction: the cached value IS the value a rebuild
/// would produce, so diagnostics and emitted code are unchanged; only the
/// recomputation is gone. The "stdlib memo" note further down this file carries
/// the key and the admission rule; [`stdlib_artifact_builds`] is the counter
/// that proves both.
#[must_use]
pub fn build_matcher_and_claims(stdlib_root: &Path) -> StdlibArtifact {
    // The fingerprint is taken BEFORE the build, never after: a digest read
    // afterwards would describe a tree that may have moved *during* the compile,
    // and would then file the OLD artifact under the NEW content's key. Read
    // first, a mid-build edit can only make the next probe miss — the safe
    // direction.
    let fingerprint = unit_fingerprint(&DiskFs::new(), stdlib_root);
    if let Some(hit) = memo_hit(stdlib_root, fingerprint) {
        return hit;
    }
    let (harness, claims, files) = build_artifact(stdlib_root);
    let artifact = (Arc::new(harness), Arc::new(claims), files);
    memo_admit(stdlib_root, fingerprint, &artifact);
    artifact
}

/// How many times this process has actually **built** the stdlib artifact, as
/// opposed to reading it back from the memo. The one observable the memo has:
/// its gate (`stdlib_memo.rs`) asserts that a repeat compile does not bump it
/// and that a stdlib edit does.
#[must_use]
pub fn stdlib_artifact_builds() -> u64 {
    STDLIB_BUILDS.load(Ordering::Relaxed)
}

/// See [`stdlib_artifact_builds`].
static STDLIB_BUILDS: AtomicU64 = AtomicU64::new(0);

/// The uncached build — the body [`build_matcher_and_claims`] memoizes.
fn build_artifact(stdlib_root: &Path) -> (MatcherHarness, LiteralClaimTable, LoadedProject) {
    STDLIB_BUILDS.fetch_add(1, Ordering::Relaxed);
    let (mut harness, loaded, linked) = build_harness_core(stdlib_root);
    // Extract the claims from the SAME linked closure the harness captured, so the
    // fold `FnId`s match the provider. `stdlib_root` is the app root here (the
    // stdlib IS the unit whose `impl Literal<T>` claims we settle).
    let mut claims = extract_claims(&loaded, stdlib_root, &linked, &mut harness.interner);
    let mut captures_by_fn: HashMap<FnId, Ty> = HashMap::new();
    for claim in &mut claims {
        // `shape_tags` borrows the harness immutably and returns owned tags, so
        // the borrow ends before `synth_captures` reborrows the interner mutably.
        let Some(tags) = shape_tags(&harness, &claim.pattern) else {
            continue;
        };
        let names = capture_names(&claim.pattern);
        let record = synth_captures(&tags, &names, &mut harness.interner);
        for &fold in &claim.fold_fns {
            captures_by_fn.insert(fold, record.clone());
        }
        claim.captures = Some(record);
    }
    (
        harness,
        LiteralClaimTable::from_parts(claims, captures_by_fn),
        loaded,
    )
}

// ===========================================================================
// # The stdlib memo
//
// The in-memory half of what `ck_db` will one day do across processes. One
// process, N compiles, ONE stdlib front-end.
//
// **The key is `(stdlib_root, content fingerprint)` — never the path alone.**
// A path-only key is a staleness bug waiting for its first author: a test that
// edits a stdlib file mid-process would silently be handed the pre-edit parse,
// and the compiler would report on a file that no longer exists on disk.
// `ck_load::unit_fingerprint` digests the tree's file *set* and its *bytes*, so
// an edit, an addition and a removal each miss. It costs well under a
// millisecond against a 12.5 ms release / 59 ms debug rebuild — correctness
// here is very nearly free, so there is no case for buying it with a risk.
//
// **Admission: a key is stored on its SECOND sighting, never its first.** The
// harness and the claims are shared by refcount, but the closure is *consumed*
// by its caller — every compile resumes the walk into its own app root — so a
// resident copy costs one clone of the parsed stdlib closure. A process that
// compiles ONE project would pay that to fill a memo nothing will ever read.
// So the first sighting records only the key; the second — the point at which
// reuse is a demonstrated fact rather than a guess — stores the artifact. The
// result: `ckc check` / `ckc run` over a single app pay only the fingerprint
// (~0.17 ms), and a many-project process pays one extra build and then reads
// the memo forever.
//
// **That copy is no longer expensive, so this rule is now a candidate for
// deletion — deliberately NOT taken here.** The deferral bought avoiding a
// ~2.0 ms deep clone of the parsed stdlib CSTs; with `LoadedFile::tree` an
// `Arc<SyntaxNode>` the same clone measures **8.4 µs** (52-file stdlib closure,
// release — a 220x drop), i.e. 0.04% of a ~19 ms compile, which is below what
// an end-to-end `ckc check` sweep can resolve. Storing on first sight would
// therefore cost a single-compile process nothing measurable and would let a
// two-compile process skip a whole front-end rebuild. Changing it is a
// behaviour change to the memo's observable (`stdlib_artifact_builds`, gated by
// `stdlib_memo.rs`), so it belongs to its own slice, not to the one that made
// it affordable.
//
// **Bound: two entries.** Keyed on content, a long-lived process that edits the
// stdlib repeatedly would otherwise accumulate one artifact per revision. Two
// is what the real access pattern needs: a harness that compiles against the
// repo stdlib *and* a temporary copy (the invalidation gate does exactly this)
// keeps both live; a plain `ckc` run uses one. The list is most-recently-used
// first, and an entry for a root is replaced, not appended, so a re-fingerprinted
// stdlib never occupies two slots.
//
// **Serialization, `ck_db`, and any new dependency are deliberately out of
// scope** — this is the foundation for that slice, not that slice.
// ===========================================================================

/// One memo slot: the key that lets a later probe decide the artifact is still
/// the truth, and the artifact itself once the key has earned a copy.
struct MemoEntry {
    /// The `stdlib_root` as the caller spelled it — the same spelling the
    /// loader's own paths derive from.
    root: PathBuf,
    /// [`ck_load::unit_fingerprint`] of that root, read before the build.
    fingerprint: u64,
    /// `None` between the first and second sighting of this key: the memo knows
    /// *what* was compiled without yet paying to keep a copy of it.
    artifact: Option<StdlibArtifact>,
}

/// How many slots stay resident. See the module note above for why two.
const MEMO_CAPACITY: usize = 2;

/// The memo, most-recently-used first. A `Mutex` (not a `OnceLock` of the
/// artifact) because the contents legitimately change: a stdlib edit must evict.
static MEMO: OnceLock<Mutex<Vec<MemoEntry>>> = OnceLock::new();

/// The memo's slots. A poisoned lock is *not* propagated: every critical section
/// here is a handful of `Vec` and `Arc` operations over already-built,
/// fully-owned artifacts, so a panic cannot leave a half-formed entry behind —
/// and turning one unrelated panic into a permanent compile failure for the rest
/// of the process would be strictly worse than carrying on.
fn memo_slots() -> MutexGuard<'static, Vec<MemoEntry>> {
    MEMO.get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// A second handle on one artifact: two refcount bumps and one copy of the
/// parsed closure, which the caller consumes by resuming its own app into it.
///
/// The closure copy is **shallow in the part that used to dominate it**: since
/// `ck_load::LoadedFile::tree` became an `Arc<SyntaxNode>`, duplicating a file
/// is a refcount bump rather than a recursive deep copy of every CST node. What
/// remains is each file's `src` text and its span side-tables. Measured over the
/// 52-file stdlib closure (release): **1.85 ms before, 8.4 µs after.**
fn share(artifact: &StdlibArtifact) -> StdlibArtifact {
    let (harness, claims, files) = artifact;
    (Arc::clone(harness), Arc::clone(claims), files.clone())
}

/// The memoized artifact for `root` at `fingerprint`, if a slot holds one —
/// promoted to most-recently-used on the way out. A slot that has only been
/// *sighted* (no artifact yet) is not a hit.
///
/// The lock is held for the lookup and one [`share`]; it is **never** held
/// across a build, so a miss on one root cannot block a hit on another, and
/// nothing the critical section calls can re-enter the memo.
fn memo_hit(root: &Path, fingerprint: u64) -> Option<StdlibArtifact> {
    let mut slots = memo_slots();
    let i = slots
        .iter()
        .position(|e| e.fingerprint == fingerprint && e.root == root)?;
    let entry = slots.remove(i);
    let hit = entry.artifact.as_ref().map(share);
    slots.insert(0, entry);
    hit
}

/// Offer a freshly built artifact to the memo: **sight** the key the first time,
/// **store** the artifact the second (see the admission note above).
///
/// Only a **self-contained** unit is memoizable. `visited` names every unit root
/// the loader walked, so more than one means the closure reached sources outside
/// `root` — sources the fingerprint never digested, and therefore an edit the
/// memo could not see. Caching nothing beats caching something we cannot
/// invalidate. (Today's stdlib declares `deps = []`, so this is the ordinary
/// path, not the exception.)
fn memo_admit(root: &Path, fingerprint: u64, artifact: &StdlibArtifact) {
    let (_, _, files) = artifact;
    if files.visited.len() != 1 {
        return;
    }
    let mut slots = memo_slots();
    let seen = slots
        .iter()
        .position(|e| e.fingerprint == fingerprint && e.root == root);
    let entry = if let Some(i) = seen {
        // Second sighting: reuse is now a fact, so the copy is worth its cost.
        let mut entry = slots.remove(i);
        entry.artifact = Some(share(artifact));
        entry
    } else {
        // First sighting: remember the key, copy nothing.
        slots.retain(|e| e.root != root);
        MemoEntry {
            root: root.to_path_buf(),
            fingerprint,
            artifact: None,
        }
    };
    slots.insert(0, entry);
    slots.truncate(MEMO_CAPACITY);
}

/// The shared stdlib-closure capture: ONE load, ONE link, ONE interner, into the
/// harness pieces — returned alongside the owned `loaded` / `linked` so the
/// unified builder can extract the claims from the same artifacts. The closure is
/// type-clean (the `stdlib_type_clean` gate), so check diagnostics are discarded.
fn build_harness_core(stdlib_root: &Path) -> (MatcherHarness, LoadedProject, LinkedProject) {
    let fs = DiskFs::new();
    let loaded = load_project(&fs, stdlib_root, Some(stdlib_root));
    let mut interner = Interner::new();

    let effects = collect_project_effects(
        loaded.module_files().map(|f| ModuleSource {
            tree: &f.tree,
            src: &f.src,
        }),
        &mut interner,
    );
    let linked = link_project(
        loaded.module_files().map(|f| ModuleFile {
            tree: &f.tree,
            src: &f.src,
            role: crate::compile::file_role(f),
        }),
        &mut interner,
    );

    let mut provider = ConstEvalBodies::new();
    let mut fn_ids: HashMap<String, HashMap<String, FnId>> = HashMap::new();
    {
        let files: Vec<&_> = loaded.module_files().collect();
        let tables = build_tables(&files, &linked, &mut interner);
        // Every floor opcode, gathered FIRST (across all pages) so a caller fn's
        // `load`/`store` call sees its leaf's opcode regardless of file order.
        let opcodes = capture_opcodes(&files, &linked, &mut provider, &mut fn_ids, &mut interner);
        capture_bodies(
            &files,
            &linked,
            &effects.table,
            &tables,
            &opcodes,
            &mut provider,
            &mut interner,
        );
    }

    // The provider is now complete — every body, opcode, source, method target,
    // width and variant head is in. Prepare it ONCE: from here on the bounded
    // evaluator reads the prepared form and derives nothing per call.
    provider.prepare();

    let region_fields = (interner.intern("offset"), interner.intern("size"));
    let harness = MatcherHarness {
        provider,
        interner,
        fn_ids,
        region_fields,
    };
    (harness, loaded, linked)
}

/// The project-global type-table cascade over the whole closure (the driver's
/// own build order), bundled for the per-fn check pass.
struct Tables {
    signatures: SignatureTable,
    trait_methods: TraitMethodTable,
    coherence: ProjectCoherenceTable,
    field_types: FieldTypeTable,
    payload_types: PayloadTypeTable,
}

/// Build the full type-table cascade (see [`Tables`]).
fn build_tables(files: &[&LoadedFile], linked: &LinkedProject, interner: &mut Interner) -> Tables {
    let pages = || {
        files
            .iter()
            .zip(&linked.file_modules)
            .map(|(f, &module)| ParsedModule {
                tree: &f.tree,
                src: &f.src,
                module,
            })
    };
    let signatures = lift_signatures(pages(), &linked.modules, interner);
    let (trait_methods, _) = build_trait_methods(pages(), &linked.modules, interner);
    let glyph_methods = ck_cktest::standard_glyph_methods(interner);
    let (coherence, _) = build_coherence_table(
        pages(),
        &linked.modules,
        &trait_methods,
        interner,
        &glyph_methods,
    );
    Tables {
        field_types: build_field_types(pages(), &linked.modules, interner),
        payload_types: build_payload_types(pages(), &linked.modules, interner),
        signatures,
        trait_methods,
        coherence,
    }
}

/// Pre-pass: every fn's `(module, name) → FnId`, and every floor leaf's opcode
/// (into the provider AND a returned map so the width pass can see it regardless
/// of file order).
fn capture_opcodes(
    files: &[&LoadedFile],
    linked: &LinkedProject,
    provider: &mut ConstEvalBodies,
    fn_ids: &mut HashMap<String, HashMap<String, FnId>>,
    interner: &mut Interner,
) -> HashMap<FnId, String> {
    let mut opcodes = HashMap::new();
    for (f, &module) in files.iter().zip(&linked.file_modules) {
        let Some(scope) = linked.modules.scope(module) else {
            continue;
        };
        let mod_name = f.module_name().unwrap_or_default().to_owned();
        for (fn_id, decl) in fn_decls(&f.tree, &f.src, scope, interner) {
            if let Some(name) = decl.name() {
                fn_ids
                    .entry(mod_name.clone())
                    .or_default()
                    .insert(name.text(&f.src).to_owned(), fn_id);
            }
            if let Some(op) = decl.intrinsic_opcode_span() {
                let text = f.src[op.start.to_usize()..op.end.to_usize()].to_owned();
                opcodes.insert(fn_id, text.clone());
                provider.insert_opcode(fn_id, text);
            }
        }
    }
    opcodes
}

/// Body pass: lower + type-check each non-leaf fn, capturing its body, source,
/// method targets, and floor-leaf turbofish scalars into the provider.
fn capture_bodies(
    files: &[&LoadedFile],
    linked: &LinkedProject,
    effects: &ProjectEffectTable,
    tables: &Tables,
    opcodes: &HashMap<FnId, String>,
    provider: &mut ConstEvalBodies,
    interner: &mut Interner,
) {
    let mut diags = Vec::new();
    for (f, &module) in files.iter().zip(&linked.file_modules) {
        let Some(scope) = linked.modules.scope(module) else {
            continue;
        };
        let resolved =
            resolve_module_bodies(&f.tree, &f.src, scope, &linked.modules, effects, interner);
        // ONE `Arc<str>` per page, cloned per fn (a refcount bump). Building it
        // inside the per-fn loop copied the whole file text once per declared
        // fn — O(fns x file bytes) memcpy for an identical value.
        let src_arc: Arc<str> = Arc::from(f.src.as_str());
        for (fn_id, decl) in fn_decls(&f.tree, &f.src, scope, interner) {
            if opcodes.contains_key(&fn_id) {
                continue; // a floor leaf folds by opcode, not by an interpreted body
            }
            capture_one(
                f, scope, &resolved, decl, fn_id, tables, opcodes, provider, interner, &mut diags,
                &src_arc,
            );
        }
    }
}

/// Capture one non-leaf fn: its lowered body + source, its `MethodCall` targets,
/// and its floor-leaf turbofish scalars.
#[allow(clippy::too_many_arguments)]
// Reason: the irreducible per-fn capture context — the page, its scope and
// resolved bodies, the decl/id, the type tables, the opcode map, and the two
// mutable sinks (provider, interner) — threaded through one entry.
fn capture_one(
    f: &LoadedFile,
    scope: &ModuleScope,
    resolved: &ResolvedModule,
    decl: FnDecl<'_>,
    fn_id: FnId,
    tables: &Tables,
    opcodes: &HashMap<FnId, String>,
    provider: &mut ConstEvalBodies,
    interner: &mut Interner,
    diags: &mut Vec<ck_diag::Diagnostic>,
    src_arc: &Arc<str>,
) {
    let (Some(body_node), Some(&idx)) = (decl.body(), resolved.bodies_by_fn.get(&fn_id)) else {
        return;
    };
    let Some(resolved_body) = resolved.bodies.get(idx) else {
        return;
    };
    let body = lower_body(body_node, resolved_body, &f.src, interner);
    provider.insert_body(fn_id, body.clone());
    provider.insert_src(fn_id, Arc::clone(src_arc));
    let Some(signature) = tables.signatures.fn_signature(fn_id) else {
        return;
    };
    let signature = signature.clone();
    let results = check_fn_body(
        decl,
        &body,
        resolved_body,
        &signature,
        &tables.signatures,
        &tables.coherence,
        &tables.trait_methods,
        provider,
        &tables.field_types,
        &tables.payload_types,
        ck_types::SeatTypes::empty(),
        &f.src,
        scope,
        interner,
        diags,
    );
    // Method targets: `a + b`'s dispatch, its resolved `add` impl's `FnId`.
    for (expr_id, dispatch) in &results.generic_insts {
        if results.resolved_method.contains_key(expr_id) {
            provider.insert_method_target(fn_id, *expr_id, dispatch.fn_id);
        }
    }
    // Floor-leaf scalars: `Floor::load::<u8>` moves one byte, and
    // `Floor::imul::<i64>` must land inside `i64` or the fold refuses. A leaf
    // with no turbofish runs at its result type: `Floor::address_at` answers an
    // `Address`, a `usize` word, so its `iadd` is unsigned. A conversion runs at
    // its result type and carries its value from its operand's.
    for (i, expr) in body.iter().enumerate() {
        let ExprKind::Call { callee, args } = &expr.kind else {
            continue;
        };
        let ExprKind::Ref(Resolution::Item(ItemRef::Fn(callee_fn))) = &body.expr(*callee).kind
        else {
            continue;
        };
        let Some(opcode) = opcodes.get(callee_fn) else {
            continue;
        };
        let Ok(idx) = u32::try_from(i) else {
            continue;
        };
        let result = results.types.get(&ExprId(idx)).cloned();
        let ty = if ck_hir::is_conversion(opcode) {
            result
        } else {
            let callee_span = body.expr(*callee).span;
            read_call_turbofish_type(&f.tree, callee_span, &f.src, scope, interner).or(result)
        };
        let operand = args
            .first()
            .and_then(|a| results.types.get(a))
            .and_then(|t| scalar_of(t, interner))
            .map(|s| s.repr);
        if let Some(scalar) = ty.and_then(|ty| scalar_of(&ty, interner)) {
            let scalar = CallScalar { operand, ..scalar };
            provider.insert_call_scalar(fn_id, ExprId(idx), scalar);
        }
    }
    capture_conversions(fn_id, &body, &results, interner, provider);
}

/// The conversions the bounded evaluator applies in the body of `fn_id`: a
/// `::` runs at its checked target and carries its value from its operand's
/// scalar; an annotated `let` carries its value into the binder's type. The
/// evaluator converts at both, as the binary's fit guard does.
fn capture_conversions(
    fn_id: FnId,
    body: &ck_hir::Body,
    results: &ck_types::TypeckResults,
    interner: &Interner,
    provider: &mut ConstEvalBodies,
) {
    let convert_scalar = |from: Option<&Ty>, to: Option<&Ty>| {
        let from = scalar_of(from?, interner)?;
        let to = scalar_of(to?, interner)?;
        (from.repr != to.repr).then_some(CallScalar {
            operand: Some(from.repr),
            ..to
        })
    };
    for (i, expr) in body.iter().enumerate() {
        let Ok(idx) = u32::try_from(i) else {
            continue;
        };
        match &expr.kind {
            ExprKind::Coerce { value } => {
                let to = results.types.get(&ExprId(idx));
                if let Some(scalar) = convert_scalar(results.types.get(value), to) {
                    provider.insert_call_scalar(fn_id, ExprId(idx), scalar);
                }
            }
            ExprKind::Block { stmts, .. } => {
                for stmt in stmts {
                    let ck_hir::StmtKind::Let { pattern, value, .. } = &stmt.kind else {
                        continue;
                    };
                    let ck_hir::PatternKind::Binder(local) = pattern.kind else {
                        continue;
                    };
                    let to = results.locals.get(&local);
                    if let Some(scalar) = convert_scalar(results.types.get(value), to) {
                        provider.insert_slot_scalar(fn_id, *value, scalar);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Every `(FnId, FnDecl)` a page declares — top-level `fn`s (resolved by name
/// through the module scope) and `impl` methods (through the span-keyed table).
fn fn_decls<'a>(
    tree: &'a SyntaxNode,
    src: &str,
    scope: &ck_hir::ModuleScope,
    interner: &mut Interner,
) -> Vec<(FnId, FnDecl<'a>)> {
    let mut out = Vec::new();
    for node in child_nodes(tree) {
        match DeclHead::from_node(node) {
            Some(DeclHead::Fn(f)) => {
                if let Some(name) = f.name()
                    && let Some(ItemRef::Fn(fn_id)) = scope
                        .lookup(interner.intern(name.text(src)))
                        .map(|e| e.item)
                {
                    out.push((fn_id, f));
                }
            }
            Some(DeclHead::Impl(impl_decl)) => {
                for method in impl_decl.methods() {
                    if let Some(name) = method.name()
                        && let Some(fn_id) = interner.impl_method_fn(name.span)
                    {
                        out.push((fn_id, method));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The scalar a leaf call runs at, for a scalar type (`u8` → `{ 8, unsigned }`,
/// `Int` → `{ 64, signed }`, `Address` → its `usize` word), or `None` for a
/// non-scalar.
fn scalar_of(ty: &Ty, interner: &Interner) -> Option<CallScalar> {
    let Ty::Nominal { id, .. } = ty else {
        return None;
    };
    let repr = interner.leaf_repr(*id)?;
    Some(CallScalar {
        ty: *id,
        repr,
        operand: None,
    })
}
