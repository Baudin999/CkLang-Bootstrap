//! Diagnostic builders for the `E07xx` codes the type checker ships
//! (`docs/impl/type-system/TY2-synthesis-core.md#diagnostic-shapes`,
//! and TY3's
//! `docs/impl/type-system/TY3-generics-and-instantiation.md#diagnostic-shapes`).
//!
//! Each builder names the offending types in display form so the rendered
//! diagnostic reads like the table in the spec — e.g. "argument has type
//! String, parameter declared with type Int". Primary and secondary spans
//! match the templated shape; the rest of the diagnostic surface is
//! [`ck_diag::Diagnostic`].

use ck_diag::Diagnostic;
use ck_hir::Interner;
use ck_span::Span;

use crate::Ty;
use crate::check_util::render_ty;

/// **E0701** — wrong arity at a call site. Primary on the call's full span,
/// secondary on the callee's binding site, message gives expected vs found.
#[must_use]
pub fn e0701(expected: usize, found: usize, primary: Span, callee_def: Span) -> Diagnostic {
    Diagnostic::error(
        "E0701",
        format!(
            "expected {expected} argument{e_plural}, found {found}",
            e_plural = if expected == 1 { "" } else { "s" },
        ),
        primary,
    )
    .with_label(callee_def, "callee declared here")
}

/// **E0702** — argument-type mismatch. Primary on the offending argument,
/// secondary on the callee's parameter declaration.
#[must_use]
pub fn e0702(
    arg_ty: &Ty,
    param_ty: &Ty,
    primary: Span,
    callee_def: Span,
    interner: &Interner,
) -> Diagnostic {
    Diagnostic::error(
        "E0702",
        format!(
            "argument has type `{arg}`, parameter declared with type `{param}`{hint}",
            arg = render_ty(arg_ty, interner),
            param = render_ty(param_ty, interner),
            hint = rebound_hint(arg_ty, param_ty, interner),
        ),
        primary,
    )
    .with_label(callee_def, "parameter declared here")
}

/// The remedy clause for a boundary refusal whose two types differ **only in
/// their size bound** — appended to [`e0702`] and [`e0722`], empty for every
/// other pair.
///
/// Strict-in/strict-out (`plan_values_02.md` §1a) is settled law and the
/// refusal is correct, but the *message* was leaving the reader at a dead end:
/// "argument has type `String<2>`, parameter declared with type `String<64>`"
/// names two types the author never wrote, over an alias whose bound is
/// invisible at the spelling they did write (bare `String` IS `String<64>`),
/// and offers nothing to do about it. The obvious wrong conclusions — that the
/// alias is broken, or that `String` literals cannot cross a boundary — are
/// both reachable from that sentence and neither is true. §1a is explicit that
/// the call-site verbosity is "accepted, not a defect to fix"; a diagnostic
/// that does not name the verbose spelling is what makes it feel like one.
///
/// [`e0749`](crate::diag::e0749) already sets this precedent for the
/// homogeneous-trait tie ("Coerce one operand to the other's size with the
/// letter form"), and this is the same advice at the two boundary sites. The
/// clause says "a boundary" rather than "the `fn` boundary" because [`e0702`]
/// also serves RECORD CONSTRUCTION, which is strict for the same §1a reason —
/// a field's type is written in the declaration, not at the site — and an
/// actor's state block desugars into exactly that
/// (`an_actor_state_slot_does_not_coerce_a_string`).
///
/// **Only offered when the coercion would actually be accepted.** The clause
/// asks [`crate::coerce`] the same two questions the coercion surfaces ask —
/// does §1.4's container clause govern this pair, and does the source fit — so
/// a narrowing (which the turbofish refuses with E0715) is never suggested.
/// Advice that trades one error for another is worse than none.
///
/// **The parentheses are the SPELLING THAT ALWAYS PARSES, not style.** They
/// used to be mandatory — `x::String<64>` was a parse error until the coercion
/// tail landed (`Grammar.ckx` · `coercion_tail`,
/// `coercion_turbofish_with_type_arguments_on_an_identifier`) — and on a local,
/// a field, an index or a call they now come off. They stay in the message
/// because `value` stands for whatever the author actually wrote at the site,
/// and two shapes still need the wrapper: an OPERATOR expression, where the
/// tail would otherwise bind to the last operand alone (`a + b::String<64>`),
/// and a coercion that is then continued, because `(`, `.` and `[` are outside
/// the tail's follow set. A message must not print a spelling the compiler
/// would then reject, and one remedy right everywhere beats two each right
/// somewhere.
fn rebound_hint(from: &Ty, to: &Ty, interner: &Interner) -> String {
    let (Some(bound), Some(measure)) = (
        crate::coerce::rebound_target_bound(from, to),
        crate::coerce::declared_measure(from),
    ) else {
        return String::new();
    };
    if measure > bound {
        return String::new();
    }
    format!(
        " — the two differ only in their size bound, and a boundary coerces \
         nothing in either direction; coerce at the site with \
         `(value)::{target}`",
        target = render_ty(to, interner),
    )
}

