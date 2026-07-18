//! Path / turbofish / coercion-target productions, split out of `expr.rs`
//! (turbofish slice, debt #33) when adding the bare-angle qualified-call head
//! (`Add<f32, f32, f32>::add`) pushed `expr.rs` over the R3 file-LoC cap. This
//! is the value-position path grammar and its three `::`-led tails — the
//! `::<…>` specialization turbofish, the `::Type` coercion target (§1b), and the
//! `:: spawn` actor-spawn form — plus the bare-angle generic-argument head. All
//! methods are `impl Parser`; the visibilities mirror the ones they had in
//! `expr.rs` so the callers there (`parse_primary`, `parse_literal_primary`,
//! `parse_list_expr`) and the pattern parser reach them unchanged.

use ck_lex::SyntaxKind;
use ck_syntax::Checkpoint;

use crate::Parser;

impl Parser {
    /// `Segment (:: Segment)*` in value position, where each segment is
    /// `Ident Turbofish?` (the optional `Turbofish` carries the value-
    /// position type-argument list — see `parse_turbofish` below).
    /// Slice 24 added the turbofish branch: on `::<`, the production
    /// wraps `:: <TypeExpr,*>` in a [`SyntaxKind::Turbofish`] node and
    /// keeps going — `List::<String>::new` parses as one [`SyntaxKind::PathExpr`]
    /// with an embedded `Turbofish` between the second and third
    /// segments. Disambiguation is local: the parser only looks one
    /// non-trivia token ahead of `::` to choose turbofish-vs-path-step,
    /// matching the rule locked in
    /// [syntax.md#disambiguating--from-comparison](../../../../docs/syntax.md#disambiguating--from-comparison).
    ///
    /// `pub(super)` so the slice-13 pattern parser (`pattern.rs`) can
    /// reuse it for [`SyntaxKind::ConsPattern`] heads: a constructor
    /// pattern's path has the same shape as a value-position path
    /// (turbofish included), and re-implementing the production would
    /// split the grammatical contract across two files.
    pub(super) fn parse_path_expr(&mut self) {
        self.builder.start_node(SyntaxKind::PathExpr);
        self.bump(); // leading Ident (validated by caller)
        // A **bare-angle** generic-argument list on the head segment — the
        // qualified trait-call surface `Add<f32, f32, f32>::add(…)` (§1b, debt
        // #33). Guarded by a speculative scan so a comparison `total < limit`
        // is never mis-read (see `parse_bare_angle_generic_args`).
        self.parse_bare_angle_generic_args();
        if self.at_turbofish_start() {
            self.parse_turbofish();
        }
        loop {
            if !self.at(SyntaxKind::Colon2) {
                break;
            }
            // After consuming any turbofish on the previous segment, a
            // `::<` here would be a second turbofish without an
            // intervening ident — disallowed. Break and let outer
            // recovery handle the stray `::<`.
            if self.nth(1) == SyntaxKind::LAngle {
                break;
            }
            // `:: spawn` is the actor spawn expression, not a path segment
            // (`spawn` is a reserved keyword, never an `Ident`). Stop here and
            // leave the `:: spawn` for `parse_spawn_tail` (dispatched by the
            // `parse_primary` caller) to wrap the parsed target in a
            // `SpawnExpr`.
            if self.nth(1) == SyntaxKind::Spawn {
                break;
            }
            self.bump(); // consume `::`
            if !self.expect(SyntaxKind::Ident, "E0052", "expected identifier after `::`") {
                break;
            }
            // A bare-angle generic list may also sit on an inner segment
            // (`Mod::Add<f32, f32, f32>::add`) — same speculative guard.
            self.parse_bare_angle_generic_args();
            if self.at_turbofish_start() {
                self.parse_turbofish();
            }
        }
        self.builder.finish_node();
    }

