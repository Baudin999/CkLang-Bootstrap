//! Numeric-literal lexing — the based-int (`0x`/`0b`/`0o`) and decimal
//! (`IntLit` / `FloatLit`) scanners. Split out of `lib.rs` (an `impl Lexer`
//! extension in a sibling module, the same shape `ck_syntax` uses) to hold that
//! file under its R3 cap; the scanning contract is unchanged.

use ck_diag::Diagnostic;
use ck_span::{BytePos, Span};

use crate::{
    Lexer, NumBase, SyntaxKind, clamp_to_u32, is_extended_numeric_start, is_ident_continue,
};

impl Lexer<'_> {
    /// Numeric literal: decimal int / float, hex (`0x`), binary (`0b`), or
    /// octal (`0o`). Lowercase prefix only — `0X1F` falls through to the
    /// decimal path and triggers E0008 ("unsupported form").
    ///
    /// Underscore separators are allowed only between two digits of the
    /// same base (`1_000`, `0xCAFE_BABE`, `3.141_592`). Leading, trailing,
    /// or consecutive underscores produce E0011.
    ///
    /// A trailing `.` (`42.`) is `IntLit` `Dot` — the float branch requires
    /// a digit on both sides of the dot. Exponents (`1e10`) and type
    /// suffixes (`42u32`) are not v0 and produce E0008.
    pub(crate) fn scan_number_lit(&mut self, start: usize) -> SyntaxKind {
        // Lowercase base prefix dispatch. `0` followed by `x`/`b`/`o`
        // selects the based-int scanner; everything else (including
        // uppercase `0X`/`0B`/`0O`) falls through to the decimal path so
        // a single E0008 catches all "unsupported numeric form" cases.
        if self.src[self.pos] == b'0' && self.pos + 1 < self.src.len() {
            let base = match self.src[self.pos + 1] {
                b'x' => Some(NumBase::Hex),
                b'b' => Some(NumBase::Bin),
                b'o' => Some(NumBase::Oct),
                _ => None,
            };
            if let Some(base) = base {
                return self.scan_based_int(start, base);
            }
        }
        self.scan_decimal_number(start)
    }

    /// Scan a `0x` / `0b` / `0o` integer body. Called with `self.pos`
    /// pointing at the leading `0`; consumes the prefix internally.
    fn scan_based_int(&mut self, start: usize, base: NumBase) -> SyntaxKind {
        self.pos += 2; // consume `0x` / `0b` / `0o`

        let mut digit_count: usize = 0;
        let mut malformed: Option<&'static str> = None;

        loop {
            if self.pos >= self.src.len() {
                break;
            }
            let b = self.src[self.pos];
            if base.is_digit(b) {
                self.pos += 1;
                digit_count += 1;
                continue;
            }
            if b == b'_' {
                if digit_count > 0
                    && self.pos + 1 < self.src.len()
                    && base.is_digit(self.src[self.pos + 1])
                {
                    self.pos += 2;
                    digit_count += 1;
                    continue;
                }
                malformed = Some(if digit_count == 0 {
                    "underscore separator must be preceded by a digit"
                } else if self.pos + 1 < self.src.len() && self.src[self.pos + 1] == b'_' {
                    "consecutive underscores are not allowed"
                } else {
                    "cannot end with an underscore separator"
                });
                break;
            }
            if is_ident_continue(b) {
                // Non-base digit (e.g. `G` in hex) or trailing suffix.
                malformed = Some("invalid digit");
                break;
            }
            break;
        }

        if let Some(reason) = malformed {
            self.sweep_to_literal_end();
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            self.diagnostics.push(Diagnostic::error(
                "E0011",
                format!("malformed {} literal: {reason}", base.name()),
                span,
            ));
            return SyntaxKind::Error;
        }

        if digit_count == 0 {
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            self.diagnostics.push(Diagnostic::error(
                "E0011",
                format!(
                    "{} literal `{}` requires at least one digit after the prefix",
                    base.name(),
                    base.prefix_str(),
                ),
                span,
            ));
            return SyntaxKind::Error;
        }

        SyntaxKind::IntLit
    }

    fn scan_decimal_number(&mut self, start: usize) -> SyntaxKind {
        if let Err(reason) = self.consume_dec_digit_run() {
            self.sweep_to_literal_end();
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            self.diagnostics.push(Diagnostic::error(
                "E0011",
                format!("malformed numeric literal: {reason}"),
                span,
            ));
            return SyntaxKind::Error;
        }

        // Float branch requires a digit on BOTH sides of the dot:
        // `42.` → `IntLit Dot`, `3.14` → `FloatLit`, `0..10` → range. A `_`
        // immediately after the dot does not start a float either, so
        // `3._x` is `IntLit Dot Ident`.
        let mut is_float = false;
        if self.pos + 1 < self.src.len()
            && self.src[self.pos] == b'.'
            && self.src[self.pos + 1].is_ascii_digit()
        {
            is_float = true;
            self.pos += 1; // consume `.`
            if let Err(reason) = self.consume_dec_digit_run() {
                self.sweep_to_literal_end();
                let span = Span::new(
                    self.file,
                    BytePos(clamp_to_u32(start)),
                    BytePos(clamp_to_u32(self.pos)),
                );
                self.diagnostics.push(Diagnostic::error(
                    "E0011",
                    format!("malformed numeric literal: {reason}"),
                    span,
                ));
                return SyntaxKind::Error;
            }
        }

        // Catch extended-literal forms (suffix `42u32`, exponent `1e10`,
        // uppercase base prefix `0X1F`) eagerly so the user sees a lexer
        // diagnostic instead of a cryptic downstream parse error. Trigger
        // is a letter or `_` immediately after the digit run; the whole
        // ident-continue tail folds into the bad-literal span.
        if self.pos < self.src.len() && is_extended_numeric_start(self.src[self.pos]) {
            self.sweep_to_literal_end();
            let span = Span::new(
                self.file,
                BytePos(clamp_to_u32(start)),
                BytePos(clamp_to_u32(self.pos)),
            );
            self.diagnostics.push(Diagnostic::error(
                "E0008",
                "extended numeric literal not yet supported (type suffixes like `42u32`, exponent notation like `1e10`, and uppercase base prefixes like `0X1F` are not in v0)",
                span,
            ));
            return SyntaxKind::Error;
        }

        if is_float {
            SyntaxKind::FloatLit
        } else {
            SyntaxKind::IntLit
        }
    }
}