/// **E0722** — a return value falls outside the declared `or`-surface. Every
/// return synthesizes a type `S` checked `assignable(S, surface)`: an explicit
/// `return expr;`, the implicit trailing expression, and the value of every
/// `match` / `if` arm that becomes the result all route here
/// (`docs/impl/type-system/TY8-or-surface-and-panic-payloads.md`, goal 1). The
/// message names both the surface and the offending value's type. This is the
/// surface-membership check TY2 shipped as the E0703 trailing-expr stub;
/// **E0703 folded into E0722** when TY8 generalized it to all returns (the
/// E0402→E0302 retirement precedent). Primary on the return value, secondary on
/// the `-> Ret` arrow. A `T or E…` value whose members are not all in the
/// surface is the caller-must-consume [E0723](e0723) instead (see
/// [`return_mismatch`]).
#[must_use]
pub fn e0722(
    value_ty: &Ty,
    surface: &Ty,
    primary: Span,
    return_type_span: Span,
    interner: &Interner,
) -> Diagnostic {
    Diagnostic::error(
        "E0722",
        format!(
            "returning `{value}` is outside the declared surface `{surface}`{hint}",
            value = render_ty(value_ty, interner),
            surface = render_ty(surface, interner),
            hint = rebound_hint(value_ty, surface, interner),
        ),
        primary,
    )
    .with_label(return_type_span, "declared return here")
}

/// **E0704** — the callee did not synthesize to a function type. Primary on
/// the callee expression, secondary on the callee's binding site.
#[must_use]
pub fn e0704(callee_ty: &Ty, primary: Span, callee_def: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0704",
        format!(
            "expected a function, found `{callee}`",
            callee = render_ty(callee_ty, interner),
        ),
        primary,
    )
    .with_label(callee_def, "bound here")
}

/// **E0706** — a generic type argument was not pinned by the turbofish (the
/// sole instantiation source — arguments never pin, plan.md §5 / LC6).
/// Primary on the call expression, secondary on the type-parameter's
/// declaration in the callee header.
///
/// (**E0707** — conflicting bindings — retired with LC6: with one positional
/// binding source, two sources can no longer disagree.)
#[must_use]
pub fn e0706(param_name: &str, callee_name: &str, primary: Span, param_decl: Span) -> Diagnostic {
    Diagnostic::error(
        "E0706",
        format!("cannot determine type argument `{param_name}` for `{callee_name}`"),
        primary,
    )
    .with_label(param_decl, "type parameter declared here")
}

/// **E0709** — a `(Trait, Type)` pair is implemented more than once in the
/// build closure (the strict-orphan rule).
/// Primary on the offending (second) impl's trait reference, secondary on the
/// first impl. Cross-file rendering of the secondary is deferred (the same hold
/// as E0501); within one file the label points at the prior impl directly.
#[must_use]
pub fn e0709(trait_name: &str, type_name: &str, primary: Span, prior: Span) -> Diagnostic {
    Diagnostic::error(
        "E0709",
        format!("`{trait_name}` is already implemented for `{type_name}`"),
        primary,
    )
    .with_label(prior, "first implementation here")
}