    /// After a path segment's `Ident`, optionally consume a **bare-angle**
    /// generic-argument list — `Type<Args>::` in expression position (the
    /// qualified trait-call head `Add<f32, f32, f32>::add`, §1b / debt #33).
    /// The `<` is consumed as a generic opener ONLY when the speculative scan
    /// [`Self::at_bare_angle_generic_head`] confirms its matching `>` is
    /// immediately followed by `::` — otherwise `<` stays a comparison operator
    /// and this is a no-op. Inside the args `<` is a type-context opener, the
    /// same contained-ambiguity rule the coercion target uses.
    fn parse_bare_angle_generic_args(&mut self) {
        if self.at(SyntaxKind::LAngle) && self.at_bare_angle_generic_head() {
            self.parse_generic_args();
        }
    }

    /// Bounded, non-consuming speculative scan from a `<` (the cursor's current
    /// token) deciding whether it opens a **bare-angle generic-argument list**
    /// on a path segment (`Add<f32, f32, f32>::add`) rather than a comparison
    /// (`total < limit`). True iff the matching `>` — located by angle-nesting
    /// depth over only the tokens a type-argument list may contain — is
    /// immediately followed by `::` (a segment step must continue the path).
    /// Any token that cannot appear in a generic-argument list (an operator, a
    /// delimiter, a statement boundary, `Eof`) ends the scan as a comparison,
    /// so the lookahead stays local; a hard cap bounds pathological input.
    fn at_bare_angle_generic_head(&self) -> bool {
        const MAX_SCAN: usize = 256;
        debug_assert_eq!(self.current(), SyntaxKind::LAngle);
        let mut depth = 0i32;
        for i in 0..MAX_SCAN {
            match self.nth(i) {
                SyntaxKind::LAngle => depth += 1,
                SyntaxKind::RAngle => {
                    depth -= 1;
                    if depth == 0 {
                        return self.nth(i + 1) == SyntaxKind::Colon2;
                    }
                }
                // `>>` closes two nesting levels at once (`Foo<Bar<T>>::x`).
                // It cleanly closes this head only when it takes depth exactly
                // to 0 (depth was 2); a shallower depth means the second `>`
                // spills past the head (glued to another `>`), so it is not a
                // `::`-continued generic head — a comparison (operators B1).
                SyntaxKind::RAngleAngle => {
                    depth -= 2;
                    if depth == 0 {
                        return self.nth(i + 1) == SyntaxKind::Colon2;
                    }
                    if depth < 0 {
                        return false;
                    }
                }
                // Tokens a generic-argument list may legitimately contain: type
                // names + path steps (`Mod::Type`), separators, type-level value
                // args (`List<Int, 2>`, `Role<"Admin">`, `Sized<_>`), tuple-type
                // delimiters/labels, and `or`-union members.
                SyntaxKind::Ident
                | SyntaxKind::Colon2
                | SyntaxKind::Comma
                | SyntaxKind::IntLit
                | SyntaxKind::StringLit
                | SyntaxKind::Underscore
                | SyntaxKind::LParenPipe
                | SyntaxKind::PipeRParen
                | SyntaxKind::Colon
                | SyntaxKind::Or => {}
                // Anything else — not a generic-argument list: it is a comparison.
                _ => return false,
            }
        }
        false
    }

    /// Parse an `Ident`-headed primary: a value-position path, or — when a
    /// `:: spawn` follows the path — the actor spawn expression
    /// `<TypePath>::spawn(args)`. The path parser stops before a `:: spawn` (it
    /// cannot consume the reserved `spawn` keyword as a path segment); this
    /// wrapper then folds the parsed target path + arg list into a `SpawnExpr`.
    /// Any other path stays a bare `PathExpr`. `spawn` stays reserved: this is
    /// the only value-position site it is legal (beside the actor `spawn` SLOT).
    pub(super) fn parse_path_or_spawn(&mut self) {
        let cp = self.builder.checkpoint();
        self.parse_path_expr();
        if self.at(SyntaxKind::Colon2) && self.nth(1) == SyntaxKind::Spawn {
            self.parse_spawn_tail(cp);
        }
    }

