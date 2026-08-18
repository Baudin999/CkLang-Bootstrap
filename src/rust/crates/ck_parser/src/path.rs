//! Path / turbofish / coercion-target productions, split out of `expr.rs`
//! (turbofish slice, debt #33) when adding the bare-angle qualified-call head
//! (`Add<f32, f32, f32>::add`) pushed `expr.rs` over the R3 file-LoC cap. This
//! is the value-position path grammar and its two `::`-led tails — the
//! `::<…>` specialization turbofish and the `::Type` coercion target (§1b) —
//! plus the bare-angle generic-argument head. `<Actor>::spawn(args)` is now an
//! ordinary path call (`spawn` de-keyworded), no bespoke tail. All
//! methods are `impl Parser`; the visibilities mirror the ones they had in
//! `expr.rs` so the callers there (`parse_primary`, `parse_literal_primary`,
//! `parse_list_expr`) and the pattern parser reach them unchanged.

use ck_lex::SyntaxKind;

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
    /// syntax.md#disambiguating--from-comparison.
    ///
    /// `pub(super)` so the slice-13 pattern parser (`pattern.rs`) can
    /// reuse it for [`SyntaxKind::ConsPattern`] heads: a constructor
    /// pattern's path has the same shape as a value-position path
    /// (turbofish included), and re-implementing the production would
    /// split the grammatical contract across two files.
    pub(super) fn parse_path_expr(&mut self, allow_coercion_tail: bool) {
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
            // `::Name<Args>` in TERMINAL position is the coercion turbofish
            // carrying type arguments (`a::String<128>`), not a path step: a
            // path segment has nowhere to put them. Leave the whole `::` tail
            // unconsumed so the postfix loop folds it as a
            // [`SyntaxKind::CoercionExpr`] over this path — the identical CST
            // `(a)::String<128>` already produced, minus the parentheses. See
            // [`Self::at_terminal_coercion_target_with_args`] for the
            // disambiguation rule; it is DECLARED in `Grammar.ckx`
            // (`coercion_tail`).
            if allow_coercion_tail && self.at_terminal_coercion_target_with_args() {
                break;
            }
            self.bump(); // consume `::`
            // A `receive` slot keeps its keyword token (unlike de-keyworded
            // `spawn` / `despawn` / `http`), yet it is a callable slot the
            // supervisor names as the terminal segment `Actor::Actor::receive`
            // (owner, 2026-07-22). Accept the `Receive` keyword here as a path
            // segment; every other segment is an ordinary `Ident`.
            if self.at(SyntaxKind::Receive) {
                self.bump();
            } else if !self.expect(SyntaxKind::Ident, "E0052", "expected identifier after `::`") {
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

    /// True iff the `<` at the cursor opens a bare-angle generic-argument list
    /// whose matching `>` is immediately followed by `::` — the qualified head
    /// `Add<f32, f32, f32>::add`, where a segment step must continue the path.
    fn at_bare_angle_generic_head(&self) -> bool {
        debug_assert_eq!(self.current(), SyntaxKind::LAngle);
        self.bare_angle_follow(0)
            .is_some_and(|i| self.nth(i) == SyntaxKind::Colon2)
    }

    /// True iff the cursor sits on `:: Ident <` whose bare-angle list closes in
    /// TERMINAL position — the **coercion turbofish carrying type arguments**,
    /// `a::String<128>` / `xs::List<Int, 8>` (§1b: "`x::Name<…>` … names the
    /// WHOLE type"). Never the head segment: only a segment reached through
    /// `::` can be a coercion target, so `two(a < b, c > d)` — two comparisons
    /// in one argument list, whose tokens are all inside the scan's allow-list
    /// — is out of reach of this rule entirely.
    ///
    /// TERMINAL means the token after the matching `>` cannot BEGIN an
    /// expression — see [`Self::follow_ends_a_value_expression`]. That is the
    /// whole disambiguation, and it is exact rather than heuristic: a real `>`
    /// is the binary comparison operator, so it always takes a right operand
    /// and is therefore always followed by an expression-START token. The two
    /// sets are disjoint by construction, so no comparison can be read as a
    /// type-argument list and no coercion in one of these positions can be read
    /// as a comparison.
    fn at_terminal_coercion_target_with_args(&self) -> bool {
        if !(self.at(SyntaxKind::Colon2)
            && self.nth(1) == SyntaxKind::Ident
            && self.nth(2) == SyntaxKind::LAngle)
        {
            return false;
        }
        self.bare_angle_follow(2)
            .is_some_and(|i| self.follow_ends_a_value_expression(i))
    }

    /// True iff the token at offset `i` cannot BEGIN an expression, and so
    /// proves the `>` before it was not the comparison operator
    /// (`Grammar.ckx` · `coercion_tail`). The FOLLOW set of a terminal
    /// bare-angle coercion target, and nothing wider.
    ///
    /// `(` `.` `[` `{` are deliberately OUT: they continue or open an
    /// expression (call / member / index / record), so `x::T<8>.f()` keeps the
    /// parenthesised receiver. So are the value-position keywords `if`,
    /// `match`, `not`, `state`, `true`, `false` and every literal — each is an
    /// operand a real `>` may take.
    ///
    /// The DECLARATION keywords are what make the expression-bodied
    /// `fn f() -> T = x::T<8>` work: its tail ends at the next declaration, or
    /// at `Eof` on the last one. They come from the one place that already
    /// enumerates them ([`crate::is_top_level_decl_start`]), so a new
    /// declaration keyword cannot silently narrow this set — with ONE
    /// subtraction, which is what keeps the disjointness claim above literally
    /// true rather than nearly true: `trait` is also a VALUE head, the
    /// operator-witness reference `trait.method(…)` inside an `operator` body
    /// (operators B1, `parse_primary`). It ends an expression only when it is
    /// not that, which the `.` after it decides.
    fn follow_ends_a_value_expression(&self, i: usize) -> bool {
        match self.nth(i) {
            // The four bracket closers a value can sit inside: call /
            // paren-group, block / record, list literal / index, tuple literal.
            SyntaxKind::RParen
            | SyntaxKind::RBrace
            | SyntaxKind::RBracket
            | SyntaxKind::PipeRParen
            // The two separators: argument / element / match-arm lists, and
            // the statement boundary.
            | SyntaxKind::Comma
            | SyntaxKind::Semicolon
            // End of page — the last expression-bodied `fn` on a unit.
            | SyntaxKind::Eof => true,
            SyntaxKind::Trait => self.nth(i + 1) != SyntaxKind::Dot,
            kind => crate::is_top_level_decl_start(kind),
        }
    }

    /// Bounded, non-consuming speculative scan from the `<` at offset `start`,
    /// deciding whether it opens a **bare-angle generic-argument list** rather
    /// than a comparison (`total < limit`). Returns the OFFSET of the token
    /// immediately after the matching `>` — located by angle-nesting depth over
    /// only the tokens a type-argument list may contain — or `None` when the
    /// token run is not a generic-argument list at all. Any token that cannot
    /// appear in one (an operator, a delimiter, a statement boundary, `Eof`)
    /// ends the scan as a comparison, so the lookahead stays local; a hard cap
    /// bounds pathological input. The two callers differ only in which follow
    /// token they accept.
    fn bare_angle_follow(&self, start: usize) -> Option<usize> {
        const MAX_SCAN: usize = 256;
        debug_assert_eq!(self.nth(start), SyntaxKind::LAngle);
        let mut depth = 0i32;
        for i in start..MAX_SCAN {
            match self.nth(i) {
                SyntaxKind::LAngle => depth += 1,
                SyntaxKind::RAngle => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i + 1);
                    }
                }
                // `>>` closes two nesting levels at once (`Foo<Bar<T>>::x`).
                // It cleanly closes this head only when it takes depth exactly
                // to 0 (depth was 2); a shallower depth means the second `>`
                // spills past the head (glued to another `>`), so it is not a
                // generic head — a comparison (operators B1).
                SyntaxKind::RAngleAngle => {
                    depth -= 2;
                    if depth == 0 {
                        return Some(i + 1);
                    }
                    if depth < 0 {
                        return None;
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
                _ => return None,
            }
        }
        None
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
    /// after `::`.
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
