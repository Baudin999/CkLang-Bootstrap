//! Diagnostic builders for the **trait-conformance** codes — split out of
//! [`super`] (the E07xx builder module) to keep it under architectural rule
//! R3's file line-count cap, the same discipline as the `values` / `actors`
//! siblings.

use ck_diag::Diagnostic;
use ck_hir::Interner;
use ck_span::Span;

use crate::Ty;
use crate::check_util::render_ty;

/// **E0753** — a `composes` clause names something that is **not a trait**. A
/// `newtype` / `record` / `data` may only compose a declared `trait`
/// (`docs/traits.md` — the composition surface); a composed name that resolves
/// to a type, or to nothing at all (`newtype X = u8 composes NoSuchTrait`), is
/// this hard error at the `composes` site rather than a silent no-op. Single
/// span on the offending composed-trait token; names the composed identifier.
/// (Renumbered from E0750 — that code landed first for the union-bound predicate
/// check in [`super::constraints`].)
#[must_use]
pub fn e0753(name: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0753",
        format!(
            "`{name}` in a `composes` clause does not name a trait in scope — \
             only a declared `trait` can be composed"
        ),
        primary,
    )
}

/// **E0753** at an **`impl` head** — the same "does not name a trait" root as the
/// `composes` variant ([`e0753`]), sited on an `impl <Head><…>` whose head names
/// no declared trait (`impl NoSuchTrait<Foo> { … }`). The lookup consults the
/// project-global trait roster after a module-scope miss, so a cross-module-real
/// trait binds cleanly; only a name declared as a trait **nowhere** — or one that
/// resolves to a non-trait — reaches here. Without this the impl silently dropped
/// its row, surfacing later as a confusing E0728 at the call site. Single span on
/// the impl-head token; names the identifier.
#[must_use]
pub fn e0753_impl_head(name: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0753",
        format!(
            "`{name}` in an `impl` head does not name a trait in scope — \
             only a declared `trait` can be implemented"
        ),
        primary,
    )
}

/// **E0768**, on an impl — an `impl<n: Size>` binder list declares a value
/// binder. The `<…>` list binds types only, on an impl as on a `fn` ([`e0768`]
/// is the `fn` site): an impl binds a size by naming it in its head
/// (`impl Collection<List<T, n>, T>` binds `n`), which is where its value is
/// read at each call (Law 2: one way to bind a size). Span on the binder.
///
/// [`e0768`]: crate::diag::e0768
#[must_use]
pub fn e0768_impl(binder: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0768",
        format!(
            "`{binder}` is a value binder in an impl's `<…>` list, which binds types only; \
             an impl binds a size by naming it in its head, as `n` in `List<T, n>`"
        ),
        primary,
    )
}

/// **E0769** — an impl head fills one of its trait's input positions with a
/// bare binder of its own, `impl<T> Show<T>`. An impl is keyed by the types in
/// its input positions (`plan_coherence.md` §1), and a type variable keys
/// nothing: `impl<T> Show<T>` would be an impl for every type at once, a
/// blanket impl, which CkLang does not have (`docs/07-traits.md`). Span on the
/// argument, secondary on the trait reference.
#[must_use]
pub fn e0769(binder: &str, trait_name: &str, primary: Span, trait_ref: Span) -> Diagnostic {
    Diagnostic::error(
        "E0769",
        format!(
            "`{binder}` fills an input position of `{trait_name}` by itself; an impl is keyed \
             by the types in its input positions, and a bare type variable names no type"
        ),
        primary,
    )
    .with_label(trait_ref, "trait implemented here")
}

/// **E0770** — an impl binds a type parameter its head never names,
/// `impl<T> Show<Int>`. No call can bind it, since a call binds an impl's
/// binders only by matching its operands against the head
/// (`crate::impl_inst`), so the binder is dead on arrival. Span on the binder.
#[must_use]
pub fn e0770(binder: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0770",
        format!(
            "the impl binds `{binder}` and its head never names it; an impl's binder takes \
             its value from the head at each call, so `{binder}` would bind nothing"
        ),
        primary,
    )
}

/// **E0751** (arity) — an `impl` method's parameter **count** does not match the
/// trait's declaration of that method. The impl body is checked against its own
/// lifted signature (T-1b), but nothing else guarantees the method it *claims*
/// to implement has the shape the trait declared: `impl Add<u8, u8, u8> { fn
/// add(a: u8) -> u8 }` (arity 1) does not implement `fn add(a: A, b: B) -> R`
/// (arity 2). Primary on the impl method name, secondary on the trait's
/// declaration. The comparison is under the impl head's type-argument
/// substitution (`plan_traits §1a`), respecting const-parameter binders.
#[must_use]
pub fn e0751_arity(
    method: &str,
    expected: usize,
    found: usize,
    primary: Span,
    trait_decl: Span,
) -> Diagnostic {
    Diagnostic::error(
        "E0751",
        format!(
            "impl method `{method}` takes {found} parameter{f_plural}, but the trait \
             declares {expected}",
            f_plural = if found == 1 { "" } else { "s" },
        ),
        primary,
    )
    .with_label(trait_decl, "trait method declared here")
}

/// **E0751** (param) — an `impl` method's parameter **type** does not match the
/// trait's declaration, read under the impl head's type-argument substitution.
/// `impl Add<u8, u8, u8> { fn add(a: u16, b: u8) -> u8 }` declares `a: u16`
/// where the trait (with `A = u8`) requires `u8`. Primary on the offending
/// parameter, secondary on the trait method declaration. A binder-generic
/// position (`impl Equals<String<n>>`'s `n`) is **substituted, not rejected** —
/// the check absorbs the symbolic / fail-soft positions.
#[must_use]
pub fn e0751_param(
    method: &str,
    position: usize,
    actual: &Ty,
    expected: &Ty,
    primary: Span,
    trait_decl: Span,
    interner: &Interner,
) -> Diagnostic {
    Diagnostic::error(
        "E0751",
        format!(
            "parameter {n} of impl method `{method}` has type `{actual}`, but the trait \
             declares `{expected}` (under this impl's type arguments)",
            n = position + 1,
            actual = render_ty(actual, interner),
            expected = render_ty(expected, interner),
        ),
        primary,
    )
    .with_label(trait_decl, "trait method declared here")
}

/// **E0751** (return) — an `impl` method's **return type** does not match the
/// trait's declaration under the impl head's type-argument substitution. `impl
/// Add<u8, u8, u8> { fn add(a: u8, b: u8) -> Bool }` returns `Bool` where the
/// trait (with `R = u8`) requires `u8`. Primary on the impl method's return
/// type, secondary on the trait method declaration.
#[must_use]
pub fn e0751_return(
    method: &str,
    actual: &Ty,
    expected: &Ty,
    primary: Span,
    trait_decl: Span,
    interner: &Interner,
) -> Diagnostic {
    Diagnostic::error(
        "E0751",
        format!(
            "impl method `{method}` returns `{actual}`, but the trait declares `{expected}` \
             (under this impl's type arguments)",
            actual = render_ty(actual, interner),
            expected = render_ty(expected, interner),
        ),
        primary,
    )
    .with_label(trait_decl, "trait method declared here")
}