/// **E0744** — a trait's coherence key exceeds the bounded input arity
/// (`plan_traits §1a`, `plan_coherence §1`: at most six input positions, the
/// bounded-everything lock applied to the key). Primary on the impl's trait
/// reference. An operator/relational trait fills one or two input slots; anything
/// past six is rejected rather than silently truncated.
#[must_use]
pub fn e0744(trait_name: &str, arity: usize, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0744",
        format!(
            "`{trait_name}` has {arity} input positions — a coherence key carries \
             at most 6 (the bounded-everything lock applied to the trait key)"
        ),
        primary,
    )
}

/// **E0711** — a `composes Equals` / `composes Hash` cannot be auto-derived
/// because a field's type does not itself satisfy the derived trait
/// (TY4 · goal 3).
/// Primary on the offending field, secondary on the `composes` clause that
/// requested the derive.
#[must_use]
pub fn e0711(
    field_name: &str,
    field_ty: &str,
    trait_name: &str,
    primary: Span,
    composes: Span,
) -> Diagnostic {
    Diagnostic::error(
        "E0711",
        format!(
            "cannot derive `{trait_name}`: field `{field_name}` has type `{field_ty}`, \
             which does not satisfy `{trait_name}`"
        ),
        primary,
    )
    .with_label(composes, "derive requested here")
}

/// **E0713** — a bare empty list literal (`[]`) appears with no turbofish pin.
/// Synthesis-only inference cannot recover an empty literal's element type or
/// size bound from its (absent) contents, so the pin is mandatory:
/// `[]::<Int, 12>` (syntax.md#collection-literals).
/// Single span on the literal.
#[must_use]
pub fn e0713(primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0713",
        "empty list literal needs a turbofish pin — write `[]::<T, N>` to fix the element type \
         and the size bound"
            .to_owned(),
        primary,
    )
}

/// **E0714** — a list literal mixes element types: an element's type is not
/// assignable to the literal's element type (the pinned `::<T, …>` type, or
/// the first element's type when no pin is present). Lists are homogeneous —
/// `List<T, N>` carries one `T`. Single span on the offending element.
#[must_use]
pub fn e0714(elem_ty: &Ty, list_elem_ty: &Ty, primary: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0714",
        format!(
            "list element has type `{elem}`, but the list's element type is `{list}`",
            elem = render_ty(elem_ty, interner),
            list = render_ty(list_elem_ty, interner),
        ),
        primary,
    )
}

/// **E0715** — **over-measure**: a bounded container's value measures more than
/// the bound it is being coerced into. The `measure` is `plan_values_02.md` §2's
/// exact extent — a list's element count, a `String`'s UTF-8 byte length — and
/// the bound is the target's written one.
///
/// It is the single failure of §1.4's container clause, and it is an *absence of
/// an operation*, never a range check: element-dropping is undefined, so there is
/// no total machine op to emit. Bounded collections therefore reject
/// over-capacity at compile time
/// (bounded-collections, the designed-in OOM rule).
///
/// One code for every site the clause governs, because there is one law
/// ([`crate::coerce`]): the written turbofish surface (`[1, 2, 3]::List<Int, 2>`,
/// `"abc"::String<2>`) and the `let`-slot surface (`let xs: List<Int, 2> = [1, 2, 3]`)
/// raise it identically. The message names the **measure**, not "elements", so it
/// reads correctly for a `String` as well as a `List` — one law, one sentence, no
/// per-constructor prose. Single span on the offending value / target.
#[must_use]
pub fn e0715(measure: usize, bound: u64, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0715",
        format!(
            "the value measures {measure} but its declared size bound is {bound} \
             — over-measure has no operation (a bounded container never drops content)"
        ),
        primary,
    )
}

/// **E0727** — a `record` declares a field whose name collides with a field a
/// trait it `composes` contributes; the two would resolve to one name at every
/// access (TY4 · goal 5).
/// Primary on the `composes Tr` clause, secondary on the record's own field
/// declaration.
#[must_use]
pub fn e0727(field_name: &str, trait_name: &str, primary: Span, record_field: Span) -> Diagnostic {
    Diagnostic::error(
        "E0727",
        format!(
            "field `{field_name}` collides with the field `{trait_name}` contributes — \
             rename the record's field or drop `composes {trait_name}`"
        ),
        primary,
    )
    .with_label(record_field, "record field declared here")
}

