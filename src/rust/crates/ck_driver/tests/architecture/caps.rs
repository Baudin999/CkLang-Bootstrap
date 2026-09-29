//! The **R3 / R4 size caps** and their ratchet history — the per-file and
//! per-function line-count ceilings, their per-crate overrides, and the R4
//! allow-list — plus **R11**, the shrink-only TOTAL-LoC ratchet the per-file
//! caps cannot see.
//!
//! Split from `main.rs` (which holds the rules that READ these numbers) so the
//! ratchet log can keep growing without pushing the test file itself over the
//! global cap it enforces — it did, which is how this split was prompted. The
//! log is the point: every entry records which file was the crate's worst and
//! why the number moved, so a cap can never drift up unnoticed.

/// Cap on per-file line count for any production or test `.rs` file
/// under `crates/*/src` or `crates/*/tests`. Tighten when refactoring
/// lowers the worst-case file size.
///
/// Slice 6 (2026-05-21): tightened from 1000 → 850 after extracting
/// `ck_lex::SyntaxKind`/`Token` into `syntax_kind.rs` and `ck_parser`
/// tests into a sibling `tests.rs`. New worst case is
/// `ck_lex/src/lib.rs` at 819 lines.
/// Slice 17 (2026-05-22): tightened from 850 → 840 after compressing
/// the slice index in `ck_parser/src/lib.rs` (the per-slice prose
/// duplicated the per-module docstrings). New worst case is
/// `ck_parser/src/lib.rs` at 840 lines.
/// Slice 22 (2026-05-22): tightened from 840 → 831 after replacing the
/// per-slice bullet list in `ck_parser/src/lib.rs` with a single
/// pointer to `docs/impl/slices.md` (the canonical place). New worst
/// case is `ck_parser/src/lib.rs` at 831 lines.
/// Slice 25 (2026-05-24): tightened from 831 → 828 after replacing the
/// duplicated diagnostic-code table in `ck_parser/src/lib.rs` with a
/// pointer to the canonical table in `docs/impl/03-parser.md` (same
/// one-canonical-place move as slice 22's slice index). New worst case
/// is `ck_lex/src/lib.rs` at 828 lines.
/// Slice 29 (2026-05-24): tightened from 828 → 783 after extracting the
/// `keyword_lookup` table from `ck_lex/src/lib.rs` into its own
/// `keywords.rs` module (needed to add the `receive` / `despawn` / `http`
/// actor keywords and the `<-` token without breaching the cap). New
/// worst case is `ck_lex/src/tests.rs` at 783 lines.
/// Bounded-collections slice (2026-05-28): widened from 783 → 784 for one
/// new `SizeBound` variant + its one-line doc in `ck_lex/src/syntax_kind.rs`
/// (the bounded-collections `( IntLit )` suffix on a `TypeExpr` per
/// docs/types.md · Collections carry a maximum size).
/// Adding a new token/node kind is the natural growth direction for this
/// file; the variant cannot live elsewhere. New worst case is
/// `ck_lex/src/syntax_kind.rs` at 784 lines.
/// Type-declaration slice (2026-05-29): widened from 784 → 800 for the six
/// new `SyntaxKind` variants the five-keyword carve-up needs — two keyword
/// tokens (`Type`, `Newtype`) and four node kinds (`TypeAliasDecl`,
/// `NewtypeDecl`, `WhereClause`, `WithExpr`) — plus their (deliberately
/// terse) docs in `ck_lex/src/syntax_kind.rs`. New token/node kinds are the
/// file's natural growth direction and cannot live elsewhere; the docs were
/// trimmed to land the file at exactly the cap. New worst case is
/// `ck_lex/src/syntax_kind.rs` at 800 lines.
/// `SizeBound` retirement (2026-05-29): tightened from 800 → 798 after
/// removing the `SizeBound` variant + its doc from `ck_lex/src/syntax_kind.rs`.
/// The bounded-collection `( IntLit )` suffix (`List<Int>(12)`) was retired
/// in favour of the canonical type-level argument form (`List<Int, 12>` — the
/// `size` named lowercase parameter filled like any generic argument), so the
/// dedicated node, its `parse_size_bound` reader, and E0113/E0114 are gone.
/// New worst case is still `ck_lex/src/syntax_kind.rs` at 798 lines.
/// Widened from 798 → 805 (2026-06-04) as two front-end slices landed together,
/// each adding genuinely new functionality that cannot live elsewhere:
///   - TY7 front-end (ai/ai-8178): the `TypeTestExpr` node kind (value-position
///     `is` / `is not`). A new node kind is the catalogue's natural growth
///     direction; the operator lowering that grew with it was *split* into
///     `ck_resolve/src/lower/operators.rs` rather than inflating `lower/mod.rs`,
///     so only the unavoidable enum growth touches the cap.
///   - Module-prose lexing (ai/ai-dabc): the `"""…"""` token added the
///     `ProseBlock` variant to `syntax_kind.rs` and the `scan_prose_block` /
///     `at_triple_quote` scanner pair to `ck_lex/src/lib.rs` (the lexer core,
///     where every literal scanner lives).
///
/// `syntax_kind.rs` took both growths and `lib.rs` took the scanner, so they
/// tied at 805 lines.
///
/// Constructor-head resolution (2026-06-04): widened from 805 → 813 for
/// `ck_resolve/src/bodies.rs`, which gained `resolve_record` — the N4 dispatch
/// arm that resolves a record literal's head type path as a *constructor*
/// (`Error::OutOfMemory {}`) rather than a value (the qualified-path closure
/// reconcile exposed this gap). Body-resolution dispatch is the file's natural
/// home (the path-narrow half lives in `paths.rs::resolve_constructor_path`).
/// Field-`= default` sliver (2026-06-04): tightened 813 → 807. The TY6
/// field-default slice added the span-keyed default side-channel to
/// `ck_resolve/src/bodies.rs`; rather than grow that file past the cap, its
/// body-resolution tests moved to a sibling `bodies/tests.rs`, dropping it to
/// 631 lines. The new worst case is `ck_syntax/src/ast.rs` at 807 lines.
/// `ast.rs` split (2026-06-05): the actor-declaration projections (`ActorDecl`
/// and its slots) and the bundled test/mock-block projections (`TestBlock`,
/// `StateField`, …) moved to sibling `ast/actors.rs` (218) and `ast/mock.rs`
/// (186) child modules, dropping `ast.rs` to 450 lines. The cap stays 807
/// because two files remain tied at it: `ck_syntax/src/bodies.rs` (an
/// expression-AST projection collection that splits the same way) and
/// `ck_lex/src/syntax_kind.rs` (a single `enum SyntaxKind` — the true ceiling,
/// not splittable across files without restructuring the kind set). Tighten
/// only once *both* drop below the new worst case.
/// Intrinsic-body slice (2026-06-30): widened 807 → 809. The `= intrinsic`
/// floor-fn body form adds two variants (`Intrinsic` keyword, `IntrinsicBody`
/// node) to the non-splittable `ck_lex/src/syntax_kind.rs` kind registry — which
/// *must* grow with every new production — taking it to 809; and one essential
/// `IntrinsicBody` exclusion line to `ck_syntax/src/bodies.rs`'s `signature_shape`
/// (so a header's bodyless `fn` still matches its `= intrinsic` impl under N5),
/// taking that cap-tied file to 809 too. The two new `FnDecl` accessors moved to
/// a sibling `fn_intrinsic.rs` to hold the growth to the one unavoidable line.
/// Tighten once either file drops below 809.
/// `MA3a` (2026-07-03): tightened 809 → 807. The closure-global may-raise
/// threading tipped `ck_driver/src/compile/fn_main.rs` over the cap, so the
/// FS3 cross-module fixpoint split to a sibling `compile/cross_module.rs`
/// (~269) — `fn_main.rs` dropped to ~566, and the prior 809-tied files
/// (`syntax_kind.rs`, `bodies.rs`) have since shrunk to 806/785, leaving
/// `ck_lex/src/lib.rs` the worst case at 807. Tighten when it drops.
/// `<Actor>::spawn()` front end (2026-07-07): widened 807 → 811. Three
/// cap-tied files each took unavoidable growth from the new spawn expression —
/// `ck_lex/src/syntax_kind.rs` gained the one `SpawnExpr` node kind (→811, the
/// new worst case) and `ck_types/src/lib.rs` gained the `actor_spawn` +
/// `spawn_sig` module declarations and the `SpawnSigTable` export (→810); the
/// parse / resolve / typecheck logic itself landed in new under-cap files
/// (`ck_types/src/{actor_spawn,spawn_sig}.rs`, `ck_parser`'s `parse_spawn_tail`
/// / `parse_path_or_spawn`). Tighten when either cap-tied file drops.
/// Floor.ck scalar-leaf grammar (slice 1/2, 2026-07-11): widened 811 → 815.
/// The cap-tied `ck_lex/src/syntax_kind.rs` gained the two `LeafAttrs` /
/// `LeafAttr` CST node kinds for the scalar-leaf machine-attribute block
/// (`newtype i8 { size: 8, signed: true, float: false }`) — the same
/// unavoidable central-enum growth the `SpawnExpr` widening above took, the
/// variants cannot live elsewhere. The parse / accessor logic itself landed in
/// existing under-cap files (`ck_parser`'s `parse_leaf_attrs`, `ck_syntax`'s
/// `type_decls.rs` / `fn_intrinsic.rs`). Tighten when the file drops.
/// `let mut` locals (2026-07-18): widened 815 → 822 for the `mut`-marker
/// thread through two cap-tied front-end files — `ck_syntax/src/bodies.rs`
/// (`LetStmt::is_mut`) and `ck_resolve/src/lower/mod.rs` (the `let mut` → HIR
/// `Let { mutable }` lowering). The substance (E0746 + the store-law slot
/// lowering, `ck_lower::state_lower`) landed in under-cap files. Tighten when
/// either drops.
/// Const-parameterised impl generics (OQ#25, 2026-07-19): widened 822 → 840 for
/// three irreducible cap-tied additions — the `SyntaxKind::GenericValueExpr` node
/// (`ck_lex/src/syntax_kind.rs`, a flat enum), the `Walker::const_eval` field +
/// threading (`ck_types/src/check.rs`), and this harness file itself (the new
/// content-free-engine rule R8 in `mod values` plus its two R4 allow-list
/// entries). The slice's bulk landed in new under-cap files (`const_eval.rs`,
/// `lift/impl_head.rs`). Tighten when the worst file drops.
/// Newtype convention (`v.value` / `N(r)`, 2026-07-19): 840 → 845, driven by this
/// arch file (this justification) and the `string_value` `RUNTIME_TESTED` row
/// (`runtime_registry.rs` — an allow-list that GROWS one justified row per corpus
/// stone). The type-stage ctor fork and the lowering both landed under cap
/// (dispatch extracted to `newtype_ctor.rs::synth_call_ctor`; lowering in the new
/// `newtype_lower.rs`). Tighten when the worst file drops.
/// Literal engine front-end (slice 8-pre, 2026-07-19): 845 → 850, driven by
/// `ck_lex/src/syntax_kind.rs` — three irreducible flat-enum additions (the
/// `PatternLit` token + `TraitConst` / `ImplConst` node kinds) in a file that
/// is deliberately one enum. The rest landed under cap. Tighten when it drops.
// sizeof slice (2026-07-22): 850 → 865 for `ck_resolve/bodies.rs`; RETIRED, it is
// 779 today. Body-allocation sizes (2026-08-10): 865 → 862 = THIS file, the worst
// case once `desugar.rs` (901 → 715) and driver `lib.rs` (875 → 796) were SPLIT.
pub(crate) const MAX_FILE_LOC: usize = 862;

