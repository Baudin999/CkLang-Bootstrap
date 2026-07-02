//! The codegen-side **resolution maps** the driver settles off the interner /
//! closure and hands down to `ck_lower` — split out of [`super`] (the compile
//! root) to keep it under the file-LoC cap (R3).
//!
//! `ck_lower` must not depend on `ck_resolve`, so the driver — which holds the
//! resolved bodies, the `= intrinsic` marker, and the interner's `data_info` —
//! builds these tables and passes them in. Codegen / the pass only *read* them;
//! neither re-derives a nominal fact. Three maps live here:
//! [`build_intrinsic_targets`] (which callees are floor intrinsics + their
//! `(module, op)` names), [`build_variant_tags`] (each bare variant's tag), and
//! [`build_match_arm_tags`] (each bare-variant match-arm head's tag — since LC2
//! a **lowering-pass** input, built from the HIR *before* the body lowers).

use std::collections::HashMap;

use ck_codegen::{IntrinsicTargets, VariantTags};
use ck_hir::{Interner, ItemRef, ModuleScope, TypeId};
use ck_load::LoadedProject;
use ck_lower::MatchArmTags;
use ck_resolve::LinkedProject;
use ck_syntax::{DeclHead, SyntaxNode, child_nodes};

/// Build the codegen-side intrinsic table over the whole closure: every
/// top-level `= intrinsic`-bodied `fn`, keyed by its resolved [`ck_hir::FnId`] to
/// its `(module, op)` qualified name. Codegen maps that pair to the floor symbol,
/// so a call's intrinsic-ness comes from the callee fn's registered identity, not
/// from the call site's text. Mirrors the resolver's `collect_unknown_intrinsics`
/// scan, but records the target context instead of checking membership.
pub(super) fn build_intrinsic_targets(
    loaded: &LoadedProject,
    linked: &LinkedProject,
    interner: &mut Interner,
) -> IntrinsicTargets {
    let mut targets = IntrinsicTargets::new();
    for f in loaded.module_files() {
        let Some(module_id) = f
            .module_name()
            .and_then(|name| linked.modules.module(interner.intern(name)))
        else {
            continue;
        };
        let Some(scope) = linked.modules.scope(module_id) else {
            continue;
        };
        let Some(module_name) = f.module_name() else {
            continue;
        };
        for node in child_nodes(&f.tree) {
            let Some(DeclHead::Fn(fdecl)) = DeclHead::from_node(node) else {
                continue;
            };
            if !fdecl.is_intrinsic() {
                continue;
            }
            let Some(op) = fdecl.name().map(|n| n.text(&f.src)) else {
                continue;
            };
            if let Some(ItemRef::Fn(fn_id)) = scope.lookup(interner.intern(op)).map(|e| e.item) {
                targets.insert(fn_id, module_name.to_owned(), op.to_owned());
            }
        }
    }
    targets
}

/// Build the codegen-side **variant discriminant** map (P2.3) from the interner:
/// each registered bare-variant `data` value's own [`ck_hir::TypeId`] to its
/// integer tag (its 0-based declaration index). N1 collection (`link_project`)
/// already populated the interner's `data_info`, so this is a pure read; the
/// driver settles the tag and hands it down, keeping `ck_lower` free of any
/// nominal-lookup dependency (mirrors [`build_intrinsic_targets`]).
pub(super) fn build_variant_tags(interner: &Interner) -> VariantTags {
    let mut tags = VariantTags::new();
    for (variant, tag) in interner.variant_tags() {
        tags.insert(variant, tag);
    }
    tags
}

/// Build the R2d **match-arm variant tag** map ([`ck_lower::MatchArmTags`])
/// over one HIR body, **before** it lowers (LC2 — the lowering pass consumes
/// the map to fold each bare-variant arm into a tag compare): for every
/// bare-variant match-arm pattern (a [`ck_hir::PatternKind::Variant`] with no
/// subpatterns), read + resolve its head path off the module CST at the
/// pattern's span ([`ck_types::read_variant_pattern_head`]) to the variant's
/// own [`TypeId`], fold that through the P2.3 variant→tag facts, and record
/// the tag keyed by the pattern span. A payload variant contributes nothing
/// (the pass errors on it honestly — LC5); a head that does not resolve
/// contributes nothing (the pass then reports the missing tag). `ck_lower`
/// stays free of `ck_resolve` / the CST: the driver resolves the head here and
/// hands the tags down, mirroring [`build_variant_tags`].
pub(crate) fn build_match_arm_tags(
    tree: &SyntaxNode,
    src: &str,
    scope: &ModuleScope,
    hir: &ck_hir::Body,
    interner: &mut Interner,
) -> MatchArmTags {
    let tag_of: HashMap<TypeId, i64> = interner.variant_tags().collect();
    let mut arm_tags = MatchArmTags::new();
    for expr in hir.iter() {
        let ck_hir::ExprKind::Match { arms, .. } = &expr.kind else {
            continue;
        };
        for arm in arms {
            let ck_hir::PatternKind::Variant { subpatterns } = &arm.pattern.kind else {
                continue;
            };
            if !subpatterns.is_empty() {
                continue;
            }
            let span = arm.pattern.span;
            if let Some(vid) = ck_types::read_variant_pattern_head(tree, span, src, scope, interner)
                && let Some(&tag) = tag_of.get(&vid)
            {
                arm_tags.insert(span, tag);
            }
        }
    }
    arm_tags
}
