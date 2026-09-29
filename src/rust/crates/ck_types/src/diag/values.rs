//! Diagnostic builders for the **value-type** codes (`plan_values.md`) — split
//! out of [`super`] (the E07xx builder module) to keep it under architectural
//! rule R3's file line-count cap, the same discipline as the `actors` sibling.

use ck_diag::Diagnostic;
use ck_hir::{IntRefusal, Interner};
use ck_span::Span;

use crate::Ty;
use crate::check_util::render_ty;

/// **E0741** — a value-logical operator (`&&` / `||` / `!`, B6a,
/// `plan_values.md` §10) applied to a non-`Bool` operand. The value-logical
/// connectives are boolean logic on `Bool` (SYMBOLS, distinct from the
/// type-algebra `and`/`or`/`not` WORDS): both operands of `&&`/`||` and the
/// operand of `!` must synthesize `Bool`. Fail-soft on `Unknown` (the caller's
/// `assignable` absorbs it). Single span on the offending operand; names the
/// operator symbol and the operand's synthesized type.
#[must_use]
pub fn e0741(operator: &str, operand_ty: &Ty, primary: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0741",
        format!(
            "the value-logical operator `{operator}` requires a `Bool` operand, \
             but this operand has type `{ty}`",
            ty = render_ty(operand_ty, interner),
        ),
        primary,
    )
}

/// **E0745** — a **named tuple** appears as an impl-head type argument. The
/// named tuple (`(| position: u8, size: usize |)`, `plan_values_02.md` §2a) is
/// **sealed**: record-like but never usable in a trait, so `impl Show<(| a: u8,
/// b: u8 |)>` has no meaning. Primary on the offending type argument, secondary
/// on the trait reference. The seal is a **type-kind** match on
/// [`Ty::NamedTuple`](crate::Ty::NamedTuple) — never a CST label probe; a
/// positional `Tuple` impl head is a different (silently unsupported) shape.
#[must_use]
pub fn e0745(trait_name: &str, primary: Span, trait_ref: Span) -> Diagnostic {
    Diagnostic::error(
        "E0745",
        "a named tuple is sealed — it cannot be used as a trait's type argument \
         (only a `record` can be implemented for a trait)"
            .to_owned(),
        primary,
    )
    .with_label(trait_ref, format!("in this `impl {trait_name}` head"))
}

/// **E0746** — a `with mut` **rebind** whose target is not a mutable binding.
/// The single mutation operator (`docs/syntax.md` · "Mutation: `with` and `with
/// mut`") may rebind only a `let mut` local or an actor `state` field — the two
/// members of the type stage's `mut_locals` set. A plain `let` / parameter is
/// immutable, so `x with mut …` on it is this hard error: the fix is to declare
/// the binding `let mut x`. (The declared-mut discipline this slice enforces;
/// the full M4 ownership / `uniq` pass is a later slice.) Single span on the
/// offending target. Grouped here (not the value-type family) with its
/// [`super`] siblings only to keep `diag.rs` under the R3 file-LoC cap.
#[must_use]
pub fn e0746(target: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0746",
        format!(
            "cannot rebind `{target}` with `with mut` — it is not a mutable \
             binding; declare it `let mut {target}` (a `with mut` target must be \
             a `let mut` local or an actor `state` field)"
        ),
        primary,
    )
}

/// **E0747** — a **specialization turbofish** `::<…>` on a value that has no
/// open generic to fill (`plan_values_02.md` §1b, turbofish slice). `::` after a
/// value carries two operators told apart by the first character: `::<…>`
/// **specializes** the value's own still-open generics, while `::T` **coerces**
/// the value into the named target `T`. A numeric literal (`8`), a string
/// literal (`"hi"`), or a scalar local (`n: u8`) has NO open generic, so the
/// `<` form is ill-formed on it — the letter form is meant: `8::i32`,
/// `"hi"::String`, `n::u16`. Single span on the offending turbofish; names the
/// receiver-kind description and the intended coercion spelling.
#[must_use]
pub fn e0747(receiver_kind: &str, coercion_hint: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0747",
        format!(
            "specialization turbofish `::<…>` on {receiver_kind}, which has no \
             open generic to fill — write the coercion `{coercion_hint}` (a \
             letter-led `::T`) to convert the value into the target type"
        ),
        primary,
    )
}