/// Per-crate file-LoC ratchets, tighter than [`MAX_FILE_LOC`]; a crate absent
/// here uses the global cap. Entries must be at or below the global cap (the
/// tests enforce this so an override can never *loosen*).
///
/// LC0 crate split (2026-07-02): `ck_lower` (the HIR → Floor IR pass) and
/// `ck_codegen` (the Cranelift backend, moved out of `ck_lower`) each ratchet
/// at their worst-case file at the split — `ck_lower/src/floor_ir.rs` at 424,
/// `ck_codegen/src/mock_state.rs` at 694. Tighten a row when refactoring
/// shrinks that crate's worst file.
/// LC2 Floor-core scalar spine (2026-07-02): the pass GREW the desugaring it
/// took from codegen — `ck_lower` widened 424 → 609 (worst: `lower.rs`, the
/// literal-folding / operator-selection / block-flattening walk; the match
/// decision tree already split to `lower/match_lower.rs`). `ck_codegen`
/// ratcheted DOWN 694 → 677 (worst: `lib.rs`, the mechanical CFG walker;
/// `match_expr.rs` deleted, `mock_state.rs` split its layout tier to
/// `mock_layout.rs`).
/// LC3 memory primitives (2026-07-02): both tightened — `ck_codegen` 677 → 652
/// (`record.rs` DELETED; residual value/memory emit split to `value.rs`;
/// worst stays `lib.rs`) and `ck_lower` 609 → 549 (the record desugaring went
/// to `lower/record_lower.rs`, the frame law to `layout/`, `LowerError` to
/// `lower/error.rs`, the builder to `floor_ir/builder.rs`; worst: `lower.rs`).
/// LC4 lists + String `+` (2026-07-02): `ck_codegen` ratcheted DOWN 652 → 585
/// (`concat.rs` DELETED, `list.rs` shrank to the mock residue, the entry
/// emitters split from `lib.rs` to `entry.rs`; worst: `mock_state.rs`).
/// `ck_lower` held at 549 (the list/concat desugarings went to
/// `lower/list_lower.rs` / `lower/str_lower.rs`, the synthetic-local walk to
/// `lower/synthetic.rs`; worst: `floor_ir.rs`, exactly at the cap).
/// LC5 payload variants (2026-07-02): both held — the desugaring landed in new
/// under-cap files (`lower/facts.rs`, `lower/payload_lower.rs`, the payload
/// goldens in `tests/lowering_payload.rs`) and `ck_codegen` did not change at
/// all (a tagged record is a composition of the existing LC3 primitives).
/// LC6 monomorphization (2026-07-02): both held (the stamping landed in the
/// driver, the callee retarget in under-cap pass files).
/// LC7 indirect-call ABI (2026-07-02): `ck_lower` ratcheted DOWN 549 → 539 —
/// adding the `FuncAddr`/`CallIndirect`/`IndirectSig` tier pushed
/// `floor_ir.rs` over, so its statement tier split to `floor_ir/stmt.rs`
/// (mirroring `floor_ir/builder.rs`) and the crate's worst file is now
/// `lower.rs`. `ck_codegen` held (the mechanical emit landed in the new
/// under-cap `indirect.rs`; worst stays `mock_state.rs`).
/// LC10 raise + defer + trap (2026-07-02, rebased over LC6/LC7): `ck_lower`
/// 539 → 540 (worst: `floor_ir.rs`, which grew exactly the one new
/// `RaiseSlot` node — one line — on the LC7 post-split file; the desugaring
/// landed in new under-cap files `lower/raise_{facts,lower,prop}.rs` +
/// `lower/literals.rs`, and `lower.rs` SHRANK to ~446 by splitting its entry
/// fns to `lower/entry.rs`). `ck_codegen` widened 585 → 586 (worst:
/// `mock_state.rs`, +1 for `UnitMainBody`'s crash-sink field; the boundary
/// emit landed in the new under-cap `raise.rs`). Tighten either row when its
/// worst file shrinks.
/// FS5-Arena (2026-07-02): `ck_lower` 540 → 545 (worst: `floor_ir.rs`, which
/// grew exactly the one new `ArenaSlot` node + the honest re-scoping of
/// `Alloc`'s interim docs on the LC10 cap-tied file; the desugaring landed in
/// new under-cap files `lower/alloc_lower.rs` + `lower/arena_facts.rs` +
/// `arena_cell.rs`). `ck_codegen` held (the cell/install emit landed in the
/// new under-cap `arena.rs`).
/// FS-test (2026-07-02): `ck_lower` 545 → 550 (worst: `floor_ir.rs`, which
/// grew exactly the one new `TestSlot` node + its doc on the cap-tied file;
/// the desugaring landed in new under-cap files `lower/test_facts.rs` +
/// `lower/test_lower.rs` + `test_cell.rs`). `ck_codegen` 586 → 594 (worst:
/// `mock_state.rs`, which grew the FS-test `alloc_target` threading — the
/// `literal_only`/`init_region` retarget parameter — on the LC10 cap-tied
/// file; the cell emit and the byte loops landed in under-cap `testcell.rs`
/// / `leaf.rs`). Tighten either row when its worst file shrinks.
/// `<Actor>::spawn()` front end (2026-07-07): `ck_lower` 550 → 552 (worst:
/// `lower.rs`, which grew exactly the one `hir::ExprKind::Spawn` → honest
/// `SpawnUnsupported` match arm + its doc; the error variant itself landed in
/// the under-cap `lower/error.rs`). Tighten when `lower.rs` shrinks.
/// A3 = D3 cell-node collapse (2026-07-08, mechanism-only): the three
/// structurally-identical Floor-IR cell nodes (`RaiseSlot`/`ArenaSlot`/
/// `TestSlot`) collapsed into one generic `CellBase { symbol, size }` + one
/// codegen `cell::cell_addr` fn + one `value.rs` arm. `ck_lower` held (worst
/// stays `lower.rs` 552; `floor_ir.rs` 550 → 551, the one net line of the
/// `CellBase` doc replacing three variant docs). `ck_codegen` held (worst
/// stays `mock_state.rs` 594; the collapse SHRANK the crate — `testcell.rs`
/// deleted, the raise/arena cell fns folded into the new under-cap
/// `cell.rs` — but the worst file is untouched, so the cap cannot ratchet yet).
/// Statement `match` / guard `if` (2026-08-10): `ck_lower` 552 → 543. The
/// valueless-merge law needed room in `match_lower.rs`, which sat exactly AT
/// the cap, so its pattern-reduction tier split to the new `match_test.rs`
/// (`ArmTest` + the binds and compares; nothing in it creates a block). The
/// crate's worst file is now `lower/record_lower.rs` at 543, and the cap
/// follows it down. `ck_codegen` untouched — a merge with no value param is
/// the same mechanical block walk, so the backend needed no change at all.
/// Multi-word block params (2026-08-10): `ck_codegen` HELD at 594 and its
/// `lib.rs` SPLIT. Teaching a block param to bind its value's whole word list
/// (a `String`'s `(ptr, len)` pair, so a `String` can cross a branch merge)
/// took `lib.rs` from 594 to 627, over the cap; rather than widen it, the whole
/// Floor CFG → Cranelift walk (`ReturnMode`, `emit_cfg_body`,
/// `bind_block_params`, `emit_terminator`, the two return emitters) moved to
/// the new sibling `cfg.rs` — 345 + 315. The cap cannot ratchet DOWN even so:
/// `mock_state.rs` is untouched and sits exactly at 594, which is what the
/// number has tracked since FS-test. Tighten when `mock_state.rs` shrinks.
/// D1, the writable bounded collection (2026-08-16): `ck_lower` 543 → 540.
/// Three files sat at or over the cap the moment the mutable list local
/// landed, and each split at a real seam rather than widening the number:
/// `record_lower.rs`'s tail — the frame base, the two stores, the local ref —
/// was never record-shaped and became `frame.rs` (every tier reaches for it);
/// the list local's BINDING and element STORE left `list_lower.rs` for
/// `list_store.rs`, leaving construction, the index-read, and the element
/// addressing both halves share; and `ListMethods` moved out of the module
/// root into `list_lower.rs`, where the rest of the list vocabulary already
/// lives. The crate's worst file is now `lower.rs` at 540 and the cap follows
/// it down. `ck_codegen` untouched — D1 emits no node the backend had not
/// already been given.
///
/// Record list elements (2026-08-17): cap UNCHANGED at 540, and the seam moved
/// instead. Teaching the index-read to yield a record element pushed
/// `list_lower.rs` to 569, so the read left it: `list_store.rs` became
/// `list_slot.rs` and took the read in with the write, which is where the read
/// belonged anyway — the two share `element_address`, and the module header now
/// states that as its reason for existing. `lower.rs` is still the crate's worst
/// file at exactly 540, which is why the read joined an existing module rather
/// than opening a new one: one more `mod` line in that hub is one line over the
/// cap. The next `ck_lower` module to be added has to split `lower.rs` first.
///
/// The lambda wall (2026-09-29): 540 → 539. `LowerError::Lambda` pushed
/// `lower/error.rs` to 544, so its long `Display` renderings moved to
/// `lower/error/render.rs`. `lower.rs` is 474 now; the worst file is
/// `lower/mut_lower.rs` at 539.
///
/// A list works in every position (2026-09-29, `redesign_lists.md` V1): both
/// ratchet DOWN. `ck_codegen` 594 -> 574: its list tier (`list.rs`,
/// `mock_layout.rs`) and its dead mock-state tier (`mock_state.rs`) are
/// deleted, so the worst file is now `user_fn.rs` at 574. `ck_lower` 539 ->
/// 531: the `let mut` list's register key left `mut_lower.rs` (539) for the
/// frame store (`mut_frame.rs`), the list tier split one act per file
/// (`list_copy.rs`, `place.rs`) and the one value copy is `frame_copy.rs`;
/// the worst file is `record_lower.rs` at 531.
pub(crate) const CRATE_FILE_LOC_CAPS: &[(&str, usize)] = &[("ck_codegen", 574), ("ck_lower", 531)];

