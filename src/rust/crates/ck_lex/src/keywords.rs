//! Keyword table. Maps an identifier's raw bytes to its reserved-word
//! `SyntaxKind`, or `None` for an ordinary identifier.
//!
//! Lives in its own module (extracted from `lib.rs` in slice 29) for two
//! reasons: it keeps `lib.rs` under the architectural per-file line cap
//! (R3) as the reserved-word set grows, and the table is the canonical
//! list of every hard keyword — a focused home makes drift against
//! `docs/impl/02-lexer.md` reviewable at a glance.
//!
//! The set grows as syntax docs lock items. Slice 29 added `receive`,
//! `despawn`, and `http` — the three actor slots that were not yet
//! keywords (`actor` / `spawn` / `state` / `uses` already were). They are
//! hard keywords, not contextual identifiers, because the parser holds no
//! source text and `despawn()` / `http(...)` are structurally identical
//! at the token level (`Ident (`); only a distinct keyword tells the
//! parser which slot it is. See `docs/impl/03-parser.md#slice-29-actor-declarations`.

use crate::SyntaxKind;

/// Map an identifier's raw bytes to a keyword kind, if any. Booleans, the
/// reserved word table from `docs/impl/02-lexer.md`, and `true`/`false`
/// all live here. `is not` is not a single keyword: the lexer emits
/// `Is` and `Not` as separate tokens and the parser combines them with
/// one-token lookahead (per `docs/impl/03-parser.md`).
pub(crate) fn keyword_lookup(bytes: &[u8]) -> Option<SyntaxKind> {
    let kw = match bytes {
        // Boolean keywords
        b"and" => SyntaxKind::And,
        b"or" => SyntaxKind::Or,
        b"not" => SyntaxKind::Not,
        b"is" => SyntaxKind::Is,
        // Boolean literals (live in the keyword table for grep-uniformity
        // even though their `SyntaxKind`s are named `*Kw`).
        b"true" => SyntaxKind::TrueKw,
        b"false" => SyntaxKind::FalseKw,
        // Reserved keywords
        b"actor" => SyntaxKind::Actor,
        // NB: `assert` is intentionally *not* a keyword. `Assert` is an
        // ordinary ambient effect (`Assert::guard`, `Assert::check`, …) and
        // `Assert::*` is plain path-expression syntax — see docs/assert.md.
        b"trap" => SyntaxKind::Trap,
        // `composes` introduces a record's trait-participation clause
        // (`record P composes Show, ...`) per docs/records.md. It is distinct
        // from singular `trait`, which declares the trait itself.
        b"composes" => SyntaxKind::Composes,
        b"const" => SyntaxKind::Const,
        b"data" => SyntaxKind::Data,
        b"defer" => SyntaxKind::Defer,
        b"despawn" => SyntaxKind::Despawn,
        b"effect" => SyntaxKind::Effect,
        b"else" => SyntaxKind::Else,
        b"fn" => SyntaxKind::Fn,
        b"for" => SyntaxKind::For,
        b"http" => SyntaxKind::Http,
        b"if" => SyntaxKind::If,
        b"impl" => SyntaxKind::Impl,
        b"in" => SyntaxKind::In,
        // `intrinsic` is the reserved body marker for a floor function
        // (`fn name(…) -> Ret = intrinsic`) — a hard keyword so the body form
        // is unambiguous in a text-less parser and `grep intrinsic` enumerates
        // the entire trusted floor surface (docs/impl/stdlib-floor-gaps.md §3).
        b"intrinsic" => SyntaxKind::Intrinsic,
        b"let" => SyntaxKind::Let,
        b"match" => SyntaxKind::Match,
        b"mod" => SyntaxKind::Mod,
        // `mut` marks the in-place form of the SINGLE mutation operator
        // (`with mut`, docs/syntax.md#mutation-with-and-with-mut; `let mut`
        // is its binding side, a later slice). A hard keyword — the parser
        // holds no source text — reserved whole at MA3c-2a.
        b"mut" => SyntaxKind::Mut,
        // `newtype` and `type` are the opaque-primitive and alias
        // type-declaration keywords (Q4 lock 2026-05-29, docs/types.md).
        b"newtype" => SyntaxKind::Newtype,
        // `operator` introduces an operator declaration (operators B1). A hard
        // keyword so `operator infix + { … }` is unambiguous in a text-less
        // parser; the fixity words and field labels stay contextual identifiers.
        b"operator" => SyntaxKind::Operator,
        b"provides" => SyntaxKind::Provides,
        // `rec` is the recursion-depth marker between `fn` and the name
        // (`fn rec<N> name(...)`, owner-decided 2026-07-01). A hard keyword —
        // it appears in a fixed position and `grep rec<` enumerates every
        // declared recursion bound. FS5.2, docs/impl/memory-model/arenas.md.
        b"rec" => SyntaxKind::Rec,
        b"receive" => SyntaxKind::Receive,
        b"record" => SyntaxKind::Record,
        b"return" => SyntaxKind::Return,
        // `seed` is the precedence-marker modifier on a `seed fn` inside a
        // test block (slice 27; promoted to a hard keyword in slice 30 once
        // its two prior identifier uses — `TestStarted.seed` and
        // `l.seed.clear()` — were removed as design drift).
        b"seed" => SyntaxKind::Seed,
        b"spawn" => SyntaxKind::Spawn,
        b"state" => SyntaxKind::State,
        b"test" => SyntaxKind::Test,
        b"trait" => SyntaxKind::Trait,
        b"type" => SyntaxKind::Type,
        b"where" => SyntaxKind::Where,
        b"when" => SyntaxKind::When,
        b"while" => SyntaxKind::While,
        b"with" => SyntaxKind::With,
        _ => return None,
    };
    Some(kw)
}