/// **E0716** — a record literal omits a declared field that has no default and
/// no other source (`TY6`). **One event per missing field** (the collection
/// layer; the reporting layer merges them per literal —
/// `docs/impl/type-system/TY6-construction-and-projection.md`). Primary on the
/// literal as a whole, secondary "field declared here" on the omitted field's
/// declaration.
#[must_use]
pub fn e0716(record: &str, field: &str, primary: Span, field_decl: Span) -> Diagnostic {
    Diagnostic::error(
        "E0716",
        format!("missing field `{field}` in `{record}` literal"),
        primary,
    )
    .with_label(field_decl, "field declared here")
}

/// **E0717** — a `with`-projection's source value does not carry a field the
/// target record declares (and the left literal did not supply). **One event
/// per missing field** (collection layer). Primary on the projection expression
/// as a whole — the source has no slot to point at — naming both record types
/// and the specific field; secondary "field declared here" on the target's
/// field declaration (`TY6`).
#[must_use]
pub fn e0717(
    target: &str,
    source: &str,
    field: &str,
    primary: Span,
    field_decl: Span,
) -> Diagnostic {
    Diagnostic::error(
        "E0717",
        format!(
            "projection source `{source}` has no field `{field}` required by target `{target}`"
        ),
        primary,
    )
    .with_label(field_decl, "field declared here")
}

/// **E0718** — a field name is not declared on the type it is read or
/// constructed against. The one **unknown-field** code, shared across the
/// field-read `r.f`, the record literal `R { bad: … }`, and the `with`-brace
/// `… with { bad: … }` — they ask the same question, "does this record declare
/// field `f`?" (`TY6`; unified 2026-06-01 because the doc's draft E0715 was
/// already claimed by L1 list over-capacity). Single span on the offending
/// field-name slot, naming the field and the type.
#[must_use]
pub fn e0718(field: &str, ty: &Ty, primary: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0718",
        format!(
            "no field `{field}` on type `{ty}`",
            ty = render_ty(ty, interner),
        ),
        primary,
    )
}

/// **E0726** — an anonymous record brace `{ f: v, … }` appears in a synthesis
/// position. The brace is a scope-local tag value with no type of its own; it
/// is valid **only** on the right of a `with` and cannot escape
/// (`docs/impl/type-system/TY6-construction-and-projection.md` —
/// "we cannot return an anonymous record"). Single span on the brace, naming
/// the two legal forms.
#[must_use]
pub fn e0726(primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0726",
        "an anonymous record `{ … }` has no type of its own — it is valid only on the right \
         of `with`; name a record type (`R { … }`) or project with `Target { … } with source`"
            .to_owned(),
        primary,
    )
}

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

/// **E0723** — a `T or E…` union value is consumed as if it were one of its
/// members (passed where a narrower type is expected, or returned against a
/// surface it is not a sub-union of) **without** first being handled by a
/// `match`. The caller-must-consume contract
/// (`docs/impl/type-system/TY8-or-surface-and-panic-payloads.md`): an `or`-surface
/// may not be silently narrowed — forgetting to handle an error is structurally
/// impossible. The message names each member the consuming context leaves
/// unhandled, so the AI pastes the `match` arms it must add. Primary on the
/// offending expression; secondary on the consuming context's declaration
/// (parameter or `-> Ret` arrow).
#[must_use]
pub fn e0723(
    union: &Ty,
    unhandled: &[Ty],
    expected: &Ty,
    primary: Span,
    context_decl: Span,
    interner: &Interner,
) -> Diagnostic {
    let tags: Vec<String> = unhandled
        .iter()
        .map(|t| format!("`{}`", render_ty(t, interner)))
        .collect();
    Diagnostic::error(
        "E0723",
        format!(
            "unhandled variant{plural} {tags} in `{union}` — consume it with a `match` \
             before using it as `{expected}`",
            plural = if unhandled.len() == 1 { "" } else { "s" },
            tags = tags.join(", "),
            union = render_ty(union, interner),
            expected = render_ty(expected, interner),
        ),
        primary,
    )
    .with_label(context_decl, "consumed as this type here")
}