/// Cap on per-function line count (signature line through closing `}`,
/// inclusive). Tighten when refactors lower the worst-case function.
// sizeof slice (2026-07-22): 80 → 100 for `collect_mem_types` (the `sizeof` fold
// branch folded into the FS4 width walk). TEMPORARY — extract the fold into its
// own fn in the actors-pure cleanup pass and ratchet back down.
// sizes S1a (2026-08-13): that extraction is DONE — both compile-time folds now
// live in `ck_driver::compile::const_fold`, and `collect_mem_types` is 76 lines.
// The cap still cannot move: `ck_types::lift::lift_type_expr` sits at exactly
// 100 and is now the sole binding function. So the debt this note recorded is
// discharged, and the cap is once again AT the measured worst case rather than
// above it. Tighten when `lift_type_expr` is split.
pub(crate) const MAX_FN_LOC: usize = 100;

/// Per-crate fn-LoC ratchets; same override-only-tightens rule as
/// [`CRATE_FILE_LOC_CAPS`]. LC0 crate split (2026-07-02): each side ratchets at
/// its worst-case function at the split — `ck_lower::lower::lower_expr` at 76,
/// `ck_codegen::emit_fn_main_object` at 75.
/// LC2 (2026-07-02): both tightened to the new measured worsts — 73/73
/// (`ck_lower::lower::lower_expr`, `ck_codegen::record::emit_scalar_value`).
/// LC3 (2026-07-02): tightened again to 72/71 (`ck_codegen`'s worst is now
/// `test_object::emit_tests_object`; `ck_lower`'s is `match_lower::lower_match`
/// — `lower_expr` shrank as its record arms moved to `record_lower`).
/// LC4 (2026-07-02): both held at the measured worst — `ck_codegen` 72
/// (`emit_tests_object`, unchanged) and `ck_lower` 71 (`lower_expr` and
/// `lower_match` both sit exactly at it; the new list/concat desugarings all
/// landed below the cap).
/// LC5 (2026-07-02): both held — `lower_expr`'s new variant arms were
/// extracted to `payload_lower::{lower_ref_expr,lower_call_expr}` so it stays
/// exactly at 71; `ck_codegen` untouched.
/// LC6/LC7 (2026-07-02): both held — the LC6 stamping lives in the driver
/// (`resolve_fn_main` / `collect_user_fns` split under the global cap there),
/// and the LC7 emit arms (`indirect.rs`) all land well below the caps.
pub(crate) const CRATE_FN_LOC_CAPS: &[(&str, usize)] = &[("ck_codegen", 72), ("ck_lower", 71)];

