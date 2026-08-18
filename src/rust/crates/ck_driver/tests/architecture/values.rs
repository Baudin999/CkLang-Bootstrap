//! V1/V2 — the value-type rules (`plan_values_02.md` §1), error-level like
//! every rule in this harness:
//!
//!   V1: no per-type domain gate. `bit` (like every scalar) TRUNCATES —
//!       `let i: bit = 5` is `5 & 1`, no check (§1.6) — so the deleted
//!       `check_bit_literal_domain` / `E0740` per-type gate must never
//!       reappear in any crate's production source. A gap is closed with the
//!       generic coercion law, never a type-named range check; this test makes
//!       the regrowth of the gate a red build, not a review note.
//!
//!   V2: no pin channel. A literal SELF-TYPES (§1.1) and a value reaches a
//!       written target only through the ONE `coerce` entry (§1.3, "the one
//!       architectural move") — so the deleted checker pin
//!       (`initializer_pins_to`, which retyped a literal to its annotation)
//!       and the deleted width-folding const readers (`lit_int_ty` /
//!       `lit_float_ty`, which baked a target width into the literal's const
//!       instead of wrapping it in the coercion) must never reappear in any
//!       crate's production source. Their return is the pin channel returning.

use std::fs;
use std::path::PathBuf;

use super::workspace_root;

/// The tokens that spell the deleted per-type domain gate. `check_bit_literal_domain`
/// was the checker method; `E0740` / `e0740` was its diagnostic. None has any
/// legitimate use in production code — their presence *is* the gate returning.
const BANNED_DOMAIN_GATE: &[&str] = &["check_bit_literal_domain", "E0740", "e0740"];

/// The tokens that spell the deleted pin channel (V2). `initializer_pins_to`
/// was the checker method that retyped a `let` initializer literal to its
/// annotation; `lit_int_ty` / `lit_float_ty` were the lowering readers that
/// folded a pinned width into the literal's const instead of wrapping it in
/// the one `coerce`. None has any legitimate use in production code — their
/// presence *is* the pin channel returning.
const BANNED_PIN_CHANNEL: &[&str] = &["initializer_pins_to", "lit_int_ty", "lit_float_ty"];

/// Every production `.rs` file under `crates/*/src` (test trees excluded — a
/// test fixture may still describe the gate's absence), returned as
/// `(path, source)`.
///
/// `pub(super)` so the S1 size-construction rule (`mod sizes`) scans the same
/// file set rather than growing a third copy of this walk.
pub(super) fn all_production_sources() -> Vec<(PathBuf, String)> {
    let crates_dir = workspace_root().join("crates");
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = fs::read_dir(&crates_dir)
        .expect("read crates/ dir")
        .flatten()
        .map(|e| e.path().join("src"))
        .filter(|p| p.is_dir())
        .collect();
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read crate src").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let src = fs::read_to_string(&path).expect("read source");
                out.push((path, src));
            }
        }
    }
    out.sort();
    assert!(
        !out.is_empty(),
        "no production sources found under crates/*/src"
    );
    out
}

/// Every `path:line` in production source containing one of `banned`,
/// annotated with `why`. The rule bans CODE, not prose: a comment may cite a
/// deleted construct to explain its absence (this file does), so comment
/// lines are skipped.
fn banned_token_violations(banned: &[&str], why: &str) -> Vec<String> {
    let mut violations = Vec::new();
    for (path, src) in all_production_sources() {
        for (i, line) in src.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for needle in banned {
                if line.contains(needle) {
                    violations.push(format!(
                        "{}:{}: `{needle}` in production code — {why}",
                        path.display(),
                        i + 1
                    ));
                }
            }
        }
    }
    violations
}

#[test]
fn v1_no_bit_domain_gate() {
    let violations = banned_token_violations(
        BANNED_DOMAIN_GATE,
        "the per-type `bit` domain gate is deleted; `bit` truncates like every \
         scalar (plan_values_02.md §1.6), it gets no gate `ireduce` does not \
         already impose",
    );
    assert!(
        violations.is_empty(),
        "architectural-rule V1 violated (the `bit` per-type domain gate \
         reappeared — plan_values_02.md §1.6):\n  - {}",
        violations.join("\n  - ")
    );
}