/// **E0742** — a **free name** in a **named lowercase value-parameter** slot.
///
/// A value slot takes a size, and Law 1 says a size is a number the compiler
/// computes from source. The rule is one sentence — *a name in a value slot is
/// legal iff it is BOUND* — and four spellings satisfy it, one frame rather than
/// four rules: a literal (`Name<5>`); a module `const` whose initializer folded
/// (`Name<SIZE>`); arithmetic over those (`Name<PAGE + 1>`) — the fold lives in
/// `ck_resolve::const_values` and is read by `lift::value_slot_const` /
/// `lift::value_slot_expr`; and a name an enclosing generic scope **binds** — a
/// `fn`'s or a type declaration's `<n: Size>`, or an `impl` head's `n`
/// (`lift::value_slot_names_are_bound`). A bound binder holds no number *here*,
/// and needs none: monomorphisation substitutes a literal at each concrete
/// instantiation, so every concrete layout is still a number computed from
/// source.
///
/// A bound may also come from the enclosing signature (`docs/05-control.md`,
/// "A type may name an earlier parameter"): an earlier parameter whose type is
/// the slot's (`bytes: Size`), or an earlier parameter's value parameter
/// (`a.size`). The message names those spellings and no `fn` size binder: the
/// book has none (a type declaration's own `<size: Size>` still binds, and is
/// never where this fires). A method's parameters bind as a `fn`'s do: the
/// method-call path stamps per call.
///
/// Fires on `Name<n>` where the head's declaration reads
/// `newtype Name<size: Size>` and nothing binds `n` — including a `const` the
/// fold could NOT settle, arithmetic it could not settle (`Name<WOBBLY + 1>`),
/// and a TYPE binder in a value slot (`List<Int, T>` under `fn f<T>`), all of
/// which are names with no number behind them. One diagnostic per offending
/// slot, span on the argument.
///
/// The message carries ONE fact (Law 2): *this slot needs a number the compiler
/// has, and the argument is not one*. Naming the legal spellings is that same
/// fact told usefully, not a second one. Nothing about it varies by POSITION —
/// the same name in the same slot is refused in an impl head, a signature and a
/// field alike, or accepted in all three.
///
/// **Numeric slots only.** A value parameter whose declared type is a closed
/// `data` sum (`newtype Money<currency: Currency>`) does NOT take a number —
/// `USD` is legal there and is no more "a number" than `ZZZ` is — so it draws
/// [`e0757`] instead. The declared ascription decides which code fires, and each
/// code then carries exactly one true fact; one code for both would have had to
/// say two different things depending on the declaration it landed on, which is
/// the "diagnostic carrying two facts" Law 2 names.
#[must_use]
pub fn e0742(param: &str, head: &str, arg: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0742",
        format!(
            "the value parameter `{param}` of `{head}` takes a number the compiler has — \
             a literal, a module `const` that folds, arithmetic over them, or an earlier \
             parameter (one of the slot's type, or its `.{param}`); `{arg}` is none of those"
        ),
        primary,
    )
}

/// **E0757** — a name that is **not a variant of the closed `data` tag** a value
/// slot's declaration names.
///
/// The sibling of [`e0742`], and the reason it is a sibling rather than a second
/// sentence inside it. A named lowercase value parameter is ascribed a type, and
/// that ascription — not the slot's position, not the head — decides what may
/// fill it. When the ascription is a `data` sum, the slot admits exactly that
/// sum's **nullary variants** and nothing else: `Types.ck` states the reason in
/// the owner's own words — "`Currency` is a `data` sum, `Money<currency:
/// Currency>` admits ONLY its variants: `Money<ZZZ>` is a compile error (no such
/// variant). An OPEN tag — `Money<currency: String<3>>` — would instead
/// type-check `Money<"ZZZ">`, a nonsense currency the compiler could not
/// reject." The closed tag exists PRECISELY to make this a compile error.
///
/// A number is not admissible in such a slot and a variant is not admissible in
/// a numeric one, so the two refusals have disjoint admissible sets and disjoint
/// fixes. Law 2 — one name, one meaning; the new thing renames — makes them two
/// codes: E0742 says *this slot needs a number the compiler has*, E0757 says
/// *this slot needs one of these variants*, and neither has to check what kind
/// of slot it landed on before it can be read.
///
/// Enumerating the variants is the same fact told usefully, exactly as
/// [`e0742`]'s list of legal spellings is: the set is CLOSED, so naming it in
/// full is the whole answer rather than a hint. The bound-binder spelling is
/// named with it because it is admitted here too — `impl Add<Money<c>, Money<c>,
/// Money<c>>` is how `Types.ck` writes one impl per tag — and a message that
/// under-covered the admissible set would send the reader to fix the wrong
/// thing (Law 4, exactness both directions). One diagnostic per offending slot,
/// span on the argument.
#[must_use]
pub fn e0757(
    param: &str,
    head: &str,
    tag: &str,
    variants: &[String],
    arg: &str,
    primary: Span,
) -> Diagnostic {
    let admitted = if variants.is_empty() {
        "which declares none".to_owned()
    } else {
        variants
            .iter()
            .map(|v| format!("`{v}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    Diagnostic::error(
        "E0757",
        format!(
            "the value parameter `{param}` of `{head}` takes a variant of the closed \
             `data` tag `{tag}` — {admitted} — or a name an enclosing `<…>` binds; \
             `{arg}` is neither"
        ),
        primary,
    )
}

/// **E0752** — a **literal argument in a type-parameter slot** — the reverse
/// kind-mismatch of [`e0742`]. A parameterized head declares a *type* parameter
/// at this position (`newtype List<T, size: Size>` — slot 0 is `T`), but the
/// use-site fills it with a literal (`List<4, 4>` — the first `4` is a value
/// where a type is required). A literal never names a type, so the slot absorbs
/// to `Unknown` silently; this makes the kind mismatch a hard error at the
/// lift/instantiation site. One diagnostic per offending slot, span on the
/// literal. A value slot filled by a literal (`String<8>`, `List<u8, 4>`) is
/// legal and never reaches here — the kind is per **declared** parameter.
#[must_use]
pub fn e0752(param: &str, head: &str, arg: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0752",
        format!(
            "the type parameter `{param}` of `{head}` takes a type argument; \
             `{arg}` is a literal, not a type"
        ),
        primary,
    )
}

/// **E0748** — a **computed size overflow** (const-parameterised impl generics,
/// OQ#25 / `plan_parameters.md` §5). A size-generic impl head's result arithmetic
/// has a step with no `Size` answer at this call — a `++` whose operand bounds
/// sum past 65535, or a difference below zero. The size is folded by the one
/// exact integer fold at `Size`'s own scalar, so the refusal is the one the
/// program's `Size` arithmetic would meet, at the instantiation site rather
/// than a silent wrap.
#[must_use]
pub fn e0748(primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0748",
        "this size arithmetic leaves `Size` (`u16`, 0 to 65535); a computed bound is \
         exact, never wrapped or truncated",
        primary,
    )
}

