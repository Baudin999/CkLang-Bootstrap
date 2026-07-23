//! The `= intrinsic` body legality scan (**E0309**), split from
//! `bodies/mod.rs` (R3: the scan is a self-contained syntactic pass with no
//! `BodyResolver` state — body resolution stays untouched).

use ck_diag::Diagnostic;
use ck_syntax::{DeclHead, ModuleHeader, SyntaxNode};

use crate::child_nodes;

/// Emit **E0309** for every `= intrinsic`-bodied top-level `fn` that is
/// neither a floor leaf nor an allow-listed condemned compound. Floor
/// membership is the syntactic fact (slice 1): the body names its opcode
/// (`= intrinsic.<opcode>`) and the module is `Floor` — no name→opcode table.
/// A bare `= intrinsic` body (no opcode) is legal only for the ratcheting
/// condemned-compound allow-list (`crate::intrinsics`), each entry owned by
/// the slice that re-expresses it as CkLang. The module name (`mod Name`) is
/// the allow-list key prefix; a malformed file with no header is skipped. A
/// self-contained pass, so body resolution stays untouched.
pub(super) fn collect_unknown_intrinsics(
    root: &SyntaxNode,
    src: &str,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(module) = child_nodes(root)
        .find_map(ModuleHeader::from_node)
        .and_then(|h| h.name())
        .map(|tok| tok.text(src))
    else {
        return;
    };
    for node in child_nodes(root) {
        let Some(DeclHead::Fn(f)) = DeclHead::from_node(node) else {
            continue;
        };
        let Some(span) = f.intrinsic_keyword_span() else {
            continue; // not an `= intrinsic` body
        };
        let Some(op) = f.name().map(|n| n.text(src)) else {
            continue;
        };
        // The live floor unit: a `mod Floor` fn whose body is the opcode form
        // (`= intrinsic.<opcode>(args)`, detected by the presence of an opcode
        // identifier) IS a floor emission — the closed set is the source-named
        // opcode, checked mechanically here rather than by a per-name table
        // (and pinned closed by the architecture test).
        if module == "Floor" && f.intrinsic_opcode_span().is_some() {
            continue;
        }
        if crate::intrinsics::is_condemned_compound(module, op) {
            continue;
        }
        diagnostics.push(Diagnostic::error(
            "E0309",
            format!(
                "`{module}::{op}` is not a known floor intrinsic; only a registered \
                 floor operation may use an `= intrinsic` body"
            ),
            span,
        ));
    }
}
