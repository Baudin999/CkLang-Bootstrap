//! Diagnostic builders for the **match-coverage** codes (E0719, E0721,
//! TY7) — split out of [`super`] (the E07xx builder module) to keep it under
//! architectural rule R3's file line-count cap, the same discipline as the
//! `values` and `traits` siblings.

use ck_diag::Diagnostic;
use ck_hir::Interner;
use ck_span::Span;

use crate::Ty;
use crate::check_util::render_ty;

/// **E0719** — a `match` is **non-exhaustive**: the scrutinee's closed tag set
/// has members no arm covers. Synthesis-only case analysis must be total over a
/// closed `data` union (`docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`);
/// the message names each missing tag in display form so the AI can paste the
/// arm it must add. Single span on the `match` expression.
#[must_use]
pub fn e0719(missing: &[Ty], primary: Span, interner: &Interner) -> Diagnostic {
    let names: Vec<String> = missing
        .iter()
        .map(|t| format!("`{}`", render_ty(t, interner)))
        .collect();
    Diagnostic::error(
        "E0719",
        format!(
            "non-exhaustive match: add an arm for {missing}",
            missing = names.join(", "),
        ),
        primary,
    )
}

/// **E0719** for a **list** scrutinee: the structural (empty / cons) coverage is
/// incomplete. The same code as the union form — a `match` whose case analysis
/// is not total — but the missing case is a list *shape* rather than a tag, so
/// the message names that shape (`an empty list`, `a list of 1 element`, `a list
/// of 4 or more elements`) for the AI to paste an arm. The Maranget analysis is
/// over the cons-and-empty constructors only
/// (`docs/impl/type-system/TY7-exhaustive-match-and-narrowing.md`). Single span
/// on the `match` expression.
#[must_use]
pub fn e0719_list(missing_case: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0719",
        format!("non-exhaustive match: add an arm for {missing_case}"),
        primary,
    )
}

/// **E0719** for a match on the closed [`Error` existential](crate::ExistentialKind::Error)
/// — the one **open** set in the type system. Its concrete-type set is total only
/// at link time, so the standard tag-set exhaustiveness has nothing to walk; the
/// match must carry a `_` arm to be provably total. Distinct message from the
/// closed-union form because the fix is a wildcard, not a named missing tag
/// (`docs/impl/type-system/TY8-or-surface-and-panic-payloads.md`). A closed
/// `data … composes Error` union never reaches here — it is a normal closed set.
#[must_use]
pub fn e0719_existential(primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0719",
        "non-exhaustive match on the `Error` existential: add a `_` arm — its \
         concrete-type set is open (total only at link time), so the match cannot \
         be proven exhaustive without a wildcard"
            .to_owned(),
        primary,
    )
}

/// **E0721** — an **unreachable match arm**: every value the arm's pattern can
/// match is already covered by a preceding arm (a duplicate tag, or a wildcard
/// `_` after the union's tags are all covered — "using `_` while you cover all
/// variants is a bad smell", locked 2026-05-28). Per the no-warnings principle
/// this is a hard error, not a lint. Single span on the offending arm's pattern.
#[must_use]
pub fn e0721(primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0721",
        "unreachable match arm — a preceding arm already covers every value this pattern matches"
            .to_owned(),
        primary,
    )
}