/// **E0724** — `AssertViolation` appears in a function's declared `or`-surface.
/// `AssertViolation` rides the meta/assert axis (`docs/assert.md`): it is what a
/// failed `Assert::guard` *raises*, never a value a function *returns*, so it
/// cannot meaningfully sit in any `-> T or E…` surface
/// (`docs/impl/type-system/TY8-or-surface-and-panic-payloads.md`). The one
/// statically-excluded tag — catastrophic-condition errors (`OutOfMemory`, …)
/// are ordinary `data X composes Error` and remain legal in a surface
/// (the no-Exception-family lock, 2026-05-28). Single span on the declared
/// return type.
#[must_use]
pub fn e0724(primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0724",
        "`AssertViolation` cannot appear in an `or`-surface — it rides the assert axis \
         (a failed `Assert::guard` raises it) and is never a returned value; \
         remove it from the declared return type"
            .to_owned(),
        primary,
    )
}

/// **E0725** — an **anonymous trap**: a `trap(e)` binder with no `: Type`
/// annotation (or a non-binding shape that names no payload type). Every trap
/// must name the payload type it intercepts — a concrete variant, an `or`-union,
/// or the wildcard `_` / `Error` (the closed existential) — so the handler's
/// scope is manifest and the AI can see exactly what it traps (`docs/errors.md`
/// — "No anonymous trap"). Single span on the offending binder pattern.
#[must_use]
pub fn e0725(primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0725",
        "anonymous `trap` — name the payload type it intercepts \
         (a concrete error, an `or`-union, or the wildcard `_` for any error); \
         a bare `trap(e)` does not say what it traps"
            .to_owned(),
        primary,
    )
}

/// The diagnostic for an **argument** that failed assignability into `param`:
/// a `T or E…` argument narrowed to a member is the caller-must-consume
/// [E0723](e0723); any other mismatch is the ordinary [E0702](e0702). Folds the
/// TY8 union-vs-member branch so both call sites (`method_call`, `check`) route
/// through one place.
#[must_use]
pub fn arg_mismatch(
    arg_ty: &Ty,
    param_ty: &Ty,
    primary: Span,
    callee_def: Span,
    interner: &Interner,
) -> Diagnostic {
    let unhandled = crate::check_util::union_unhandled(arg_ty, param_ty);
    if unhandled.is_empty() {
        e0702(arg_ty, param_ty, primary, callee_def, interner)
    } else {
        e0723(arg_ty, &unhandled, param_ty, primary, callee_def, interner)
    }
}

/// The diagnostic for a **return** (explicit `return expr;` or the trailing
/// expression) that failed assignability into the declared surface `ret_ty`: a
/// `T or E…` value returned against a surface it is not a sub-union of is the
/// caller-must-consume [E0723](e0723); any other mismatch is the
/// surface-membership [E0722](e0722).
#[must_use]
pub fn return_mismatch(
    tail_ty: &Ty,
    ret_ty: &Ty,
    primary: Span,
    return_type_span: Span,
    interner: &Interner,
) -> Diagnostic {
    let unhandled = crate::check_util::union_unhandled(tail_ty, ret_ty);
    if unhandled.is_empty() {
        e0722(tail_ty, ret_ty, primary, return_type_span, interner)
    } else {
        e0723(
            tail_ty,
            &unhandled,
            ret_ty,
            primary,
            return_type_span,
            interner,
        )
    }
}

/// **E0708** — turbofish arity does not match the callee's generic-parameter
/// list. Primary on the turbofish, secondary on the callee's `<…>` declaration.
#[must_use]
pub fn e0708(
    callee_name: &str,
    expected: usize,
    found: usize,
    primary: Span,
    generic_decl: Span,
) -> Diagnostic {
    Diagnostic::error(
        "E0708",
        format!(
            "turbofish provides {found} type argument{f_plural}, `{callee_name}` declares {expected}",
            f_plural = if found == 1 { "" } else { "s" },
        ),
        primary,
    )
    .with_label(generic_decl, "type parameters declared here")
}

