//! Which impl methods are **templates over their impl's binders** (R10,
//! `redesign_lists.md` G5a).
//!
//! An impl head binds names its methods may spell: `T` in `impl<T>
//! Holder<Box<T>, T>`, `n` in `impl Counter<List<Int, n>>`. A method whose
//! checked template mentions one is stamped per call's value of it, from the
//! dispatch the checker recorded (`ck_types::GenericInst`), exactly as a
//! generic `fn` is stamped from its turbofish (LC6). A method that mentions
//! none is one copy for every value: `fn len(c: List) -> usize` inside `impl
//! Collection<List<Int, n>, Int>` reads no `n`, and a bare `c: List` receiver
//! does not even name one.
//!
//! The answer is a whole-closure fact, because a caller's stamp key needs it
//! and no callee body is in hand at the call. It is recorded by the main body
//! check (`super::typecheck::check_bodies`), from the one check each such
//! method gets there, and stored in [`super::Tables`].

use std::collections::HashMap;

use ck_hir::FnId;

/// Every impl method whose signature carries binders, mapped to which of them
/// (`FnSignature::type_params`, in order) its template mentions
/// (`ck_types::binders_in_use`). A method absent here is not an impl method
/// with binders; one present with no binder in use is a single copy.
pub(crate) type ImplTemplates = HashMap<FnId, Vec<bool>>;