/// The file-LoC cap for `crate_name`: its [`CRATE_FILE_LOC_CAPS`] row, else the
/// global [`MAX_FILE_LOC`].
pub(crate) fn file_loc_cap(crate_name: &str) -> usize {
    CRATE_FILE_LOC_CAPS
        .iter()
        .find(|(c, _)| *c == crate_name)
        .map_or(MAX_FILE_LOC, |&(_, cap)| cap)
}

/// The fn-LoC cap for `crate_name`: its [`CRATE_FN_LOC_CAPS`] row, else the
/// global [`MAX_FN_LOC`].
pub(crate) fn fn_loc_cap(crate_name: &str) -> usize {
    CRATE_FN_LOC_CAPS
        .iter()
        .find(|(c, _)| *c == crate_name)
        .map_or(MAX_FN_LOC, |&(_, cap)| cap)
}

/// Functions exempt from R4. Each entry is `(crate, relative_path, fn_name)`
/// with a comment explaining why splitting would harm clarity. New entries
/// must be justified in code review per the project allow-list policy.
pub(crate) const R4_ALLOWLIST: &[(&str, &str, &str)] = &[
    // `LowerError`'s Display impl: one `write!` arm per error variant — the
    // match GROWS with the enum by design (MA1.1's `LoopUnsupported` tipped
    // it over), and splitting the match would scatter the variant messages
    // away from the enum they explain.
    ("ck_lower", "src/lower/error.rs", "fmt"),
    // The synthesis dispatcher: one delegating arm per HIR `ExprKind` — the
    // match GROWS with the HIR by design (MA3c-2a's `WithMut` tipped it
    // over) and every arm already delegates to a routed helper; splitting
    // the dispatch would hide which kinds are typed.
    ("ck_types", "src/check.rs", "synth_uncached"),
    // A coherence-resolver unit test whose fixture grew by the const-eval-context
    // setup the resolver now takes (OQ#25); a test body reads best whole. Moved
    // from `src/coherence.rs` to the sibling `src/coherence_tests.rs` (R-det
    // slice, 2026-08-10) when that file's test module was split out to hold
    // `coherence.rs` under its R3 cap — a path correction, not a new exemption.
    (
        "ck_types",
        "src/coherence_tests.rs",
        "non_primary_type_parameter_binds_from_the_impl_arguments",
    ),
];