#[test]
fn v2_no_pin_channel() {
    let violations = banned_token_violations(
        BANNED_PIN_CHANNEL,
        "the pin channel is deleted; a literal self-types (plan_values_02.md \
         §1.1) and a value reaches a written target only through the ONE \
         `coerce` entry (§1.3), never a checker retype or a width-folded const",
    );
    assert!(
        violations.is_empty(),
        "architectural-rule V2 violated (the pin channel reappeared — \
         plan_values_02.md §1.1/§1.3):\n  - {}",
        violations.join("\n  - ")
    );
}

/// V3 (`plan_parameters.md` §8.6) — the value-type ABI/lowering **decision
/// path**: the files where a value's machine crossing (its `ValueRepr`, its
/// word list, its two-word `String` handle) is chosen. A parameterized value
/// type (`String<N>`, `List<T, N>`, …) reaches machine code by the well-known
/// `TypeId` / shape, NEVER a `match type_name` / `== "String"` — the parameter
/// is data in the declaration, never compiler-known-by-name (values V4:
/// `String` is `Interner::string_id()`, threaded like `RecordLayouts`). The
/// sanctioned name→id binding lives ONE tier up, in the checker/resolver
/// (`check_lit`, `lift`, `ck_resolve`) — deliberately outside this set. This is
/// the parameterized-type companion to R5 (which scans the FC-a record ABI
/// path); it extends the guard to the `String`/collection recognition sites.
const V3_PARAM_ABI_PATH: &[&str] = &[
    // The frame-layout law, both halves: the classifier and the Floor IR read
    // surface it classifies over (split at the L0 descriptor slice, R3 cap).
    "ck_lower/src/layout/mod.rs",
    "ck_lower/src/layout/exprs.rs",
    // (operators B2: `binop_lower.rs` is deleted — `+`/`==`/… are `MethodCall`s
    // that reach the floor through trait impls, no ABI decision path of their own.)
    "ck_lower/src/lower/raise_prop.rs",
    "ck_codegen/src/user_fn.rs",
    "ck_codegen/src/value.rs",
];

/// The parameterized stdlib value-type names a name-keyed arm would branch on
/// (plus the `EmptyString` empty former). A code string literal spelling any of
/// these in the ABI decision path is the tell of a `== "String"` selection.
const V3_PARAM_TYPE_NAMES: &[&str] = &["String", "EmptyString", "List", "Map", "Set"];

