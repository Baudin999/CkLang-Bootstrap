//! Synthetic-[`LocalId`] allocation support for the pass — the walk that
//! finds the first id safely above everything the HIR body binds or
//! references. Split out of [`super`] (the pass) to keep it under the
//! per-crate file-LoC cap (R3).

use ck_hir::{self as hir, LocalId, Symbol};

/// The first [`LocalId`] index safely above every local the HIR body binds or
/// references (binders in `let` / arm patterns, `Ref(Local)` reads — including
/// parameters, which are read through `Ref`) *and* above the resolver's binder
/// list when threaded. Synthetic locals (a match scrutinee temp, a merge
/// param) allocate from here, so they can never shadow a real local a later
/// read depends on.
pub(super) fn synthetic_base(hir: &hir::Body, local_names: &[Symbol]) -> u32 {
    let mut base = u32::try_from(local_names.len()).unwrap_or(u32::MAX);
    let mut bump = |l: LocalId| base = base.max(l.0.saturating_add(1));
    for expr in hir.iter() {
        match &expr.kind {
            hir::ExprKind::Ref(hir::Resolution::Local(l)) => bump(*l),
            hir::ExprKind::Block { stmts, .. } => {
                for stmt in stmts {
                    match &stmt.kind {
                        hir::StmtKind::Let { pattern, .. } => pattern_locals(pattern, &mut bump),
                        hir::StmtKind::Trap { binder, .. } => {
                            if let Some(l) = binder {
                                bump(*l);
                            }
                        }
                        hir::StmtKind::Expr(_)
                        | hir::StmtKind::Return(_)
                        | hir::StmtKind::Defer(_) => {}
                    }
                }
            }
            hir::ExprKind::Match { arms, .. } => {
                for arm in arms {
                    pattern_locals(&arm.pattern, &mut bump);
                }
            }
            _ => {}
        }
    }
    base
}

/// Visit every [`LocalId`] a pattern binds (recursing into sub-patterns).
fn pattern_locals(pattern: &hir::Pattern, bump: &mut impl FnMut(LocalId)) {
    match &pattern.kind {
        hir::PatternKind::Binder(l) => bump(*l),
        hir::PatternKind::TypeAssert { binder } | hir::PatternKind::Rest { binder } => {
            if let Some(l) = binder {
                bump(*l);
            }
        }
        hir::PatternKind::Variant { subpatterns } => {
            for sub in subpatterns {
                pattern_locals(sub, bump);
            }
        }
        hir::PatternKind::List { elements } => {
            for sub in elements {
                pattern_locals(sub, bump);
            }
        }
        hir::PatternKind::Wildcard | hir::PatternKind::Literal | hir::PatternKind::Other => {}
    }
}