    /// Wrap an already-parsed target path (at checkpoint `cp`) and the
    /// trailing `:: spawn (args)` in a [`SyntaxKind::SpawnExpr`] — the actor
    /// spawn expression `<TypePath>::spawn(args)`. The caller
    /// ([`Self::parse_primary`]) has verified the cursor sits on `:: spawn`
    /// after the target path. The `Spawn` token kind is the signal — `spawn`
    /// stays a reserved keyword with no contextual re-interpretation. A
    /// missing `(` after `spawn` is **E0126** (the arg list is mandatory: a
    /// spawn is always a call).
    fn parse_spawn_tail(&mut self, cp: Checkpoint) {
        self.builder.start_node_at(cp, SyntaxKind::SpawnExpr);
        self.bump(); // consume `::`
        self.bump(); // consume the `spawn` keyword
        if self.at(SyntaxKind::LParen) {
            self.parse_arg_list();
        } else {
            self.emit_error_at_cursor("E0126", "expected `(` after `spawn`");
        }
        self.builder.finish_node();
    }

    /// True iff the cursor sits on the two-token turbofish opener
    /// (`::` immediately followed by `<`, modulo trivia). Used by
    /// [`Self::parse_path_expr`] and by the pattern parser to keep one
    /// lookahead rule across value and pattern positions.
    pub(super) fn at_turbofish_start(&self) -> bool {
        self.at(SyntaxKind::Colon2) && self.nth(1) == SyntaxKind::LAngle
    }

    /// `:: < TypeExpr (, TypeExpr)* ,? >` — value-position type-argument
    /// list. The leading `::` is consumed unconditionally (the caller
    /// has verified it via [`Self::at_turbofish_start`]); the bracketed
    /// payload is delegated to the existing [`Self::parse_generic_args`]
    /// helper so the type-argument shape stays in one place. The wrapper
    /// [`SyntaxKind::Turbofish`] gives the AST projection a single
    /// accessor per segment without rediscriminating tokens at the
    /// `PathExpr` level.
    pub(super) fn parse_turbofish(&mut self) {
        self.builder.start_node(SyntaxKind::Turbofish);
        self.bump(); // consume `::`
        self.parse_generic_args();
        self.builder.finish_node();
    }

    /// True iff the cursor sits on the **coercion turbofish** opener — `::`
    /// immediately followed by an `Ident` (the letter-led target of the
    /// `<value>::Type` coercion surface, §1b). Distinct from
    /// [`Self::at_turbofish_start`] (`::<`, specialization) by the first token
    /// after `::`. A `:: spawn` (reserved keyword, not an `Ident`) is never a
    /// coercion target; the actor spawn path claims it upstream.
    pub(super) fn at_coercion_target_start(&self) -> bool {
        self.at(SyntaxKind::Colon2) && self.nth(1) == SyntaxKind::Ident
    }

    /// `:: TypeExpr` — the coercion turbofish target on a value-primary
    /// receiver (`8::i32`, `"hi"::String`, `[]::List<Int, 2>`). The leading
    /// `::` is consumed (the caller verified it via
    /// [`Self::at_coercion_target_start`]); the target is a single
    /// [`Self::parse_type_expr_single`] type, so inside it `<` is an ordinary
    /// generic opener (type context — the contained resolution of the
    /// angle-bracket ambiguity). The wrapper [`SyntaxKind::CoercionTarget`]
    /// keeps the coercion surface distinct from the specialization
    /// [`SyntaxKind::Turbofish`] for the type stage's two-surface readers.
    pub(super) fn parse_coercion_target(&mut self) {
        self.builder.start_node(SyntaxKind::CoercionTarget);
        self.bump(); // consume `::`
        self.parse_type_expr_single();
        self.builder.finish_node();
    }
}
