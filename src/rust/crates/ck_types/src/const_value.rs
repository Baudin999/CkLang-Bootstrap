//! The [`ConstValue`] — a compile-time value filling a named lowercase value
//! parameter (the `12` in `List<Int, 12>`).

/// A compile-time **value** that fills a named lowercase value parameter (the
/// `12` in `List<Int, 12>`). Only literals are representable today — the
/// `const`-evaluation rules ([open-questions #25]) lift this to const-param
/// values and size arithmetic later.
///
/// [open-questions #25]: ../../../../docs/open-questions.md
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ConstValue {
    /// An integer literal value argument (`12`, `4096`).
    Int(u64),
}