/// **E0739** — a **value turbofish** (`expr::<T>`) on a float local pins a name
/// `T` that resolves to no type (A4c). The float width-conversion pin must name
/// a real target type; an unresolvable scalar spelling (e.g. a stale
/// uppercase `::<f32>`, or a typo) is an **honest error** here — never a silent
/// default to the local's own width, which is how the pre-A4c fallback masked a
/// non-converting `::<f32>`. Single span on the turbofish. A **generic
/// type-parameter** pin (`::<T>`) and a **nominal** pin (`::<Region>`) both
/// resolve to a type and never reach this arm.
#[must_use]
pub fn e0739(pin_name: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0739",
        format!(
            "`{pin_name}` is not a valid value-conversion target — a `::T` conversion \
             pins a SAME-CLASS scalar width (the fixed-width scalars are lowercase: \
             `f32`, `u8`, `i64`, …), never an unresolved name or a cross-class / \
             non-scalar type like `String` (render with `Show::show`, not a coercion)"
        ),
        primary,
    )
}

/// **E0728** — a method call `r.f(…)` whose receiver type implements no trait
/// declaring a method `f` at that arity (TY5 · method-call
/// sugar). Single
/// span on the method name (`.f`). Names the receiver type and the method.
#[must_use]
pub fn e0728(method: &str, recv_ty: &Ty, primary: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0728",
        format!(
            "no method `{method}` on type `{recv}` — no trait implemented for it declares `{method}`",
            recv = render_ty(recv_ty, interner),
        ),
        primary,
    )
}

/// **E0729** — a method call `r.f(…)` matches more than one trait (two traits
/// implemented for the receiver both declare `f` at that arity). The receiver's
/// type alone cannot pick between them; the user disambiguates with the
/// canonical `Tr::f(r)` root form. Single span on the method name; the message
/// lists every candidate trait (TY5).
#[must_use]
pub fn e0729(method: &str, candidate_traits: &[String], primary: Span) -> Diagnostic {
    let candidates = candidate_traits.join(", ");
    // Name the canonical form for the first candidate as the worked remedy.
    let remedy = candidate_traits.first().map_or_else(String::new, |first| {
        format!(" — write `{first}::{method}(…)` to choose")
    });
    Diagnostic::error(
        "E0729",
        format!("method `{method}` is ambiguous: declared by {candidates}{remedy}"),
        primary,
    )
}

/// **E0720** — a method call on a receiver that synthesizes to `Nothing`. The
/// receiver terminates the actor's stack, so the call is structurally dead code
/// (TY5 · methods on `Nothing`;
/// the code is shared with TY7's unreachable-after-`Nothing` check). Single span
/// on the method name.
#[must_use]
pub fn e0720(method: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0720",
        format!(
            "method call `{method}` on an expression that terminates the actor's stack is dead code"
        ),
        primary,
    )
}

/// **E0720** — the **block-statement** sweep half: a statement (or a block's
/// tail) that control provably cannot reach. A preceding statement put the
/// branch into the stack-termination
/// state — its expression synthesized to `Nothing` (a future `Panic::raise`, an
/// empty `match`), or an `Assert::guard` narrowed a local to `Nothing` (its
/// predicate is unsatisfiable, the locked negative-residual rule in
/// TY7).
/// `Nothing` is [`assignable`](crate::assignable) to anything, so no type
/// mismatch competes — E0720 is the only signal. Single span on the dead
/// statement / tail. Shares the code with the TY5
/// method-on-`Nothing` form (both are dead-code-after-`Nothing`).
#[must_use]
pub fn e0720_dead_stmt(primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0720",
        "unreachable code: a preceding statement terminates the actor's stack, \
         so this never runs"
            .to_owned(),
        primary,
    )
}

