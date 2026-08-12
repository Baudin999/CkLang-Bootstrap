//! Keyword table. Maps an identifier's raw bytes to its reserved-word
//! `SyntaxKind`, or `None` for an ordinary identifier.
//!
//! Lives in its own module (extracted from `lib.rs` in slice 29) for two
//! reasons: it keeps `lib.rs` under the architectural per-file line cap
//! (R3) as the reserved-word set grows, and the table is the canonical
//! list of every hard keyword — a focused home makes drift against
//! `docs/impl/02-lexer.md` reviewable at a glance.
//!
//! The set grows as syntax docs lock items — and shrinks when a keyword is
//! provably unnecessary. The actor phase (owner, 2026-07-21) de-keyworded
//! `despawn` / `http`, and the spawn-kernel slice de-keyworded `spawn`: all
//! three are ordinary `fn` slots now, recognized **by name** at the accessor
//! (`ck_syntax::ast::actors`), and `<Actor>::spawn()` is an ordinary path call
//! (no `SpawnExpr`, no `Spawn` token). Only `receive` KEEPS keyword status
//! among the actor slots — its `<Msg>` is a generic-ARGUMENT the text-less
//! parser cannot route through the fn-generic-PARAMETER grammar; it accepts an
//! optional leading `fn` for a uniform surface. `actor` / `state` remain hard
//! keywords (block/declaration grammar, no `fn` shape). See
//! `docs/impl/03-parser.md#slice-29-actor-declarations`.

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
        // `concurrency` is the receive slot's TAIL CLAUSE (`fn receive<Inc>(m: Inc)
        // -> Unit concurrency 12 { … }`, owner decision D2, 2026-08-11): the
        // number of slots that receive's mailbox reserves. A hard keyword for the
        // same reason `rec` is one — it appears in a fixed position, the parser
        // holds no source text, and `grep concurrency` enumerates every declared
        // mailbox bound. It is deliberately NOT a generic argument: `<…>` beside a
        // dispatch key would make the message type and the depth one list.
        b"concurrency" => SyntaxKind::Concurrency,
        b"const" => SyntaxKind::Const,
        b"data" => SyntaxKind::Data,
        b"defer" => SyntaxKind::Defer,
        b"effect" => SyntaxKind::Effect,
        b"else" => SyntaxKind::Else,
        b"fn" => SyntaxKind::Fn,
        // `Fn` is the head of the function TYPE `Fn(T, U) -> R` (type position
        // only). Reserved for the reason stated at the top of this file — the
        // parser holds no source text, so a contextual head is not available to
        // it — and it collides with nothing: no `.ck` source names a type `Fn`.
        // The type it lifts to (`ck_types::Ty::Fn`) already existed in full;
        // only its SPELLING was missing.
        b"Fn" => SyntaxKind::FnTypeKw,
        b"for" => SyntaxKind::For,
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
        // `receive` keeps keyword status (owner, 2026-07-21); `spawn` de-keyworded
        // at the spawn-kernel slice — see the module docstring.
        b"receive" => SyntaxKind::Receive,
        b"record" => SyntaxKind::Record,
        b"return" => SyntaxKind::Return,
        // `seed` is the precedence-marker modifier on a `seed fn` inside a
        // test block (slice 27; promoted to a hard keyword in slice 30 once
        // its two prior identifier uses — `TestStarted.seed` and
        // `l.seed.clear()` — were removed as design drift).
        b"seed" => SyntaxKind::Seed,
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