/// **E0749** — an impl binder the call's operands make two different things
/// (OQ#25). A homogeneous head (`Equals<String<n>>`, `plan_traits.md` §1a)
/// captured its one `n` as `4` and `2`, or an element-generic head
/// (`impl<T> Pair<Box<T>, Box<T>>`) its one `T` as `Int` and `Bool`, so no
/// single binding satisfies the impl head. Coerce one operand to the other's
/// type so both spell the same binder.
#[must_use]
pub fn e0749(
    param: &str,
    first: &Ty,
    second: &Ty,
    primary: Span,
    interner: &Interner,
) -> Diagnostic {
    Diagnostic::error(
        "E0749",
        format!(
            "the impl parameter `{param}` is bound to both `{first}` and `{second}` by \
             this call; an impl head binds each parameter once. Coerce one operand to \
             the other's type",
            first = render_ty(first, interner),
            second = render_ty(second, interner),
        ),
        primary,
    )
}

/// **E0764** — a value the compiler KNOWS does not fit the scalar type it is
/// coerced into (owner ruling 2026-09-29: "we need to be explicit"). The value
/// is an integer literal or a fold over literals and `const`s
/// ([`crate::known_value`]); the target is the type of a `let` slot, a `::`
/// coercion, a list slot's element type, or an operator's own type, where the
/// value is the operator's exact answer (`9223372036854775807 + 1` is 2^63, and
/// `Int` holds no such value). Law 4 both directions: nothing
/// truncates, so `let x: u8 = 258;` is refused rather than holding 2. The range
/// is the target leaf's own ([`ck_hir::LeafRepr::int_range`]). Runtime
/// narrowing of a value the compiler cannot see (`(n)::u8`) never reaches here.
/// Single span on the value.
#[must_use]
pub fn e0764(
    value: i128,
    target: &Ty,
    range: (i128, i128),
    primary: Span,
    interner: &Interner,
) -> Diagnostic {
    let (lo, hi) = range;
    Diagnostic::error(
        "E0764",
        format!(
            "the value {value} does not fit `{ty}`, which holds {lo} to {hi}; a value \
             known at compile time is refused, never truncated",
            ty = render_ty(target, interner),
        ),
        primary,
    )
}

