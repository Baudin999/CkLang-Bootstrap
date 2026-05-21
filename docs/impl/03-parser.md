# Parser

Consumes a token stream from the lexer ([02-lexer.md](02-lexer.md)) and produces a lossless concrete syntax tree (CST). The AST is a typed projection over the CST that downstream stages walk.

Hand-rolled predictive recursive descent. Single-pass over the token stream, no backtracking, bounded lookahead.

## Architectural choices

- **Hand-rolled recursive descent.** Same reasoning as the lexer: error-message quality and span precision want hand control. The four-symbol grammar from [../syntax.md](../syntax.md) is LL(1) almost everywhere; bounded lookahead handles the remaining cases.
- **Predictive, no backtracking.** Each grammar production decides which branch to take by peeking at the next token (occasionally two). When in doubt, the parser commits and lets error recovery handle wrongness rather than rewinding.
- **Lossless CST first, typed AST as projection.** The CST is the source of truth — every token, every trivia, every error span is preserved. The AST is a thin set of typed views over CST nodes giving the rest of the compiler a structured traversal API. AST and CST share node identity; spans match.
- **Never fails fatally.** Every production may emit an `Error` CST node in place of a missing child. The parser keeps going; the user sees every problem in one compile. See [Error recovery](#error-recovery).
- **Spans via `Span::join`.** Every multi-token CST node's span is the join of its first and last child spans. Empty productions produce zero-width spans at the cursor position.

## CST shape

Untyped nodes carrying a `SyntaxKind`, organized as a tree of children. Each child is either another node or a token. The model follows rust-analyzer / Roslyn conventions.

**Library choice — custom (locked 2026-05-21).** Reasons: the workspace had zero external dependencies before `ck_syntax`, and keeping that invariant matters for supply-chain control and the closed-modules principle. The custom tree is hand-rolled in ~200 lines: `SyntaxNode { kind, span, children: Vec<SyntaxChild> }`, `SyntaxChild = Node(Box<SyntaxNode>) | Token(Token)`. A rowan-style green/red tree can be retrofitted later if structural-editing tools want it; the slice-3 surface (`render_cst`, the builder API) is small enough that callers won't notice.

### Node and token kinds

`SyntaxKind` (declared in `ck_lex`) is the single source of truth for *both* terminal tokens and non-terminal node kinds; `ck_syntax` does not declare its own enum. The lexer only ever emits the terminal variants; the parser uses the non-terminal variants. The `Error` variant is intentionally shared — context (`SyntaxChild::Token` vs `SyntaxChild::Node`) disambiguates.

- **Token kinds** — every variant from [02-lexer.md#syntaxkind](02-lexer.md#syntaxkind).
- **Node kinds** — one per grammar production. Slice 3 shipped `SourceFile` and `ModuleHeader`. Slice 5 added `RecordDecl`, `RecordField`, `GenericParams`, `GenericArgs`, `TraitsClause`, `TypeExpr`, `TypePath`. Slice 6 added `DataDecl`, `DataVariant`, `VariantPositional`, `VariantNamed` (named-variant fields reuse `RecordField` so a record body and a named-variant payload project to the same AST shape). Slice 7 added `FnDecl`, `ParamList`, `Param`, `ReturnType`, `EffectClause`, `Block`; the `Block` body is brace-balanced in slice 7 and filled in by the expression slice. Slice 8 added `TraitDecl` and `TraitMethod`; trait methods reuse `ParamList` / `Param` / `ReturnType` / `EffectClause` verbatim (a trait method is a `FnDecl` minus the `Block`). Slice 9 added `ImplDecl` (unified `<T>` form, todo #4 locked 2026-05-21); impl-body methods are full `FnDecl` nodes — the resolver distinguishes impl methods from free functions by walking up to the enclosing node. Future slices add `EffectDecl`, `ActorDecl`, `MatchExpr`, `MatchArm`, `Pattern`, `ListPattern`, `RecordPattern`, `Expr`, `BinaryExpr`, `LambdaExpr`, `TurbofishArgs`, `LetStmt`, ...

The full enum is built incrementally as productions land.

### Trivia handling

Trivia tokens (`Whitespace`, `Newline`, `LineComment`, `BlockComment`, `DocComment`) live as siblings of grammar tokens in the CST. AST projections skip them when traversing structure; the formatter and editor read them when rendering or refactoring.

`DocComment` trivia attached above a declaration are gathered into a virtual `Docstring` CST node, then parsed via a small XML sub-parser into structured `<summary>`, `<param>`, `<returns>`, `<raises>` children. Mandatory-tag enforcement (project-cklang memory, 2026-05-21 lock) is the resolver's or type-checker's job, not the parser's.

## AST projection

The AST is a set of zero-cost typed wrappers around CST nodes. Pattern:

```rust
pub struct FnDecl(SyntaxNode);
impl FnDecl {
    pub fn name(&self)         -> Option<Ident>;        // None if parser emitted Error in this slot
    pub fn params(&self)       -> impl Iterator<Item = Param>;
    pub fn return_type(&self)  -> Option<TypeExpr>;
    pub fn body(&self)         -> Option<Block>;
}
```

Every accessor returns `Option` (or an empty iterator) when the parser emitted an `Error` node. The AST never panics on malformed input; downstream stages produce diagnostics around missing pieces and continue.

## Lookahead

Most productions decide on the current token. A few need one extra peek:

| Situation | Why |
|---|---|
| `::` after an identifier | Distinguishes a path from a bare identifier in pattern / expression context. |
| `::<` (turbofish) | Distinguishes generic args from comparison `<` in value position ([../syntax.md#disambiguating--from-comparison](../syntax.md#disambiguating--from-comparison)). |
| `..` in list / record patterns | Spread sigil; distinguishes `[x, ..xs]` from a syntax error after `,`. |
| `->` after a `)` | Function-return arrow vs. end of expression. |
| `=>` after a `)` | Lambda body vs. parenthesized expression / function call. |
| `is not` | Two-word keyword; lookahead confirms `not` follows `is`. |

Two-token lookahead is the upper bound. The parser never peeks further.

## Expression parsing

Operator precedence is handled by a small Pratt parser (top-down precedence climbing). Standard arithmetic and comparison precedences (`* /` > `+ -` > `< <= > >= == !=`) are locked by mathematical convention.

The boolean-keyword algebra (`and`, `or`, `not`, `is`, `is not`) relative to arithmetic and to itself is **not yet enumerated** in syntax.md. Until it is, the parser requires explicit parentheses for any mix of boolean-keyword operators with arithmetic/comparison, and emits a helpful "parentheses required, precedence not yet decided" diagnostic suggesting where to add them. When the design lands, the diagnostic goes away and the Pratt table extends.

This is the parser making an implementation choice (require parens) that defers a design question (what the precedence is) without locking either direction.

## Declaration parsing

Top-level declarations in a `.ck` file:

| Declaration | Grammar source | Status |
|---|---|---|
| `mod Name` header | [../modules.md](../modules.md) | locked; first non-trivia token of every file |
| `record` | [../records.md](../records.md) | locked |
| `data` (sum types) | [../types.md](../types.md) | locked; bare / positional / named-field variants — slice 6 |
| `fn` | [../syntax.md#function-declaration-rules](../syntax.md#function-declaration-rules) | locked (no optional params; no overloads outside effects); signature + brace-balanced `Block` body — slice 7. `where` clauses defer to the constraint slice |
| `const` | [../modules.md](../modules.md) | locked |
| `effect` | [../effects.md](../effects.md) | locked (overloads allowed inside) |
| `actor` | [../actors.md](../actors.md) | actor-keyword-vs-task-keyword shape blocked on todo #1 |
| `trait` | [../traits.md](../traits.md) | locked — ordinary generic params, no privileged `Self` (todo #5 locked 2026-05-21); slice 8 |
| `impl` | [../traits.md](../traits.md) | locked — single `<T>` form (todo #4 locked 2026-05-21); slice 9 |
| `mod X provides Effect` | [../effects.md](../effects.md) | locked |
| `test fn` | [../effects.md](../effects.md) | locked |

Blocked rows above ship as placeholder parsers that recognize the leading keyword, consume to the end of the construct via brace-balance, and emit a "blocked-pending-design" diagnostic. Downstream stages skip the placeholder. When design lands, the placeholder is replaced and the surrounding parser is untouched.

## Pattern parsing

Patterns appear in `match` arms, `let`-bindings, function parameters, and `catch` binders. All productions below are locked:

- Literal patterns (`42`, `"foo"`, `'x'`, `true`).
- Identifier patterns (`x`).
- Wildcard `_` per [../syntax.md#the-wildcard-_](../syntax.md#the-wildcard-_).
- List patterns (`[]`, `[x]`, `[x, ..xs]`, `[..xs, y]`, `[x, ..mid, y]`) per [../syntax.md#list-patterns](../syntax.md#list-patterns).
- Record patterns (`Point { x, y }`, `User { name, .. }`) per [../records.md](../records.md).
- Sum-variant patterns (`Some(x)`, `None`, `FileErr::NotFound`).
- Type-asserting patterns (`s: String`) per project-cklang memory.
- `when` guard suffix per [../syntax.md#pattern-guards-with-when](../syntax.md#pattern-guards-with-when).

## Statements and blocks

`Block` is `{ Stmt* Expr? }`. The optional trailing expression is the implicit return per project-cklang memory. Statements:

- `let` binding (with optional type annotation).
- Expression statement (`expr ;`).
- `defer` block.
- `return` expression.
- `assert(...)` — `assert` is a keyword, not a function call ([../assert.md](../assert.md)). It can introduce flow-sensitive type narrowing recognized later by the type checker.

## Error recovery

Goal: produce a CST that covers the full input even on malformed source, so downstream stages see every problem.

### Strategy

- **Token-level synchronization.** Each top-level rule has a synchronization set — tokens that "look like the start of the next declaration." On mid-rule failure, the parser emits an `Error` node containing what it consumed, then advances to the nearest synchronization token before continuing.
- **Brace / bracket balance.** Open delimiters push a stack frame; close delimiters pop. An unmatched close emits an `Error` and is skipped; an unmatched open at EOF closes virtually with an `unterminated` diagnostic.
- **Missing required tokens.** If a production expects `:` (e.g. between a record field name and type) and finds something else, it emits a zero-width `Error` token in that slot and continues. The diagnostic points at the expected position.
- **Cascading error suppression.** Subsequent errors derived from the same recovered state are suppressed by default; only the first per region surfaces, with verbose mode available to see all of them.

### Synchronization sets

- **Top-level**: any of `mod`, `fn`, `record`, `data`, `effect`, `actor`, `trait`, `impl`, `const`, `test`. A parser lost at top level resumes at the next of these.
- **Block-internal**: `}`, `;`, statement keywords (`let`, `defer`, `return`, `assert`).
- **Expression-internal**: `,`, `;`, closing delimiter at the current nesting level.

Exact sync sets are filled in alongside each production's implementation.

## What's blocked

| Production | Blocked by |
|---|---|
| HTTP route literals (if language-level) | todo #8 |
| `actor` declaration shape (`task` keyword vs slot-driven) | todo #1 |
| Full operator-precedence table for boolean-keyword algebra | syntax.md revision |

The first two are gated on todo items; the last is gated on a precedence enumeration in `syntax.md`. None of them prevent the rest of the parser from being built — placeholder productions cover them until design lands.

## Diagnostic codes

Parser-emitted diagnostics continue the lexer's stable `E000X` registry from [02-lexer.md#diagnostic-codes](02-lexer.md#diagnostic-codes). Slice 3 introduces the first two parser codes; slice 5 adds the top-level item loop, `RecordDecl`, and a minimal `TypeExpr` production along with their diagnostics; slice 6 adds `DataDecl` and the three variant shapes; slice 7 adds `FnDecl` (signature + brace-balanced `Block` placeholder body) and its eight diagnostics; slice 8 adds `TraitDecl` / `TraitMethod` and their five diagnostics (E0037..E0041); slice 9 adds `ImplDecl` and its five diagnostics (E0042..E0046).

| Code  | Meaning                                                            | Where emitted                                                                          |
|-------|--------------------------------------------------------------------|----------------------------------------------------------------------------------------|
| E0009 | file must start with `mod <Name>` header                           | first non-trivia token of `SourceFile` is not `Mod`, or file has no non-trivia tokens  |
| E0010 | expected module name (identifier) after `mod`                      | `parse_module_header` after consuming `Mod`                                            |
| E0012 | declaration form not yet parsed in this slice                      | top-level loop sees a locked-but-unimplemented decl keyword (`fn`, `data`, `const`, …) |
| E0013 | unexpected token at top level (expected a declaration keyword)     | top-level loop sees a token that is neither a decl keyword nor `Eof`                   |
| E0014 | expected record name (identifier) after `record`                   | `parse_record_decl` after consuming `Record` if the next non-trivia token is not Ident |
| E0015 | expected `{` after record header                                   | `parse_record_decl` if the body `{` is missing                                         |
| E0016 | expected `}` to close record body                                  | `parse_record_body` hits Eof before the closing `}`                                    |
| E0017 | expected field name (identifier) or `}`                            | `parse_record_body` sees a non-Ident, non-`}` token mid-body                           |
| E0018 | expected `:` after record field name                               | `parse_record_field` after consuming the field name                                    |
| E0019 | expected type                                                      | `parse_type_expr` / `parse_type_path` cannot find an Ident at a type position          |
| E0020 | expected `>` to close generic list                                 | `parse_generic_params` / `parse_generic_args` hit Eof or non-`,`/`>` after an element  |
| E0021 | expected identifier in traits clause                               | `parse_traits_clause` cannot find an Ident at a clause-member position                 |
| E0022 | expected generic parameter name (identifier)                       | `parse_generic_params` cannot find an Ident at a binder position                       |
| E0023 | expected data name (identifier) after `data`                       | `parse_data_decl` after consuming `Data` if the next non-trivia token is not Ident     |
| E0024 | expected `{` after data header                                     | `parse_data_decl` if the body `{` is missing                                           |
| E0025 | expected `}` to close data body                                    | `parse_data_body` hits Eof before the closing `}`                                      |
| E0026 | expected variant name (identifier) or `}`                          | `parse_data_body` sees a non-Ident, non-`}` token mid-body                             |
| E0027 | expected `)` to close positional variant payload                   | `parse_variant_positional` hits Eof or non-`,`/`)` after an element                    |
| E0028 | expected `}` to close named-field variant payload                  | `parse_variant_named` hits Eof before the closing `}`                                  |
| E0029 | expected function name (identifier) after `fn`                     | `parse_fn_decl` after consuming `Fn` if the next non-trivia token is not Ident         |
| E0030 | expected `(` to open parameter list                                | `parse_fn_decl` if the param list `(` is missing                                       |
| E0031 | expected parameter name (identifier) or `)`                        | `parse_param_list` sees a non-Ident, non-`)` token mid-list                            |
| E0032 | expected `:` after parameter name                                  | `parse_param` after consuming the param name                                           |
| E0033 | expected `)` to close parameter list                               | `parse_param_list` hits Eof before the closing `)`                                     |
| E0034 | expected effect name (identifier) after `effect`                   | `parse_effect_clause` cannot find an Ident at a clause-member position                 |
| E0035 | expected `{` to open function body                                 | `parse_fn_decl` if the body `{` is missing                                             |
| E0036 | expected `}` to close function body                                | `parse_block` hits Eof before brace-depth returns to zero                              |
| E0037 | expected trait name (identifier) after `trait`                     | `parse_trait_decl` after consuming `Trait` if the next non-trivia token is not Ident   |
| E0038 | expected `{` after trait header                                    | `parse_trait_decl` if the body `{` is missing                                          |
| E0039 | expected `}` to close trait body                                   | `parse_trait_body` hits Eof before the closing `}`                                     |
| E0040 | expected `fn` to start a trait method, or `}`                      | `parse_trait_body` sees a non-`fn`, non-`}` token mid-body                             |
| E0041 | expected trait method name (identifier) after `fn`                 | `parse_trait_method` after consuming `Fn` if the next non-trivia token is not Ident    |
| E0042 | expected trait name (identifier) after `impl`                      | `parse_impl_decl` after consuming `Impl` if the next non-trivia token is not Ident     |
| E0043 | expected `<...>` type arguments after impl trait name              | `parse_impl_decl` if the `<TypeArgs>` clause is missing (every impl requires one)      |
| E0044 | expected `{` after impl header                                     | `parse_impl_decl` if the body `{` is missing                                           |
| E0045 | expected `}` to close impl body                                    | `parse_impl_body` hits Eof before the closing `}`                                      |
| E0046 | expected `fn` to start an impl method, or `}`                      | `parse_impl_body` sees a non-`fn`, non-`}` token mid-body                              |

## Open questions

- Newline sensitivity — does any production care about a newline? Probably no (`;` + braces handle structure), but the lexer keeps `Newline` separate so the parser can change its mind cheaply.
- Whether `Docstring` is its own CST node or a synthetic grouping over `DocComment` trivia. Build decision; defer.
- E0010 span anchoring — slice 3 reports E0010 at the *next non-trivia token's start* (often EOF). Pointing at the position *immediately after* the `Mod` token (before trivia) might be more useful UX. Revisit when more "expected X" diagnostics land and the right convention emerges.
- Per-fixture stage limiting (`# stages: lex` / `# stages: parse`) for `tests/lex/` fixtures that don't want parser noise. Defer until the noise becomes a maintenance burden.
