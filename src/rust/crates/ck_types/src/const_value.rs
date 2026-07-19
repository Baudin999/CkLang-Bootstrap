//! The [`ConstValue`] — a compile-time value filling a named lowercase value
//! parameter (the `12` in `List<Int, 12>`) — and its symbolic form
//! [`ConstExpr`], the type-arithmetic sublanguage of a **generic impl head**
//! (`String<sa + sb>`, open-questions #25).

use ck_hir::Symbol;

/// A compile-time **value** that fills a named lowercase value parameter (the
/// `12` in `List<Int, 12>`).
///
/// Two forms:
///
/// - [`Int`](ConstValue::Int) — a resolved literal. This is the **only**
///   post-resolution form: every concrete type that escapes name resolution
///   carries an `Int` (the capture pass const-evaluates any [`Sym`](ConstValue::Sym)
///   to an `Int` before a resolved `Ty` is produced).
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