// -- R11: the total-LoC ratchet ----------------------------------------------

/// R11 — the **shrink-only TOTAL-LoC ratchet**, the number the per-file caps
/// cannot see (owner doctrine: reducing Rust's footprint is almost always the
/// best option; `CLAUDE.md` §2, "shrink is the only legal direction").
///
/// R3 caps the WORST FILE, and a worst file is satisfied by RELOCATION: split
/// it, both halves pass, the crate is larger than before. That is not
/// hypothetical — several files in this tree exist explicitly to dodge R3 and
/// say so in their own headers ("split … for the R3 file-LoC cap") — and on
/// 2026-08-14 an audit found the tree had taken **+1,200 net Rust lines**
/// through gates that were all green, because no gate measured a total.
///
/// This one does. Each row is `(path under `crates/`, total lines)`, measured
/// exactly as R3 measures a file — `text.lines().count()` over every `.rs`
/// file beneath the directory, the same helper, so the two rules can never
/// disagree about what a line is. Consistency beats precision here: the number
/// is a ratchet, not a metric.
///
/// **A row is asserted EXACTLY, in both directions** — the `CELL_COUNT` /
/// M1-M2 pattern, because a ratchet that never ratchets is a ceiling, and a
/// ceiling is debt. Over the row is growth and fails. UNDER the row also
/// fails: a shrink that passes silently is a win nobody locked in, and the
/// next feature spends it without anyone deciding to. Lowering the row belongs
/// to the commit that earned it; RAISING one is a conscious, owner-visible
/// edit that adds a justified entry to the log below — never a routine part of
/// landing a feature. The two rows overlap on purpose: the crate total catches
/// growth anywhere in `ck_load`, the `desugar` total keeps that growth from
/// being paid for by shrinking somewhere else in the same crate.
///
/// F1 (2026-08-14) — the seed, and the shrink that paid for it:
/// `ck_load/src/desugar/params.rs` was a SECOND parameter parser (a
/// bracket-depth splitter over the raw `params_text`) standing beside
/// `ck_parser`, which had already parsed the same text into `Param` nodes. It
/// is deleted whole — 176 lines — along with `rewrite.rs`'s third, sloppier
/// reading of the same text; both now read `FnParts::param_names`, off the
/// CST. Both rows are the measured post-F1 values: `ck_load/src` 9204 → 9142,
/// `ck_load/src/desugar` 5296 → 5218.
///
/// 3d (2026-08-14) — the first RAISE, and it is carried, not waved through
/// (orchestrator, owner-visible, veto = revert the merge): the `AssertActor`
/// slice's whole-tree net is −161, but its `ck_load` additions (the test-binary
/// roster read, the entry-shell facts, `is_true`) land here while its
/// deletions (`test_cell.rs`, `test_lower.rs`, `test_facts.rs`) land in
/// `ck_lower` — per-directory rows do not offset across crates, which is the
/// rule seeing precisely. 9142 → 9243 / 5218 → 5232, with the reduction
/// already queued and NAMED: audit finding F3 (Program.ck expands to a real
/// module; boot.rs's eight site-finding fns and the whole-closure re-parse
/// die, −160..−250) brings both rows back below their F1 values. This
/// comment dies when F3's lowering of the rows lands.
///
/// The `Equals` derive (2026-08-18) — the second RAISE, `ck_load/src`
/// 9243 -> 9863 (+620); `ck_load/src/desugar` does NOT move, which is the
/// two-row design working: the growth is new surface, not the desugar total
/// being spent quietly.
///
/// It is carried, not waved through. What it buys: `record … composes Equals`
/// had a coherence ROW and no BODY — the front end resolved `p == q`, typed it
/// `Bool`, and reported the program CLEAN, and codegen then died on
/// `unsupported Floor IR form`. `plan_traits.md` §3 forbids the cheap fix
/// ("there is no compiler-level `==`"), so the derive owes a real
/// hand-writable impl, and the only sanctioned place to write CkLang from the
/// compiler is a load-time source-to-source pass — the §2a actor desugar's
/// own precedent. `ck_load/src/derive.rs` (377) is that pass and
/// `derive/tests.rs` (206) is its unit suite; 37 of the 583 are the
/// module doc, which carries the reason the pass computes derivability itself
/// instead of trusting **E0711**.
///
/// Why it is not payable by deletion today: nothing in `ck_load` duplicates
/// this. The F1 shrink deleted a second PARSER — real duplication — and F3's
/// queued −160..−250 (`Program.ck` expands to a real module) still stands and
/// still lands in this same row, which is where this raise should be paid
/// back. If the owner would rather not carry it: the veto is to revert, and
/// the fallback is the cell going back to `STATUS: BROKEN` with
/// `BROKEN_CELL_COUNT` rising by one (78 -> 79). It read "returning to 43"
/// until the 2026-08-19 marker retrofit re-based that count, and 74 -> 75 until
/// the 2026-08-20 string sweep re-based it again; the fallback is
/// one cell either way, and the absolute number was never the point.
///
/// The `config` block (2026-09-29) — the third RAISE, `ck_load/src` 9863 ->
/// 9968 (+105); `ck_load/src/desugar` does not move. Owner rulings: a
/// manifest parses and its errors are errors, and the roots live in a
/// `config { … }` block that `project.ck` and `config.{env}.ck` both hold.
/// What lands here is the loader's share only: `config.rs` (67: which parser a
/// page takes, and the two checks that need text the parser lacks, the head
/// word and where a block may sit), `read_env_configs` (27, the entry's
/// environment files join the load so they parse under the one production),
/// and 11 in `loader.rs` / `lib.rs`. The projection went to `ck_syntax`
/// (`config_block.rs`) and the schema check to `ck_driver`, where the
/// token-scanning `config.rs` it replaces lived. Not payable by deletion in
/// this crate: nothing here read a config file before. F3's queued
/// `Program.ck` shrink still lands in this row.
///
/// `Project` (2026-09-29) — the fourth RAISE, `ck_load/src` 9968 -> 10017
/// (+49); `desugar` does not move. Owner ruling: the entry's `project.ck` is
/// an ordinary module, linked as `Project`. `loader.rs` +10: the
/// `LoadedKind::Project` variant, `module_files` yielding it, and
/// `read_manifest` choosing it for the entry only. `loader/tests.rs` +39: the
/// test that only the ENTRY manifest joins (a dependency's would be a second
/// `Project`), and the FileId-order expectation that now includes it.
///
/// The roster moves into `config` (2026-09-29) — a SHRINK, `ck_load/src`
/// 10017 -> 9993. `Program.ck` is an ordinary module, so the reserved file
/// name, its `const` reader, and the per-file manifest ingest go; the rows are
/// read off `config`'s `instances` value (`ck_syntax::config_value`). This is
/// not F3: `boot.rs`'s site finders and the whole-closure re-parse stand.
///
/// The entry is `config`'s `main` (2026-09-29) — a SHRINK, 9993 -> 9964. The
/// loader keeps only the entry itself (`loader/entry.rs`), because the boot
/// shell's hand-off is expanded at load time; E0608 and the new E0614 moved
/// to `ck_driver::compile::entry_abi` beside E0763, and the `tests` flag that
/// only E0608 read went with them. `desugar` holds at 5232.
///
/// The boot shell answers the entry's exit code (2026-09-29): `ck_load/src`
/// holds at 9964, `desugar` 5232 -> 5228. The loader reads whether the entry
/// answers `Int` (`loader/entry.rs`, +4) and the entry site emits the shell's
/// tail; one `boot.rs` test helper that only threaded arguments is folded.
///
/// A `with mut` root is a writable binding (2026-09-29, ruling R16 in
/// `redesign_lists.md`) — a RAISE, `ck_load/src` 9964 -> 9971 (+7), while
/// `desugar` shrinks 5228 -> 5225. The checker refuses a place path rooted at a
/// plain `let` or a parameter (E0746), and the one parameter that stays
/// writable, the actor receiver, is known only to the expansion that writes
/// it: `members::receiver_param` marks the binder (-3, its doc shortened),
/// `desugar.rs` carries the marks (+5) and `loader.rs` hands them to the
/// checker (+5). Not payable by deletion here: nothing in the loader carried a
/// receiver before, and no other channel names a parameter.
pub(crate) const TOTAL_LOC_RATCHETS: &[(&str, usize)] =
    &[("ck_load/src", 9971), ("ck_load/src/desugar", 5225)];

