# Lexer

Turns a `.ck` source string into a stream of tokens with attached spans. Hand-rolled, single-pass, never fails fatally.

## Architectural choices

- **Hand-rolled.** No generator (`logos`, `nom`, etc.). The error-message and span-precision requirements ([../principles.md#errors-as-a-first-class-concern](../principles.md#errors-as-a-first-class-concern)) want hand control over every byte advance. Cost: a few hundred lines of straightforward Rust. Benefit: full control over diagnostics and spans.
- **Single-pass, no backtracking.** Each byte is read at most twice (one peek + one consume). Predictable performance; aligns with the Go-speed-compilation hard constraint.
- **Never fails fatally.** Invalid bytes, unterminated strings, unclosed block comments — all produce `SyntaxKind::Error` tokens with the span of the offending region and a diagnostic attached. The parser continues; the user sees every problem in one compile.
- **Trivia preserved.** Whitespace, newlines, and all three comment kinds emit as tokens so the CST is lossless ([01-front-end.md#architectural-rules](01-front-end.md#architectural-rules)). The parser skips trivia when assembling AST nodes; formatter and editor read it.
- **No literal content in tokens.** A token carries only `(kind, span)`. String body, number value, identifier text is re-sliced from the source via the span when needed. Tokens stay 16 bytes; copying is free.

## Span

`Span` is its own value type — independent of `Token`, carried by every CST node, AST node, HIR node, and diagnostic.

```rust
pub struct FileId(u32);
pub struct BytePos(u32);

pub struct Span {
    pub file:  FileId,
    pub start: BytePos,
    pub end:   BytePos,    // exclusive
}
```

12 bytes; 16 with padding. `BytePos` is byte offset into the file's UTF-8 bytes; conversion to (line, column) is a separate concern handled in `ck_diag` for rendering.

### Arithmetic

```rust
impl Span {
    pub fn join(self, other: Span) -> Span;       // span covering both; debug-panics if files differ
    pub fn cover(spans: &[Span]) -> Span;          // cover a slice
    pub fn contains(self, pos: BytePos) -> bool;
    pub fn shrink_to_start(self) -> Span;
    pub fn shrink_to_end(self) -> Span;
    pub fn is_empty(self) -> bool;
}
```

`Span::join` is the parser's primary tool: every multi-token AST node's span is the join of its first and last token spans. This is why arithmetic lives on `Span`, not on `Token` — joined spans outlive the tokens they were built from.

## Token

```rust
pub struct Token {
    pub kind: SyntaxKind,
    pub span: Span,
}
```

That is the whole shape. Identifiers, string literals, number literals carry no payload — readers re-slice the source via `span` when content is needed. Interning happens lazily, downstream in `ck_db`, not in the lexer.

## SyntaxKind

`SyntaxKind` is one enum covering every distinguishable token. Categories:

| Category | Examples | Notes |
|---|---|---|
| **Path/access punctuation** | `Colon2` (`::`), `Dot` (`.`), `LAngle` / `RAngle` (`<` / `>`), `LBracket` / `RBracket` (`[` / `]`) | The four-symbol grammar from [../syntax.md#the-orthogonal-four-symbol-rule](../syntax.md#the-orthogonal-four-symbol-rule). |
| **Delimiters** | `LParen`, `RParen`, `LBrace`, `RBrace` | Standard delimiters. Unions are spelled `or`; `|` is not in the grammar. |
| **Separators** | `Comma`, `Semicolon`, `Colon` (`:`) | `:` is type annotation / field label. |
| **Operators** | `Eq`, `EqEq`, `BangEq`, `LAngleEq`, `RAngleEq`, `Plus`, `Minus`, `Star`, `Slash`, `Percent`, `Arrow` (`->`), `FatArrow` (`=>`), `DotDot` (`..`), `DotDotEq` (`..=`) | `->` is the function-return arrow; `=>` is the lambda-body arrow ([../syntax.md#lambda-syntax](../syntax.md#lambda-syntax)). `..` is dual-purpose: the spread sigil in list / record patterns ([../syntax.md#list-patterns](../syntax.md#list-patterns)) and the exclusive-range operator in expression position (slice 23). `..=` is the inclusive-range operator (slice 23); maximal-munch precedence ensures `..=` lexes as one token rather than `DotDot Eq`. |
| **Boolean keywords** | `And`, `Or`, `Not`, `Is`, `IsNot` | Spelled as words. Lexer recognizes via the keyword table. |
| **Reserved keywords** | `Actor`, `Catch`, `Composes`, `Const`, `Data`, `Defer`, `Despawn`, `Effect`, `Else`, `Fn`, `For`, `Http`, `If`, `Impl`, `In`, `Let`, `Match`, `Mod`, `Provides`, `Receive`, `Record`, `Return`, `Seed`, `Spawn`, `State`, `Test`, `Trait`, `Where`, `When`, `While`, `With`, … | Full table built incrementally as syntax docs lock items. Singular `trait` declares a trait; `composes` introduces a record's trait-participation clause. `For` and `In` land with slice 16 ([../impl/03-parser.md#slice-16-for](../impl/03-parser.md#slice-16-for)); `If` and `Else` land with slice 21 ([../impl/03-parser.md#slice-21-if--else](../impl/03-parser.md#slice-21-if--else)); `While` lands with slice 22 ([../impl/03-parser.md#slice-22-while](../impl/03-parser.md#slice-22-while)); `Receive` / `Despawn` / `Http` (actor slots) land with slice 29 ([../impl/03-parser.md#slice-29-actor-declarations](../impl/03-parser.md#slice-29-actor-declarations)). **`Seed` was promoted from a contextual identifier to a hard keyword 2026-05-28** (locked design; lexer/parser update pending) — the `mock.seed.X` accessor pattern and the `TestStarted { ..., seed: u64 }` field name that originally justified contextual handling were design drift, since corrected (`seed fn` is the only legitimate use; `TestStarted.rnd_seed` is the renamed field). Slice 29 also **removed** the `Uses` keyword and the `<-` token from the actor grammar: actors do not bind providers (effects resolve callee-driven, and provider *selection* is per-environment config, never per-actor), so neither belongs in an actor body — `uses` lexes as an ordinary identifier. The `<-` token returns when the config-file grammar is parsed. **`assert` is not a keyword:** `Assert` is an ordinary ambient-effect identifier and `Assert::*` is path-expression syntax (the assert-statement form was retired with the assert-model rework — see [assert.md](../assert.md)); `assert` lexes as an ordinary identifier. |
| **Identifiers** | `Ident` | One kind. PascalCase vs camelCase is not the lexer's job; casing rules are enforced by the parser/resolver per declaration kind. |
| **Literals** | `IntLit`, `FloatLit`, `StringLit`, `CharLit`, `TrueKw` / `FalseKw` | Booleans are keywords; the parser treats them as boolean literals. |
| **Wildcard** | `Underscore` (`_`) | Distinct kind for grammar role ([../syntax.md#the-wildcard-_](../syntax.md#the-wildcard-_)). |
| **Trivia** | `Whitespace`, `Newline`, `LineComment` (`//`), `BlockComment` (`/* */`), `DocComment` (`///`) | Preserved in the CST. |
| **Error** | `Error` | Lexer-detected invalid byte sequences, unterminated strings, unclosed block comments. Carries a diagnostic. |
| **Sentinel** | `Eof` | End of file. |

`Newline` is currently its own kind separate from `Whitespace`. If the parser settles on a fully newline-insensitive grammar, the two fold together later. Cheap to merge; expensive to split, so keep them separate now.

## Lexer modes

A single mode for v0. CkLang has no string interpolation, no template literals, no embedded grammars at lex time. Modes (a state stack) can be added later if the design grows them.

A path-pattern mode for HTTP route templating is plausible if todo #8 lifts route syntax to language-level. Decision deferred.

## Documentation comments

CkLang uses C# `///` XML doc comments (project-cklang memory, 2026-05-21 lock). The lexer emits a `DocComment` trivia token for each `///` line, carrying the raw bytes between `///` and end-of-line. The lexer does **not** parse XML.

Adjacent `///` lines are not joined by the lexer; that grouping is the parser's job. The XML interior is parsed by a small sub-parser in `ck_parser` once that doc unblocks, producing structured `<summary>`, `<param>`, `<returns>`, `<raises>` elements.

## Comments

| Form | SyntaxKind | Behavior |
|---|---|---|
| `// to end of line` | `LineComment` | Trivia; preserved. |
| `/* ... */` | `BlockComment` | Trivia; preserved. **Nested block comments are TBD** — pending the design conversation. Lexer treats them as un-nested for v0; nesting is straightforward to add later. |
| `/// ...` | `DocComment` | Trivia; doc-comment lines preserved verbatim for parser to interpret. |

## Number literals

The v0 numeric grammar:

- **Decimal integers:** `42`, `1_000_000`.
- **Decimal floats:** `3.14`, `2.0`, `3.141_592`. Requires a digit on both sides of the dot — `42.` is `IntLit Dot`, never a float.
- **Hexadecimal integers:** `0x1F`, `0xCAFE_BABE`. Lowercase prefix only.
- **Binary integers:** `0b1010`, `0b1111_0000`. Lowercase prefix only.
- **Octal integers:** `0o755`, `0o17_55`. Lowercase prefix only.

Underscore separators are allowed between two digits of the same base, including the fractional part of a float. Leading (`_1`), trailing (`1_`), consecutive (`1__0`), or immediately-after-prefix (`0x_FF`) underscores are an `E0011` malformed-literal error.

Uppercase base prefixes (`0X1F`, `0B10`, `0O17`) fall through to the decimal path and surface as `E0008` "unsupported form". The lowercase-only rule is uniform with the rest of the grammar and avoids a second valid spelling for the same value.

**Out of v0 (each produces `E0008`):**

- Type suffixes: `42u32`, `1.0f64`.
- Exponent notation: `1e10`, `1.5e-3`.
- Uppercase base prefixes: `0X1F` (as above).

Accepting any of those implicitly would lock syntax that should be a deliberate decision; they will return when `types.md` revises the numeric tower (`Int` vs `i32` etc.).

## String literals

`""` and `"..."` both tokenize to `StringLit`. The `EmptyString` / `String` split (project-cklang memory, 2026-05-21 lock — types.md update pending) is a *type* distinction, applied at type-check time. The lexer doesn't peek at the body's emptiness.

Conservative v0 escape table: `\\`, `\"`, `\n`, `\t`, `\r`, `\0`. Any other backslash sequence is an `Error` token with an "unrecognized escape" diagnostic until the full table lands.

Multi-line strings, raw strings, byte strings, interpolation: not in v0.

## Character literals

`'x'`, `'\n'`. Same conservative-escape rule as strings. Unicode scalar values up to U+10FFFF. Whether `Char` is a primitive or sugar for `u32` is a design-doc question (types.md, pending); the lexer just tokenizes.

## Identifiers

```
identifier ::= XID_Start XID_Continue*
```

Unicode identifiers per UAX #31 (XID profile), same convention as Rust and Swift. The lexer admits identifiers; PascalCase-for-types and casing rules per declaration kind are enforced later by the parser and resolver.

Whether non-ASCII identifiers should be allowed at all (security/aesthetic tradeoff) is open. Default-permissive for v0; revisit as the stdlib lands.

## Diagnostic codes

Lexer diagnostics are part of the stable public contract: `.cktest` goldens assert the exact rendered form. Codes are allocated densely from `E0001`; downstream stages will pick up at the next free code. Each code is one-line; multi-label diagnostics land later per `docs/impl/08-diagnostics.md`.

| Code  | Meaning                                                                  | Token span                          |
|-------|--------------------------------------------------------------------------|-------------------------------------|
| E0001 | unrecognized character                                                   | single offending codepoint          |
| E0002 | unterminated block comment                                               | from `/*` to EOF                    |
| E0003 | unterminated string literal                                              | from opening `"` to recovery point (newline or EOF) |
| E0004 | unrecognized escape sequence                                             | the `\X` bytes; the surrounding literal becomes `Error` |
| E0005 | unterminated character literal                                           | from opening `'` to recovery point  |
| E0006 | empty character literal (`''`)                                           | the two-byte literal                |
| E0007 | multi-character character literal                                        | the whole `'...'` literal           |
| E0008 | extended numeric literal not yet supported (type suffix, exponent, uppercase base prefix) | from the leading digit through the trailing ident-continue run |
| E0011 | malformed numeric literal (bad underscore placement, missing/invalid base-body digit) | from the leading digit through the trailing ident-continue run |

`\"` and `\'` are accepted only in the matching context (string vs char). The other-context use produces E0004; that asymmetry will revisit if the unified escape table eventually accepts both everywhere.

## Open questions

- Full number-literal grammar — partially locked. v0 accepts decimal/hex/binary/octal integers (lowercase prefix only), decimal floats, and underscore separators between digits in all bases. Exponent notation, type suffixes, and uppercase prefixes remain `E0008`; they unlock with the next `types.md` revision.
- Full string-escape table — locks via a types.md or strings.md doc. The v0 set is `\\`, `\"`, `\'` (context-restricted), `\n`, `\t`, `\r`, `\0`.
- Nested block comments — small design conversation.
- `Newline` vs `Whitespace` merge — gated on parser locking the newline-sensitivity decision.
- Path-pattern lex mode — gated on todo #8.
- ASCII-only vs full XID identifiers — small design conversation.