/// **E0730** — a trait/inherent method has a parameter of the primary type
/// variable `T` (so it *is* meant to be method-callable) but that `T` is not in
/// the final position, e.g. `fn wrong(t: T, s: String)`
/// (inherent-impls-and-receiver-binding · §1).
/// Under data-last receiver binding
/// the receiver binds the **final** parameter, so the misplaced `T` cannot bind
/// it. A declaration-time check; single span on the mis-placed `T` parameter. A
/// method with **no** `T` parameter is *not* this error — it is simply not
/// method-callable.
#[must_use]
pub fn e0730(param_name: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0730",
        format!(
            "receiver parameter `{param_name}` must be the final parameter — \
             move it to the end of the parameter list so a `r.method(…)` call binds it"
        ),
        primary,
    )
}

/// **E0731** — a **refutable `let` pattern**. Destructuring is a language
/// primitive shared with `match`, but a `let <pattern> = <value>` binds
/// unconditionally, so its pattern must be **irrefutable** — it must match every
/// value of the initializer's type (the single-arm-exhaustiveness equivalence:
/// `[pattern]` alone is total over the value's type). A pattern that could fail
/// to match — a multi-variant `data`-union pattern (`let Maybe::Some(v) = m`
/// when `Maybe` also has `None`), or a fixed-arity list pattern whose length is
/// not the value's size bound (`let [a, b] = xs` over `List<T, 3>`) — is this
/// hard error (no warnings; a refutable bind belongs in a `match`). The message
/// names *why* the pattern is refutable (`reason`) so the fix — a `match`, or a
/// correct arity — is manifest. Single span on the offending pattern.
#[must_use]
pub fn e0731(value_ty: &Ty, reason: &str, primary: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0731",
        format!(
            "refutable pattern in `let`: {reason}. A `let` binding must be \
             irrefutable — it matches every value of type `{ty}`; use a `match` \
             to handle the cases this pattern can miss",
            ty = render_ty(value_ty, interner),
        ),
        primary,
    )
}

/// **E0732** — a `while` condition that is not `Bool`. The loop's exit test is
/// a value-position boolean (`docs/syntax.md` §Loops; MA1.1): a condition of
/// any other synthesized type is this hard error. Fail-soft on `Unknown` (the
/// caller's `assignable` absorbs it — an unresolved condition never cascades).
/// Single span on the condition expression.
#[must_use]
pub fn e0732(cond_ty: &Ty, primary: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0732",
        format!(
            "`while` condition has type `{ty}`, expected `Bool`",
            ty = render_ty(cond_ty, interner),
        ),
        primary,
    )
}

/// **E0733** — a `for` iterable that is not iterable. Bounded-everything makes
/// the iterable's bound the loop's bound, so v0 iterates exactly two shapes: a
/// bounded `List<T, N>` value (the bound is in the type) and an integer range
/// with manifest endpoints (`a..b` / `a..=b`). Anything else in iterable
/// position — unbounded by construction — is this hard error. Single span on
/// the iterable expression.
#[must_use]
pub fn e0733(iter_ty: &Ty, primary: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0733",
        format!(
            "the `for` iterable has type `{ty}`, which is not iterable — v0 \
             iterates a bounded `List<T, N>` or an integer range (`a..b` / \
             `a..=b`); there is no unbounded iteration",
            ty = render_ty(iter_ty, interner),
        ),
        primary,
    )
}

/// **E0734** — a range endpoint that is not `Int`. A `for` range needs
/// manifest integer endpoints (synthesis-only: each endpoint's type flows
/// bottom-up from manifest sources and must be `Int`). Single span on the
/// offending endpoint.
#[must_use]
pub fn e0734(endpoint_ty: &Ty, primary: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0734",
        format!(
            "range endpoint has type `{ty}`, expected `Int` — a `for` range \
             needs manifest integer endpoints",
            ty = render_ty(endpoint_ty, interner),
        ),
        primary,
    )
}

/// **E0735** — a range expression outside its one legal position. There is
/// deliberately NO first-class Range type in v0 (MA1.1's minimal synthesis
/// rule): `a..b` / `a..=b` is consumed directly by the `for` iterable slot and
/// nowhere else — binding it, passing it, or returning it is this hard error.
/// Single span on the range expression.
#[must_use]
pub fn e0735(primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0735",
        "a range expression is only usable as a `for`-loop iterable in v0 — \
         there is no first-class Range value"
            .to_owned(),
        primary,
    )
}

