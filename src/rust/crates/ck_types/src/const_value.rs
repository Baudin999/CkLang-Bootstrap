//! The [`ConstValue`] — a compile-time value filling a named lowercase value
//! parameter (the `12` in `List<Int, 12>`) — and its symbolic form
//! [`ConstExpr`], the type-arithmetic sublanguage of a **generic impl head**
//! (`String<sa + sb>`, open-questions #25).

use ck_hir::{Symbol, TypeId};

/// A compile-time **value** that fills a named lowercase value parameter (the
/// `12` in `List<Int, 12>`, the `USD` in `Money<USD>`).
///
/// Three forms:
///
/// - [`Int`](ConstValue::Int) — a resolved integer literal. A numeric-typed
///   value parameter (`size: Size`) fills its slot with this.
/// - [`Tag`](ConstValue::Tag) — a resolved **concrete tag**: a nullary `data`
///   variant filling a value parameter whose declared type is that `data` union
///   (`currency: Currency` filled by `USD`). Carries the variant's own
///   [`TypeId`], so `Money<USD>` and `Money<EUR>` carry **distinct** tags —
///   the identity that makes them distinct types (`plan_parameters.md` §0) and
///   **distinct coherence rows** (`plan_coherence.md` §1b: a concrete tag is a
///   key discriminant, not a wildcard). Unlike [`Sym`](ConstValue::Sym) a tag is
///   already concrete — it is never const-evaluated, it *is* the value.
/// - [`Sym`](ConstValue::Sym) — a **symbolic** value expression, appearing ONLY
///   inside a generic impl head's stored type arguments (`impl Concat<String<sa>,
///   String<sb>, String<sa + sb>>`). It names value parameters bound by the head
///   and is const-evaluated to an `Int` at each concrete instantiation.
///
/// [open-questions #25]: ../../../../docs/open-questions.md
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ConstValue {
    /// A resolved integer literal value argument (`12`, `4096`).
    Int(u64),
    /// A resolved concrete tag: the [`TypeId`] of the nullary `data` variant
    /// filling a tag-typed value parameter (`Money<USD>` → the `Currency::USD`
    /// variant id). A key discriminant, never wildcarded (`plan_coherence.md`
    /// §1b).
    Tag(TypeId),
    /// A symbolic value expression — an impl-head value parameter or arithmetic
    /// over them (`sa`, `sa + sb`, `2 * n`). Never escapes to a resolved type.
    Sym(ConstExpr),
}

/// A **type-level value expression** in a generic impl head — the minimal
/// arithmetic sublanguage the const-parameterised-generics slice needs.
///
/// A `Call` carries the resolved **method** [`Symbol`] (e.g. `add`), never an
/// operator glyph or a Rust operator: the glyph→method binding is read from the
/// operator table (content) at lift time, so the const-eval engine only ever
/// sees a method name it resolves through coherence — no operator knowledge in
/// Rust. Deliberately the seed of the later general const-evaluator; only
/// literals, parameter references, and method calls are built for now.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ConstExpr {
    /// A literal (`12`).
    Lit(u64),
    /// A reference to an impl-head value parameter (`sa`).
    Param(Symbol),
    /// A method application over sub-expressions (`sa + sb` → `add(sa, sb)`),
    /// carrying the resolved method name and its argument expressions.
    Call {
        /// The resolved method the operator glyph desugars to (`add`, `mul`, …).
        method: Symbol,
        /// The argument expressions, in operand order.
        args: Vec<ConstExpr>,
    },
}