#[test]
fn r11_every_directory_total_equals_its_ratchet() {
    let root = super::workspace_root().join("crates");
    let mut grew = Vec::new();
    let mut shrank = Vec::new();
    for &(dir, ratchet) in TOTAL_LOC_RATCHETS {
        let mut files = Vec::new();
        super::collect_rs_files(&root.join(dir), &mut files);
        assert!(
            !files.is_empty(),
            "R11 row `{dir}` matches no `.rs` file — a renamed or moved \
             directory silently disables its ratchet. Fix the row."
        );
        let total: usize = files
            .iter()
            .map(|p| {
                std::fs::read_to_string(p)
                    .unwrap_or_else(|e| panic!("failed to read {p:?}: {e}"))
                    .lines()
                    .count()
            })
            .sum();
        match total.cmp(&ratchet) {
            std::cmp::Ordering::Greater => grew.push(format!(
                "{dir}: {total} lines, ratchet {ratchet} (+{})",
                total - ratchet
            )),
            std::cmp::Ordering::Less => shrank.push(format!(
                "{dir}: {total} lines, ratchet {ratchet} (-{}) — the tree \
                 shrank: lower the row to {total} in this commit so the win \
                 is locked in",
                ratchet - total
            )),
            std::cmp::Ordering::Equal => {}
        }
    }
    assert!(
        grew.is_empty(),
        "architectural-rule R11 violated (total LoC GREW):\n  - {}\n\n\
         This is the gate the per-file R3 cap cannot be: splitting the file \
         does NOT resolve it. Resolve by: (a) deleting Rust — a second parser, \
         a per-type special case, a name probe — or re-expressing it as CkLang \
         (CLAUDE.md §2), or (b) raising the row in TOTAL_LOC_RATCHETS with a \
         written justification in its doc log, which is an owner-visible \
         architectural decision and never a routine part of landing a feature.",
        grew.join("\n  - ")
    );
    assert!(
        shrank.is_empty(),
        "architectural-rule R11 violated (the ratchet did not ratchet):\n  - \
         {}\n\n\
         A shrink that passes silently is a win nobody locked in — the next \
         feature spends it without anyone deciding to. Edit the row, in the \
         commit that earned it.",
        shrank.join("\n  - ")
    );
}