/// **E0754** — a branch condition that is not `Bool`. A `match` arm's `when`
/// guard is a runtime filter on a value-position boolean, exactly as a `while`
/// condition is (E0732), and until this code existed a guard of any other type
/// was accepted silently.
///
/// It carries surface `if` too, which desugars to a guarded two-arm `match`
/// (`ck_resolve`'s `lower/if_lower.rs`) — so the guard IS the `if` condition,
/// and the span below lands on it. The message says "branch condition" rather
/// than naming `when`, because the reader may never have written a `when`.
///
/// Fail-soft on `Unknown` (the caller's `assignable` absorbs it). Single span
/// on the guard / condition expression.
#[must_use]
pub fn e0754(guard_ty: &Ty, primary: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0754",
        format!(
            "branch condition has type `{ty}`, expected `Bool`",
            ty = render_ty(guard_ty, interner),
        ),
        primary,
    )
}

/// **E0756** — a **provable index outside a bounded container's bound**:
/// `xs[4]` over a `List<T, 4>`, in a read or in a `with mut` store alike.
///
/// Law 1 — every location is a number the compiler computes from source. When
/// both numbers are written (the index is a literal, the bound is the type's
/// value argument), whether the location exists is a fact the compiler already
/// holds, so it is a compile ERROR: never a runtime range check, never a
/// report, never a silent read of whatever byte follows the reservation.
///
/// One code for both positions, because `xs[i]` is one construct: a store that
/// refused where the identical read did not would be a per-position carve-out
/// (Law 2). It is the INDEX-vs-BOUND fact only — distinct from [`e0715`]'s
/// measure-vs-bound fact, and it says nothing about the fill LEVEL, which is
/// dynamic (`0..=N`) and therefore not provable here. Single span on the index.
#[must_use]
pub fn e0756(index: u64, bound: u64, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0756",
        format!(
            "index {index} is outside the declared size bound {bound} \
             — the slot does not exist (valid indices are 0..{bound})"
        ),
        primary,
    )
}

/// **E0760** — the first code of the **PROOF family** (owner ruling #15): an
/// entry point whose composed memory footprint the compiler cannot bound.
///
/// CLAUDE.md §1 rule 1 — "a bound the compiler cannot discharge is a compile
/// ERROR, not a runtime check" — and rule 2's named failure mode: reporting the
/// number in a query and letting the binary link anyway. `ckc sizes` prints
/// `+ unbounded` and the components; this is the same fact refusing to be only
/// a report. `plan_determinism.md` DET-2.
///
/// **One law, no test carve-out** (#41): `ckc test` compiles a freestanding
/// binary, so a test entry is priced exactly as `run`'s is. `program` names
/// which the entry is, so the message says what the reader is looking at.
///
/// Staged per #13: a CHECK error while the carrier ledger drives to zero, then
/// a compile error everywhere. `reasons` are the analysis's own words for what
/// it could not bound, deduplicated and in report order, so the diagnostic
/// never invents a category the tree does not show.
#[must_use]
pub fn e0760(entry: &str, program: &str, reasons: &[String], primary: Span) -> Diagnostic {
    let why = if reasons.is_empty() {
        String::new()
    } else {
        format!(" — {}", reasons.join("; "))
    };
    Diagnostic::error(
        "E0760",
        format!(
            "`{entry}` has no provable memory footprint, so {program}'s memory use \
             is not bounded before it runs{why}; run `ckc sizes` to see the composed \
             chain and which component has no bound"
        ),
        primary,
    )
}

mod constraints;
pub use constraints::{e0710_concrete, e0710_discharge, e0712, e0750};

mod values;
pub use values::{e0741, e0742, e0745, e0746, e0747, e0748, e0749, e0752, e0757};

mod traits;
pub use traits::{e0751_arity, e0751_param, e0751_return, e0753, e0753_impl_head};