/// **E0764**, the no-answer form: an operation the compiler KNOWS the
/// operands of has no answer at its type at all, so there is no number to
/// name. `1 << 64` shifts past the width (the machine would mask the amount to
/// 0 and answer 1), `x / 0` divides by zero, and a `u64` product past `i128`
/// has no representable answer. The running binary would raise
/// `IntegerBound` there; a refusal the compiler can see is a compile error
/// (Law 1, V5). Single span on the operation.
#[must_use]
pub fn e0764_no_answer(
    why: IntRefusal,
    target: &Ty,
    primary: Span,
    interner: &Interner,
) -> Diagnostic {
    let reason = match why {
        IntRefusal::ShiftPastWidth => "the shift amount is outside the type's width",
        IntRefusal::DivideByZero => "the divisor is zero",
        IntRefusal::Overflow => "the exact answer is past every integer type",
    };
    Diagnostic::error(
        "E0764",
        format!(
            "this `{ty}` operation has no answer: {reason}; a refusal known at \
             compile time is a compile error, never a wrapped or masked number",
            ty = render_ty(target, interner),
        ),
        primary,
    )
}

/// **E0765** — a list whose element type differs from its slot's, and which is
/// not a literal (owner ruling 2026-09-29). Only a list LITERAL coerces into
/// another element type, element by element, each element under the scalar
/// law ([`crate::coerce::coerce_list_literal`]). A list the compiler cannot
/// read element by element (a local, a call result) has no operation that
/// converts it: reading an `Int` buffer at a `byte` stride answers a wrong
/// number, so the coercion is refused at the `let` slot and on the `::`
/// surface alike. Single span on the value.
#[must_use]
pub fn e0765(source: &Ty, target: &Ty, primary: Span, interner: &Interner) -> Diagnostic {
    Diagnostic::error(
        "E0765",
        format!(
            "a `{from}` does not coerce into `{to}`: only a list literal's elements \
             coerce, one by one; no operation converts the elements of a list value",
            from = render_ty(source, interner),
            to = render_ty(target, interner),
        ),
        primary,
    )
}

/// **E0766** — a type in a signature names a parameter that is not an
/// **earlier** one (`docs/05-control.md`, "A type may name an earlier
/// parameter"). `fn f(a: List<Int, b.size>, b: List<Int>)` reads `b` before it
/// exists; a parameter's own type cannot name the parameter either. Span on
/// the name, secondary on the parameter it names.
#[must_use]
pub fn e0766(name: &str, primary: Span, param: Span) -> Diagnostic {
    Diagnostic::error(
        "E0766",
        format!(
            "`{name}` is not an earlier parameter: a parameter's type may name only \
             the parameters before it"
        ),
        primary,
    )
    .with_label(param, "parameter declared here")
}

/// **E0767** — a `Size` argument that bounds the callee's signature is not a
/// value the compiler knows (`docs/05-control.md`, "A bound may be an
/// argument"). The call names the bound, and the bound is a capacity, so it
/// must fold: a literal, a `const`, arithmetic over them, or a `.size`. A
/// run-time `Int` would be a capacity learned at run time (Law 1). Span on the
/// argument, secondary on the callee.
#[must_use]
pub fn e0767(param: &str, primary: Span, callee: Span) -> Diagnostic {
    Diagnostic::error(
        "E0767",
        format!(
            "the argument for `{param}` bounds a type in the callee's signature, so it \
             must be a number the compiler has: a literal, a `const`, arithmetic over \
             them, or a `.size`; this one is known only at run time"
        ),
        primary,
    )
    .with_label(callee, "callee declared here")
}

/// **E0767**, in a body: a type names a `Size` parameter the signature bounds
/// no type by. The fact is the one [`e0767`] states: the value is known only at
/// run time, so it cannot be a capacity. Only a parameter the signature names
/// in a type makes the `fn` a template stamped per value, which is what makes
/// the parameter a constant inside each stamp.
#[must_use]
pub fn e0767_in_body(param: &str, primary: Span, decl: Span) -> Diagnostic {
    Diagnostic::error(
        "E0767",
        format!(
            "`{param}` bounds no type in its fn's signature, so the fn is not stamped per \
             value and `{param}` is known only at run time; a bound must be a number the \
             compiler has"
        ),
        primary,
    )
    .with_label(decl, "parameter declared here")
}

/// **E0768** — a `fn` declares a value binder, `fn total<n: Size>(…)` (R13,
/// `docs/05-control.md`, "A bound may be an argument"). A fn's `<…>` list binds
/// types only: nothing at a call supplies a number for a fn's value binder, so
/// the fn would lower with its size unknown. A bound in a signature comes from
/// a parameter, an earlier parameter's `.size` or a parameter of type `Size`.
/// Span on the binder.
#[must_use]
pub fn e0768(binder: &str, primary: Span) -> Diagnostic {
    Diagnostic::error(
        "E0768",
        format!(
            "`{binder}` is a value binder on a fn, and a fn binds types only; a bound in \
             its signature comes from a parameter: an earlier parameter's `.size`, or a \
             parameter of type `Size`"
        ),
        primary,
    )
}