#[test]
fn v3_parameterized_type_reaches_machine_by_id_never_a_type_name() {
    let root = workspace_root();
    let mut violations = Vec::new();
    for rel in V3_PARAM_ABI_PATH {
        let path = root.join("crates").join(rel);
        let src = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        for lit in super::scan::code_string_literals(&src) {
            if V3_PARAM_TYPE_NAMES.contains(&lit.as_str()) {
                violations.push(format!("  - {rel}: type-name string literal {lit:?}"));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule V3 violated (a parameterized value type reaches \
         machine code through a name-keyed arm — plan_parameters.md §8.6; the \
         crossing must select on the well-known `TypeId`/shape, never a type \
         name):\n{}",
        violations.join("\n")
    );
}

// -- V4: the two turbofish surfaces stay distinct (plan_values_02.md §1b) -----

/// The one file that reads both turbofish surfaces off the CST — the §1b split
/// (the turbofish slice) lives entirely here, so V4 scopes to it.
const V4_TWO_SURFACE_FILE: &str = "ck_types/src/value_turbofish.rs";

/// The CST node kind the `::<…>` SPECIALIZATION surface reads (`ck_lex::SyntaxKind`).
const V4_SPECIALIZATION_NODE: &str = "Turbofish";

/// The CST node kind the `::Type` COERCION surface reads.
const V4_COERCION_NODE: &str = "CoercionTarget";

/// The dedicated COERCION readers — the leaf helpers that extract the `::Type`
/// target node (`x::u8`, `"hi"::String`, `[]::List<Int, 2>`). They read a
/// [`V4_COERCION_NODE`] and must NEVER reach for a [`V4_SPECIALIZATION_NODE`].
/// (The dispatcher `synth_*` fns legitimately name BOTH kinds — they route each
/// surface AND raise E0747 on a mis-spelled `::<…>` on a non-generic receiver —
/// so only the single-surface leaf readers are scoped here.)
const V4_COERCION_READERS: &[&str] = &["coercion_target_ref", "coercion_target_segment"];

/// The dedicated SPECIALIZATION reader — the leaf helper that extracts the
/// variant `::<…>` node (`[]::<Int>`, `{}::<Admin>`, variant pins, all
/// untouched by the slice). It reads a [`V4_SPECIALIZATION_NODE`] and must NEVER
/// reach for a [`V4_COERCION_NODE`].
const V4_SPECIALIZATION_READERS: &[&str] = &["find_variant_turbofish"];

/// Every non-comment line inside `reader`'s body (located in `src` via the R4
/// fn-body scanner) that names the `banned` CST-node token — the tell that a
/// single-surface §1b reader cross-wired to the OTHER surface's node. A `reader`
/// that cannot be found is itself a violation: V4 anchors on a real function, so
/// a rename/delete must consciously update the rule, never silently void it.
fn v4_cross_wire_lines(src: &str, reader: &str, banned: &str) -> Vec<String> {
    let bodies = super::scan::find_function_bodies(src);
    let Some((_, start, end)) = bodies.iter().find(|(n, _, _)| n == reader) else {
        return vec![format!(
            "reader `{reader}` not found in {V4_TWO_SURFACE_FILE} \
             (renamed/deleted — update V4 to match)"
        )];
    };
    src.lines()
        .enumerate()
        .skip(start - 1)
        .take(end - start + 1)
        .filter(|(_, l)| !l.trim_start().starts_with("//"))
        .filter(|(_, l)| l.contains(banned))
        .map(|(i, _)| {
            format!(
                "{V4_TWO_SURFACE_FILE}:{}: reader `{reader}` reads a `{banned}` node",
                i + 1
            )
        })
        .collect()
}

/// V4 (`plan_values_02.md` §1b, the turbofish slice) — the two turbofish
/// surfaces stay DISTINCT at the CST-read boundary. `::` after a value carries
/// two operators told apart by the first character: `::<…>` SPECIALIZATION
/// (a [`V4_SPECIALIZATION_NODE`] node) fills a value's own open generic and
/// never changes it; `::Type` COERCION (a [`V4_COERCION_NODE`] node) converts
/// the value into the named target. One mechanism, two surfaces — both route
/// into the same `synth_*` functions — but the dedicated single-surface leaf
/// READERS must never cross-wire: a coercion reader that reached for a
/// `Turbofish`, or the specialization variant reader that reached for a
/// `CoercionTarget`, would collapse the two operators back into one and
/// resurrect the angle-bracket ambiguity the slice deleted. Red-proof: point
/// `coercion_target_ref` at `SyntaxKind::Turbofish` and this fails; restore it
/// and it passes.
#[test]
fn v4_two_turbofish_surfaces_stay_distinct() {
    let src = fs::read_to_string(workspace_root().join("crates").join(V4_TWO_SURFACE_FILE))
        .unwrap_or_else(|e| panic!("read {V4_TWO_SURFACE_FILE}: {e}"));
    let mut violations = Vec::new();
    for reader in V4_COERCION_READERS {
        violations.extend(v4_cross_wire_lines(&src, reader, V4_SPECIALIZATION_NODE));
    }
    for reader in V4_SPECIALIZATION_READERS {
        violations.extend(v4_cross_wire_lines(&src, reader, V4_COERCION_NODE));
    }
    assert!(
        violations.is_empty(),
        "architectural-rule V4 violated (a §1b turbofish surface reader cross-wired \
         to the other surface's CST node — plan_values_02.md §1b):\n  - {}",
        violations.join("\n  - ")
    );
}

/// The token that spells the deleted 4-bucket scalar-width enum (V5, the
/// scalar-repr collapse; debt #43). `ScalarKind` was the `{ Int, Str, Variant,
/// Byte }` shim the FS4 `mem_types` channel + the mock-state layout carried
/// instead of a width — integer-only, no float leg, and it dropped `u16`/`u32`
/// and every float width to `None` (the `load::<u32>` "unsupported Floor IR
/// form"). It is deleted, not renamed: the width/repr channel now carries the
/// GENERAL [`ck_lower::layout::ValueRepr`], whose `Scalar(LeafRepr)` leg covers
/// EVERY leaf width by the one generic `(float, size)` law. Any reappearance of
/// the token — or a new 4-bucket width enum under a different name — is the shim
/// re-forming; codegen derives Cranelift types off the repr's fields, never a
/// bucket match.
const BANNED_SCALAR_BUCKET: &[&str] = &["ScalarKind"];

#[test]
fn v5_no_scalar_kind_width_bucket() {
    let violations = banned_token_violations(
        BANNED_SCALAR_BUCKET,
        "the 4-bucket scalar-width enum is deleted (the scalar-repr collapse, \
         debt #43); the width/repr channel carries the general `ValueRepr` — \
         every leaf width rides `ValueRepr::Scalar(LeafRepr)`, so no bucket enum \
         (under any name) re-forms and no width drops to `None`",
    );
    assert!(
        violations.is_empty(),
        "architectural-rule V5 violated (the `ScalarKind` width-bucket enum \
         reappeared — the scalar-repr collapse, debt #43):\n  - {}",
        violations.join("\n  - ")
    );
}

/// The banned string literals proving the const-eval engine matches on an
/// operator glyph, a trait name, a stdlib type name, a world-type name, or a
/// literal marker — the forbidden shape (`resolve(...) == "Name"` / a `match` on
/// a glyph / a `# -> Color` map). The engine keys ONLY on method Symbols
/// coherence resolves and the opcode strings the leaf-fold table folds. (This
/// file names them below; R8 scans only the engine files, so this test's own
/// text is exempt.) Opcode strings (`"iadd"`, …) are deliberately NOT banned —
/// the leaf-fold table is the one sanctioned per-opcode map codegen emits.
const R8_BANNED_CONST_EVAL_LITERALS: &[&str] = &[
    // operator glyphs
    "\"+\"",
    "\"++\"",
    "\"-\"",
    "\"*\"",
    "\"/\"",
    "\"%\"",
    // binary-op / comparison trait names
    "\"Add\"",
    "\"Sub\"",
    "\"Mul\"",
    "\"Div\"",
    "\"Concat\"",
    "\"Equals\"",
    // stdlib type names
    "\"String\"",
    "\"List\"",
    // world-type names (slice 8d, owner-ratified 2026-07-20): a `newtype`'s
    // literal claim lives in `Types.ck` / `LiteralDSL.ck` as CkLang; the engine
    // must never key on a world-type name to fold its `from_literal`.
    "\"Color\"",
    "\"Money\"",
    "\"Geo\"",
    "\"Date\"",
    "\"Time\"",
    "\"DateTime\"",
    "\"TimeSpan\"",
    "\"DateSpan\"",
    // literal marker content: the sigils / keywords a claim triggers on. Marker
    // content flows from the settled claim table (source bytes) at runtime —
    // never a Rust `# -> Color` / `USD -> Money` map in the content-free engine.
    "\"USD\"",
    "\"EUR\"",
    "\"°\"",
    "'#'",
];

/// The const-eval engine's content-free source files — the size-arithmetic fold
/// (`const_eval.rs`) AND the bounded HIR evaluator (`bounded_eval.rs`, the
/// `LiteralDSL.ck` matcher's compile-time interpreter, `plan_literals` slice 8b),
/// with its value model (`bounded_eval_model.rs`) and its prepare pass
/// (`prepared_body.rs`, the once-per-provider walk that settles every callee /
/// literal / head the interpreter reads — owner 2026-08-10).
/// All are pinned content-free by R8: none may embed an operator glyph, a
/// trait name, a stdlib type name, a char-class table, a marker char, or any
/// pattern/literal content. The interpreter keys ONLY on opcode strings + HIR
/// shape; every literal value is decoded from a source span, every method target
/// / turbofish width / variant head from a settled side-table.
const R8_ENGINE_FILES: &[&str] = &[
    "const_eval.rs",
    "bounded_eval.rs",
    "bounded_eval_model.rs",
    "prepared_body.rs",
];

/// R8 (const-parameterised impl generics OQ#25, extended for slice 8b): the
/// const-eval engine files stay content-free — they never match on an operator
/// glyph, a trait name, or a stdlib type name. The size-arithmetic fold and the
/// bounded evaluator route through coherence (method Symbols), the sanctioned
/// opcode leaf-fold table (opcode strings), and settled side-tables only. No
/// pattern grammar ever enters Rust: no `Form` enum, no char-class table, no
/// marker string, no literal content. Red-proof: inserting `if name == "Add" {
/// }` into either engine file makes this fail; removing it restores green.
#[test]
fn r8_const_eval_engine_matches_no_glyph_trait_or_type_name() {
    let dir = workspace_root().join("crates").join("ck_types").join("src");
    let mut violations = Vec::new();
    for file in R8_ENGINE_FILES {
        let path = dir.join(file);
        let text =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {path:?}: {e}"));
        for banned in R8_BANNED_CONST_EVAL_LITERALS {
            if text.contains(banned) {
                violations.push(format!(
                    "  - {file} matches on the banned literal {banned} \
                     (operator glyph / trait name / type name) — the engine must key \
                     on method Symbols (coherence) and opcode strings only"
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule R8 violated (const-eval engine is not content-free):\n{}",
        violations.join("\n")
    );
}

/// V6 (CLAUDE.md tell #5) — a stdlib type is recognized by its canonical
/// `TypeId` (the nominal roster / `Interner::string_id()`), NEVER by a
/// `resolve(...) == "String"` name/source comparison. The four surviving such
/// probes — the `String`/`EmptyString` lift fallbacks in `ck_types` and the
/// kernel/state `Region` text-matches in `ck_driver` — died in the probe-kill
/// slice; this rule keeps them dead across EVERY production crate, where V3
/// covered only the `ck_lower`/`ck_codegen` ABI path.
///
/// The scan targets the PROBE SHAPE — a `"String"` / `"EmptyString"` / `"Region"`
/// string literal flanked by `==` or `!=` — not the bare literal: a FORWARD
/// roster lookup (`interner.symbol("Region")`, `intern(...)`, the sanctioned
/// resolution path) and a diagnostic string are legitimate and untouched.
/// "List" is deliberately ABSENT, with a dated reason rather than silence: adding
/// it flags one real violation, `ck_types::loops::iterable_element_type`'s
/// `== "List"` head probe, and switching that to the canonical id was measured to
/// BREAK four front-end fixtures (a bounded `List<Int, 4>` reported not-iterable,
/// E0733) because `register_list_id` is last-write-wins and never fires for a
/// locally declared `newtype List` in the single-page fixture harness. The name is
/// added here in the same slice that stabilizes that registration — see the
/// FOLLOW-UP comment at the probe itself.
const V6_PROBE_NAMES: &[&str] = &["String", "EmptyString", "Region"];

/// V6b (values-determinism) — the well-known value types are reached by their
/// canonical `TypeId`, never by looking their NAME up in a module's scope.
///
/// V6 above bans the `== "String"` probe shape but deliberately permits a forward
/// name lookup, and that exemption hid a live defect for as long as it existed:
/// `ck_types::lift::list_literal_nominal` reached `List` through
/// `scope.lookup(interner.intern("List"))`. An app module imports nothing — a
/// cross-unit type reference binds through the project-global roster — so that
/// lookup **always misses**. `compile::sizing::list_type_id` had already written
/// this down verbatim ("a per-module scope lookup for `List` always misses ... a
/// silently wrong number in a tool whose whole value is the number") and fixed it
/// in the sizing path, while the checker kept the broken shape. The cost was not
/// a wrong number: it was `Ty::Unknown` on **every list literal in the language**,
/// which absorbs every assignability tie, so `fn f() -> Int { [1, 2, 3] }`
/// type-checked clean, `List<Int, 2>` accepted eight elements, and every list
/// allocation was unpriceable — compile-time size determinism, gone, silently.
///
/// The scan is the pair: `intern("<Name>")` on a line that also mentions `lookup`.
/// A canonical read (`interner.list_id()`, `interner.string_id()`) has no name
/// literal and never matches; the sanctioned registration in the allow-listed
/// file below is where the one name→id binding lives.
const V6B_SCOPE_LOOKUP_NAMES: &[&str] = &["String", "EmptyString", "List"];

/// The one production file exempt from V6b: the same sanctioned N1 binding V6
/// exempts. `alloc_newtype` compares the declared name once, to BIND the id every
/// id-keyed read downstream then uses.
const V6B_ALLOWED_FILES: &[&str] = &["ck_resolve/src/lib.rs"];

#[test]
fn v6b_well_known_value_types_are_never_reached_by_a_scope_lookup() {
    let mut violations = Vec::new();
    for (path, src) in all_production_sources() {
        let display = path.to_string_lossy();
        if V6B_ALLOWED_FILES.iter().any(|a| display.ends_with(*a)) {
            continue;
        }
        for (i, line) in src.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            if !compact.contains("lookup") {
                continue;
            }
            for name in V6B_SCOPE_LOOKUP_NAMES {
                if compact.contains(&format!("intern(\"{name}\")")) {
                    violations.push(format!(
                        "  - {}:{}: `lookup(intern(\"{name}\"))` — an app module imports \
                         nothing, so a per-module scope lookup for a stdlib type ALWAYS \
                         misses. Read the canonical id (`interner.{}_id()`) instead; a \
                         miss here degrades to `Ty::Unknown`, which absorbs every tie \
                         and silently throws the compile-time bound away.",
                        path.display(),
                        i + 1,
                        name.to_lowercase()
                    ));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "architectural-rule V6b violated (a well-known value type is reached by a \
         per-module scope lookup of its name rather than its canonical `TypeId`):\n{}",
        violations.join("\n")
    );
}

/// The one production file exempt from V6: the sanctioned N1 name→id binding
/// (`plan_values_02.md` §5). `alloc_newtype` / `alloc_record` tie the declared
/// `String` / `EmptyString` name to its well-known `TypeId` here with the only
/// owner-sanctioned name comparison — the source every id-keyed recognition
/// downstream depends on. Matched by path suffix.
const V6_ALLOWED_FILES: &[&str] = &["ck_resolve/src/lib.rs"];

/// The `==`/`!=` probe needles for one type name, whitespace-stripped so
/// rustfmt spacing (`x == "String"`) and any other spacing collapse to the same
/// canonical form. A forward lookup (`symbol("String")`) has no adjacent
/// comparison operator and never matches.
fn v6_probe_needles(name: &str) -> [String; 4] {
    [
        format!("==\"{name}\""),
        format!("!=\"{name}\""),
        format!("\"{name}\"=="),
        format!("\"{name}\"!="),
    ]
}

#[test]
fn v6_stdlib_type_recognized_by_id_never_a_name_probe() {
    let mut violations = Vec::new();
    let mut seen_allowed: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for (path, src) in all_production_sources() {
        let display = path.to_string_lossy();
        let allowed = V6_ALLOWED_FILES
            .iter()
            .find(|a| display.ends_with(*a))
            .copied();
        for (i, line) in src.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            for name in V6_PROBE_NAMES {
                if v6_probe_needles(name)
                    .iter()
                    .any(|needle| compact.contains(needle.as_str()))
                {
                    match allowed {
                        Some(a) => {
                            seen_allowed.insert(a);
                        }
                        None => violations.push(format!(
                            "  - {}:{}: `== \"{name}\"` name probe — recognize the \
                             type by its `TypeId` (nominal roster / `string_id()`), \
                             never a name comparison",
                            path.display(),
                            i + 1
                        )),
                    }
                }
            }
        }
    }
    // A stale allow-list entry is invisible debt (CLAUDE.md): each exempt file
    // must still carry a real probe, else the exemption is deleted.
    let stale: Vec<&&str> = V6_ALLOWED_FILES
        .iter()
        .filter(|a| !seen_allowed.contains(**a))
        .collect();
    assert!(
        stale.is_empty(),
        "architectural-rule V6 allow-list is stale (no name-probe found in the \
         exempt file — delete the entry):\n  - {stale:?}"
    );
    assert!(
        violations.is_empty(),
        "architectural-rule V6 violated (a stdlib type is recognized by a \
         `== \"Name\"` name probe rather than its `TypeId` — CLAUDE.md tell #5):\n{}",
        violations.join("\n")
    );
}
