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
- **Node kinds** — one per grammar production. Slice 3 shipped `SourceFile` and `ModuleHeader`. Slice 5 added `RecordDecl`, `RecordField`, `GenericParams`, `GenericArgs`, `ComposesClause`, `TypeExpr`, `TypePath`. Slice 6 added `DataDecl`, `DataVariant`, `VariantPositional`, `VariantNamed` (named-variant fields reuse `RecordField` so a record body and a named-variant payload project to the same AST shape). Slice 7 added `FnDecl`, `ParamList`, `Param`, `ReturnType`, `EffectClause`, `Block`; the `Block` body is brace-balanced in slice 7 and filled in by the block slice (slice 11). Slice 8 added `TraitDecl` and `TraitMethod`; trait methods reuse `ParamList` / `Param` / `ReturnType` / `EffectClause` verbatim (a trait method is a `FnDecl` minus the `Block`). Slice 9 added `ImplDecl` (unified `<T>` form, todo #4 locked 2026-05-21); impl-body methods are full `FnDecl` nodes — the resolver distinguishes impl methods from free functions by walking up to the enclosing node. Slice 10 added the Pratt expression core: `Literal`, `PathExpr`, `ParenExpr`, `CallExpr`, `ArgList`, `MemberExpr`, `UnaryExpr`, `BinaryExpr`. Slice 11 wired the expression parser into `Block` (one trailing-expression slot per the cascade — statements arrive in slice 12) and added `Block` as a primary so `{ { 1 } }` and other block-as-expression forms parse without a separate node kind. Slice 12 added `LetStmt` and `ExprStmt` and filled the `Stmt*` slot in `Block`; the binding slot is a bare `Ident` until patterns land in slice 13. Slice 16 added `ForStmt`, closing the parser cascade locked 2026-05-21. Slice 17 added `LambdaExpr`, `LambdaParamList`, `LambdaParam` and wired the lambda in as a `parse_primary` branch on `(` with a paren-balanced disambiguator (see [Slice 17](#slice-17-lambda)). Future slices add `EffectDecl`, `ActorDecl`, `IfExpr`, `WhileStmt`, `TurbofishArgs`, ...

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
| `::<` (turbofish) | Distinguishes generic args from comparison `<` in value position ([../syntax.md#disambiguating--from-comparison--and-the-universal-turbofish](../syntax.md#disambiguating--from-comparison--and-the-universal-turbofish)). |
| `..` in list / record patterns | Spread sigil; distinguishes `[x, ..xs]` from a syntax error after `,`. |
| `->` after a `)` | Function-return arrow vs. end of expression. |
| `=>` after a `)` | Lambda body vs. parenthesized expression / function call. |
| `is not` | Two-word keyword; lookahead confirms `not` follows `is`. |

Two-token lookahead is the upper bound. The parser never peeks further.

## Expression parsing

Operator precedence is handled by a small Pratt parser (top-down precedence climbing). Slice 10 locks the value-expression core needed to make function bodies parseable; slice 11 wires that core into `Block` bodies and adds `Block` as a primary expression; slice 14 adds `match` as a primary expression; slice 17 adds lambdas; slice 18 adds list literals; slice 19 adds record literals as a conditional `{` postfix; slice 20 adds indexing as a `[` postfix alongside `.` and `(...)`; slice 21 adds `if` / `else` as a value-producing primary; slice 22 adds `while` as a primary (returns `Unit`); slice 23 adds range expressions (`..` exclusive, `..=` inclusive) as infix at the post-arithmetic tier; slice 24 lifts the slice-10 turbofish guard on `PathExpr` (see [Path expressions vs turbofish](#path-expressions-vs-turbofish)).

### Slice 10: locked surface

Productions:

- **Literal**: `IntLit`, `FloatLit`, `StringLit`, `CharLit`, `TrueKw`, `FalseKw` — each wrapped in a `Literal` node so the AST has one accessor regardless of token kind.
- **PathExpr**: `Ident (:: Ident)*` in slice 10; slice 24 extends each segment with an optional `Turbofish` tail (`:: < TypeExpr,* >`). A single-segment name and a multi-segment path share one node kind and one AST accessor (`segments()`); the type-argument list lives under a dedicated `Turbofish` child node so the head-ident accessor remains unchanged.
- **ParenExpr**: `( Expr )`.
- **CallExpr**: `Callee ArgList` where `ArgList = ( Expr (, Expr)* ,? )`. The argument list is wrapped in its own `ArgList` node so the AST's `args()` accessor has one span to point at.
- **MemberExpr**: `Receiver . Ident`. Field access in value position; the four-symbol rule (`.` is value access; `::` is path-into-types) is enforced at the lex/parse boundary by `.` taking only an Ident on the right.
- **UnaryExpr**: prefix `-` (numeric negation, right-binding-power 60) and prefix `not` (type-algebra logical negation, right-binding-power 7 — see the [boolean-keyword algebra](#boolean-keyword-algebra-value-position-precedence-locked-2026-06-03)). No unary `+`.
- **BinaryExpr**: see precedence table.

Deferred to later slices: the boolean-keyword algebra. (`for`/`match` landed in slices 14/16; lambdas in slice 17; list literals in slice 18; record literals in slice 19; indexing in slice 20; `if`/`else` in slice 21; `while` in slice 22; range in slice 23; turbofish in slice 24.)

### Slice 11: blocks

Slice 11 lands real `Block` structure and wires the slice-10 expression parser into both fn bodies and the primary expression slot:

```text
Block   ::= { Expr? }            -- empty or one trailing expression
Primary ::= ... | Block          -- block-as-expression
```

The grammar stops at "one trailing expression" in slice 11; statements arrive in slice 12. The same `parse_block` production serves the `fn` body, the impl-method body, and the block-as-primary case; one CST shape covers all three, mirroring the four-symbol uniformity from [../syntax.md](../syntax.md).

### Slice 12: statements

Slice 12 fills the `Stmt*` slot inside `Block`, giving the grammar locked in [../syntax.md#statements](../syntax.md#statements):

```text
Block    ::= { Stmt* Expr? }
Stmt     ::= LetStmt | ExprStmt
LetStmt  ::= let Ident (: TypeExpr)? = Expr ;
ExprStmt ::= Expr ;
```

The `let` keyword and the new `LetStmt` / `ExprStmt` node kinds are the only additions to `SyntaxKind`; the existing `parse_expr`, `parse_type_expr`, and `expect` helpers do all the heavy lifting. The binding slot is a bare `Ident` in slice 12 (patterns arrive in slice 13 per the cascade); the trailing `;` is mandatory.

The block loop dispatches on the cursor:

1. `}` or EOF — finish (the EOF branch emits one E0036).
2. `let` — call `parse_let_stmt`; continue.
3. anything else — take a checkpoint, run `parse_expr`, then look at the post-expression token:
   - `;` follows → wrap the prior expression in `ExprStmt` (via `start_node_at(cp, …)`) and continue.
   - `}` follows → leave the expression bare under `Block`; this is the trailing-expression slot. Exit.
   - EOF / trailing junk → existing slice-11 recovery (E0036 + Error region).

The checkpoint mechanism is what keeps slice 12 cheap: a trailing expression's CST shape is byte-identical to slice 11 (`Literal`, `PathExpr`, … as direct children of `Block`); only the statement branch wraps the prior expression in an extra node. The post-expression token is the sole disambiguator — no lookahead, no backtracking.

Recovery in `parse_let_stmt` is per-slot via `expect`:

- **Missing binding name** (`let = 1;`) — E0053 at the cursor (zero-width Error in the name slot); the rest of the `let` keeps parsing.
- **Missing `=`** (`let x 1;`) — E0054 at the cursor; `parse_expr` then runs on `1` and the `;` consumes cleanly.
- **Missing RHS** (`let x = ;`) — E0048 from `parse_primary`; the `;` consumes cleanly; E0055 is **not** raised because the missing expression's failure is already named.
- **Missing `;`** (`let x = 1\n  x`) — E0055 at the next non-trivia token; the block's loop re-enters, parses `x` as the trailing expression, closes the block. One diagnostic per mistake.

`parse_let_stmt` always consumes the leading `let` token, so the block loop is guaranteed to make progress even on a malformed binding. The slice-10/11 cascading-suppression invariant ("when the inner production made no progress, suppress the outer 'expected closer' diagnostic") is preserved unchanged.

### Slice 14: match

Slice 14 lands `MatchExpr`, `MatchArm`, and the `when` guard. `match` is wired in as a Pratt primary so it composes with the slice-10 binary / postfix operators — `match x {} + 1` parses as `BinaryExpr(MatchExpr, +, Literal)` for free, mirroring how `Block` became a primary in slice 11.

```text
MatchExpr ::= match Expr { MatchArm* }
MatchArm  ::= Pattern WhenGuard? -> Expr ,?
WhenGuard ::= when Expr
```

The grammar is small because slice 14 reuses every existing production:

- **Scrutinee** — `parse_expr(0)`. `{` is not in the slice-10 postfix / infix tables, so the scrutinee parse stops cleanly at the body brace without lookahead. The slice-11 block-as-primary form (`{ x }`) still works as a scrutinee — it gets consumed as a primary, and the body brace that follows is then a separate token.
- **Arm body** — `parse_expr(0)`. Termination is the same Pratt rule: the body ends at the first non-infix token after its trailing primary. `,`, `}`, and any pattern-start token (the next arm's `Ident` / literal / `[` / `_`) are not infix operators, so a comma-less arm list and a trailing-comma arm list parse identically. One mechanism handles both styles.
- **Pattern** — `parse_pattern` from slice 13. The slice-13 greedy `: TypeExpr` suffix folds before the arm's `->` is reached, so `s: String -> ...` parses as `MatchArm(TypeAssertPattern(IdentPattern(s), TypeExpr(String)), ->, Expr)` for free.
- **Guard** — `parse_expr(0)` inside a `WhenGuard` wrapper. `->` is not an infix operator (and `Arrow` is its own token), so the guard parse stops cleanly at the arm's `->` without lookahead. Effect enforcement on the guard ("predicates must be observation-free") is a resolver / type-checker concern; the parser only captures the syntactic shape.

Recovery is per-slot via the existing `expect` / cursor-span machinery:

- **Missing `{` after the scrutinee** — E0061 at the cursor; the `MatchExpr` closes without a body. Surrounding block recovery handles trailing junk via the slice-11 brace-balance scan.
- **Missing `}` to close the body, or trailing-junk inside the body** — E0062 at the offending position; the offending token is wrapped in an `Error` node and the loop continues so multi-error recovery works.
- **Missing `->` between pattern (+ optional guard) and arm body** — E0063 via `expect`; the body expression still parses so downstream stages see a well-shaped arm.
- **Missing expression after `when` or `->`** — the generic E0048 from `parse_primary`; no slot-specific code, mirroring slice 12 / 13's treatment of missing-RHS slots.

The `when` guard suffix listed in the [pattern-parsing section](#pattern-parsing) lands here, not in slice 13: slice 13 had no caller for a guard (let-bindings cannot carry one), so the production was deferred one slice to keep the grammar closed at every cascade step.

### Pratt precedence table

Tighter binding at the top. Binding-power pairs are `(left, right)`; left-associative ops use `(n, n+1)`; right-associative use `(n+1, n)`; postfix and prefix use a single value. Numbers are arbitrary but stable — only the order and the asymmetry matter.

| Level       | Operators            | Associativity | Binding power      |
|-------------|----------------------|---------------|--------------------|
| postfix     | `.` (member), `(` (call), `{` (record literal, conditional), `[` (index) | n/a       | left = 70          |
| prefix      | `-` (numeric negation) | right       | right = 60         |
| mul / div / mod | `*` `/` `%`      | left          | (50, 51)           |
| add / sub   | `+` `-`              | left          | (40, 41)           |
| range       | `..` `..=`           | left          | (35, 36)           |
| comparison  | `<` `<=` `>` `>=`    | left          | (30, 31)           |
| equality    | `==` `!=`            | left          | (20, 21)           |
| `with`      | `with` (override / projection) | left | (10, 11)           |
| type-test   | `is` `is not`        | non-assoc     | left = 8           |
| logical not | `not` (prefix)       | right         | right = 7          |
| logical and | `and`                | left          | (6, 7)             |
| logical or  | `or`                 | left          | (4, 5)             |

`%` is included at multiplicative level by standard convention. Comparison and equality are left-associative in v0; chained-comparison detection (`a < b < c`) is a semantic concern for the type/flow stage, not the parser. The range tier sits between add/sub and comparison so `a + 1 .. b * 2` reads as `(a + 1) .. (b * 2)` (range looser than arithmetic) and `a..b < c..d` reads as `(a..b) < (c..d)` (range tighter than comparison); chained-range detection (`a..b..c`) is the same kind of semantic concern as chained comparison — locked 2026-05-22.

### Boolean-keyword algebra: value-position precedence (locked 2026-06-03)

`and`, `or`, `not`, `is`, `is not` are the **type-algebra** operators ([../syntax.md#boolean-operators-type-algebra-vs-value-algebra](../syntax.md#boolean-operators-type-algebra-vs-value-algebra)). In value position they produce a `Bool` and occupy the loosest tier of the Pratt table above (looser than `with`), with the precedence locked in [../syntax.md#value-position-precedence-locked-2026-06-03](../syntax.md#value-position-precedence-locked-2026-06-03). E0047 is **retired** — the parser commits to these productions:

- **`is` / `is not`** wraps `(LHS, is, [not,] TypeExpr)` in a [`TypeTestExpr`](#expression-parsing) node at left-binding-power 8. The left operand is whatever the Pratt loop already folded; the right operand is **one** type parsed by `parse_type_expr_single` (no `or`-union fold — a top-level `or` after the type is the value-position logical `or`, not a union continuation). The optional `not` immediately after `is` is consumed into the same node (the lexer keeps `is`/`not` as two tokens).
- **`and` / `or`** are ordinary left-associative infix `BinaryExpr`s at `(6, 7)` / `(4, 5)`, reusing the slice-10 binary mechanics and the `bin_op_of_token` map (HIR `BinOp::And` / `BinOp::Or`).
- **`not`** is a prefix `UnaryExpr` at right-binding-power 7 (HIR `UnOp::Not`), parsed in `parse_primary` exactly like prefix `-`, recursing `parse_expr(7)` so it binds tighter than `and`/`or` and looser than `is`.

The value-algebra logical operators `&&` / `||` are not yet in the grammar at all (no token, no production) and land with their own precedence later; this slice settles only the type-algebra spelling, which is what the [TY7 narrowing recognizer](type-system/TY7-exhaustive-match-and-narrowing.md) consumes from `Assert::guard`.

### Path expressions vs turbofish

A `PathExpr` consumes `Segment (:: Segment)*`, where each segment is `Ident Turbofish?` and `Turbofish` is `:: < TypeExpr (, TypeExpr)* ,? >`. Slice 24 lifted the slice-10 deferral: on `::<` the parser wraps the type-argument list in a `Turbofish` node (containing the leading `Colon2` token plus an inner `GenericArgs` node — the same node kind used for type-position `< TypeExpr,* >`, so the type-argument shape lives in one production) and continues. The lookahead is one non-trivia token (`nth(1) == LAngle` after `Colon2`); a second turbofish without an intervening Ident breaks the path loop and lets outer recovery handle the stray `::<`.

The disambiguation contract from [../syntax.md#disambiguating--from-comparison--and-the-universal-turbofish](../syntax.md#disambiguating--from-comparison--and-the-universal-turbofish) ("if `::` is absent, `<` is comparison") is preserved at the parser layer: type-position `parse_type_path` consumes only `Ident (:: Ident)*` and never enters the turbofish branch, so a `List<T>` reference in a type slot remains unambiguous with no new mechanism.

Pattern-position parity (`ConsPattern` head) lands in the same slice — see the slice-13 pattern note below for the lookahead that was lifted in lockstep. Diagnostics reuse the slice-5 codes from `parse_generic_args` (E0019 for a missing type, E0020 for a missing `>`) so the slice introduces no new E-codes.

### Test entry point

Slice 10 shipped `Parser::parse_expression_top` (called by `tests/expr.rs`) that wraps a single expression in a `SourceFile` root for unit-testing. Slice 11 wired the expression parser into `parse_block`, so the test seam now duplicates the production path for the common case; the seam is kept (under `#[cfg(test)]`) so unit tests can still assert expression structure without threading expressions through a real declaration.

## Declaration parsing

Top-level declarations in a `.ck` file:

| Declaration | Grammar source | Status |
|---|---|---|
| `mod Name` header | [../modules.md](../modules.md) | locked; first non-trivia token of every file |
| `record` | [../records.md](../records.md) | locked |
| `data` (sum types) | [../types.md](../types.md) | locked; bare / positional / named-field variants, optional `composes` clause — slice 6 |
| `fn` | [../syntax.md#function-declaration-rules](../syntax.md#function-declaration-rules) | locked (no optional params; no overloads outside effects); signature + brace-balanced `Block` body — slice 7. `where` clauses defer to the constraint slice |
| `const` | [../modules.md](../modules.md) | locked; `const Name : TypeExpr = Expr ;` — slice 25 |
| `effect` | [../effects.md](../effects.md) | locked (overloads allowed inside); operation signatures — slice 26; bundled `test { }` mock block — slice 27 |
| `actor` | [../actors.md](../actors.md) | locked; `const` / `spawn` / `receive` / `state` / `despawn` / `test` / `http` / `fn` slots (no `uses`) — slice 29 |
| `trait` | [../traits.md](../traits.md) | locked — ordinary generic params, no privileged `Self` (todo #5 locked 2026-05-21); slice 8 |
| `impl` | [../traits.md](../traits.md) | locked — single `<T>` form (todo #4 locked 2026-05-21); slice 9 |
| `mod X provides Effect` | [../modules.md](../modules.md) · [../effects.md](../effects.md) | locked; **header clause** (not a nested block) — slice 28 |
| `test fn` | [../effects.md](../effects.md) | locked; `test` + reused `FnDecl` — slice 27 |

Every declaration form above now has a real production; no row is blocked. Earlier slices shipped not-yet-designed keywords as placeholder parsers (recognize the leading keyword, brace-balance to the construct's end, emit E0012). Slice 29 retired the last placeholder (`actor`), so the placeholder parser and E0012 were removed — the mechanism is documented here only as the recovery pattern a future blocked declaration would reuse.

**`data` is surface sugar; the parser does not desugar it.** `data` is semantically sugar over records + an `or`-union — each variant is a record, the group name is the union of them ([../types.md](../types.md#data-is-sugar-over-records--or-unions)). The parser keeps the `data … { … }` form verbatim (one `DataDecl` node, variants as children); the expansion to per-variant records + a union is a **lowering** step (CST → AST → HIR), not a parse-time rewrite. So this table — and the grammar — are unchanged by the desugaring; only the downstream HIR reflects it.

**`data` carries an optional `composes` clause, like a record.** `data TaskErr composes Error { … }` is the canonical error shape ([../errors.md](../errors.md), [../types.md](../types.md)), and `composes Equals` / `composes Show` apply equally. The clause sits after the optional generic-param binder (same slot order as `record`) and reuses the record-side `ComposesClause` production verbatim — `parse_data_decl` calls the same `parse_composes_clause`, with no data-specific code or diagnostic. Per [../types.md](../types.md), the clause is **carried onto each variant record during lowering** (so `composes Error` contributes the [error header](../errors.md#every-error-value-carries-a-hint-a-site-a-stacktrace-and-a-cause) to every variant); that distribution is a lowering concern, consistent with `data`-is-sugar leaving the surface form intact. The grammar is `data Name <Generics>? <Composes>? { Variant,* }`.

### Slice 25: `const` declarations

```text
ConstDecl ::= const Ident : TypeExpr = Expr ;
```

A module-level `const` is a binding: a name, a **mandatory** type annotation, a value expression, and a `;` terminator. The annotation is mandatory for the same reason function parameters are (no inference at module boundaries — see [../syntax.md#function-declaration-rules](../syntax.md#function-declaration-rules)). The value slot is `parse_expr(0)` (the slice-10 Pratt parser), so `const MAX: Int = 4 * 1024 + len(xs);` parses with no const-specific expression grammar. The terminator reuses the statement-`;` convention — a binding ends in `;` whether it is a block-level `let` or a top-level `const` — but with its own code (E0086, not the statement E0055) because the grammatical slot differs. A missing value reuses the slice-10 E0048 from `parse_primary`. Lives in `const_decl.rs`.

### Slice 26: `effect` declarations

```text
EffectDecl ::= effect Ident GenericParams? { EffectOp* }
EffectOp   ::= fn Ident GenericParams? ParamList ReturnType? EffectClause?
```

An effect declaration is a curated bundle of operation *signatures*. Each `EffectOp` is structurally a [`FnDecl`](#declaration-parsing) minus the body — the same shape as a `TraitMethod` — so the param-list / return-type / effect-clause helpers from `fn_decl.rs` are reused verbatim (E0030..E0034 keep their meaning). The operation gets its own node kind (`EffectOp`, not `TraitMethod`) so the AST projection's `operations()` accessor stays separate from a trait's `methods()` and the grammatical context stays greppable. The effect *name* can carry generic params (`effect Alloc<Ctx> { ... }` — the marker-effect shape), and an empty body (`{}`) is well-formed: a marker effect has no operations.

Two scope boundaries are deliberate:

- **The bundled `test { }` mock block was deferred to slice 27.** Slice 26 recovered over a `test` block the way `trait_decl.rs` recovers over a stray method body (a brace-balanced `Error` node) so the body loop never mistook the inner `}` for its own close. Slice 27 replaced that recovery branch with a real `test`-block production: `parse_effect_body` now dispatches `test` to `parse_test_block` (see [Slice 27](#slice-27-test-declarations-and-mock-blocks)). The E0090 message broadened from "expected `fn` to start an effect operation, or `}`" to "expected `fn`, `test`, or `}` in effect body" — the slot's accepted set widened, the same kind of refinement E0036 (slice 11) and E0053 (slice 13) took when their grammar grew.
- **Op-name overloads are accepted without comment.** Effect declarations are the [one place overloads are allowed](../effects.md#overloads--the-only-place-they-are-allowed); the parser accepts repeated op names and leaves the rule (and the mandatory-`test`-block rule, and project-global name uniqueness) to a later semantic pass.

The effect-declaration name code (E0087) is distinct from the effect-*clause* name code (E0034): declaring an effect and referencing one in a function's effect row are different grammatical slots. Lives in `effect_decl.rs`.

### Slice 27: test declarations and mock blocks

Slice 27 lands the `test` keyword's two grammatical roles — a top-level `test fn` declaration and the bundled `test { }` mock block inside an effect body — closing the deferral slice 26 left open. Lives in `test_decl.rs`.

```text
TestDecl   ::= test FnDecl                       -- top-level test function
TestBlock  ::= test { TestMember* }              -- mock block in an effect body
TestMember ::= StateBlock | FnDecl | SeedFn
StateBlock ::= state { StateField* }
StateField ::= Ident : TypeExpr = Expr
SeedFn     ::= seed FnDecl                        -- `seed` is a contextual ident
```

The production is small because it reuses `parse_fn_decl` three times. A test function is "the same `fn` as any other, prefixed by `test`" ([../effects.md#writing-tests](../effects.md#writing-tests)), so `TestDecl` wraps the `test` keyword plus a nested `FnDecl` and the AST projection reads the inner-node accessors. A test-block operation body is a bare `FnDecl` — unlike an `EffectOp` signature, a test-block `fn` *has* a body. A `SeedFn` is the `seed` identifier plus a `FnDecl`.

Three decisions are locked here:

- **`seed` is a hard keyword (locked 2026-05-28; previously contextual).** The earlier "contextual identifier" rationale (2026-05-24) rested on two documented uses of `seed` as an ordinary `Ident` — a member-access path (`l.seed.clear()`) and a record field name (`TestStarted { ..., seed: u64 }`) — that have since been recognized as design drift / overloaded naming and removed: `seed fn`s are **precedence-marked auto-run setup**, never accessed by tests; and `TestStarted.seed` has been renamed to `rnd_seed` to distinguish "random seed for replay" from the `seed fn` modifier. With both legitimate identifier positions gone, `seed` is promoted to a keyword in the lexer table (pre-promotion fixtures re-bless their tokens, same pattern as `Receive` / `Despawn` / `Http`); the parser dispatches on `SyntaxKind::Seed` inside `parse_test_block_body` rather than the `Ident fn` lookahead. **CODE LANDED IN [Slice 30](#slice-30-seed-keyword-promotion)** — this paragraph documents the locked design; the lexer/parser updates are a focused follow-up slice (the `seed fn` parser tests continue to pass through the contextual-to-keyword transition because `seed` keyword and `seed`-as-ident produce the same `SyntaxKind::SeedFn` wrapping `FnDecl`).
- **A state field is a binding with a mandatory initial value.** `StateField ::= Ident : TypeExpr = Expr` mirrors `ConstDecl`: a mock's storage must be initialized for the block to be a working in-memory implementation, so the `= Expr` is grammatically required (E0100), not optional. An empty `state {}` is well-formed (the canonical marker effect is `effect Alloc<Ctx> { test { state {} } }`). The value slot is `parse_expr(0)`, so `entries: List<String> = []` and `offset: Int = 0` parse for free. Union types (`String or EmptyString`) in the field's `TypeExpr` now parse — see [Type expressions](#type-expressions) — via the shared `parse_type_expr`, so this is no different from any other type position. `_` placeholders (`List<_>`) remain deferred; that gap is general to every type position, not specific to state fields.
- **The `test { }` block is reusable by slice 29.** `docs/actors.md#test` shows the same block inside actor declarations, with the actor slots (`spawn` / `receive` / `despawn`) as additional members. Slice 27 implements the effect-context member set (`state` / `fn` / `seed fn`); slice 29 extends the `parse_test_block_body` dispatch with the actor slots when actor bodies land.

Recovery is per-slot, each leading keyword (`test`, `state`) or the `seed` identifier consumed unconditionally so the surrounding loop always makes progress:

- **Top-level `test` without `fn`** — E0092 at the cursor; the `TestDecl` closes and the top-level loop recovers on the next token. A misplaced top-level `test { }` (the block belongs in an effect, not at file scope) emits E0092 then the generic top-level E0013 over the brace-balanced block.
- **Test block** — missing `{` → E0093; unterminated body (EOF) → E0094; a stray non-member token → E0095 (wrapped in an `Error` node, loop continues for multi-error recovery).
- **State block** — missing `{` → E0096; unterminated body → E0097; a stray non-field token → E0098.
- **State field** — missing `:` → E0099; missing `=` → E0100; a missing type after `:` reuses the slice-5 E0019, and a missing value after `=` reuses the slice-10 E0048.

### Slice 28: provider module header (`provides` clause)

Slice 28 lands `mod X provides Effect` — the provider-module form that binds an effect to its implementation. The decisive design call (made 2026-05-24, resolving a conflict between the docs): **`provides Effect` is a clause on the module header, not a nested declaration with its own brace-delimited body.**

```text
ModuleHeader   ::= mod Ident ProvidesClause?
ProvidesClause ::= provides TypePath GenericArgs?
```

`docs/modules.md` is the authority on module structure, and it is unambiguous on two points that force this shape:

- A provider module **needs no header file** — "the effect is the header; the provider must implement exactly its operations" ([../modules.md](../modules.md)). The *file* is the provider; its top-level `fn`s are the operation implementations. So the natural place for the `provides Effect` marker is the file's `mod` header line, exactly where the example `mod PosixFile provides File` puts it.
- v1 ships **no `mod { ... }` blocks inside files** ([../modules.md](../modules.md)). A braced top-level `mod X provides Effect { ... }` declaration would be precisely such a block — and would also force a redundant second `mod` (the file's own header plus the provider declaration). The header-clause form has neither problem.

The braced form shown in earlier drafts of `../effects.md` and `../syntax.md` was illustrative grouping, not literal grammar; those examples were corrected to the header-line form in the same change that landed this slice. The pre-existing fixture `tests/lex/program_effects.cktest` already encoded the header-line form (`mod RuntimePanic provides Panic` as the file header), and slice 28 turns its mis-parse — a stray `Error` node over `provides Panic` plus a false E0013 — into a clean `ProvidesClause`, dropping one diagnostic (a recovery-quality improvement, like slice 23's `program_match.cktest` re-bless).

Two reuse / scope decisions:

- **The effect reference reuses `impl`'s shape.** `parse_type_path` for the head plus an *optional* `parse_generic_args` mirrors `ImplDecl` — except the generic args are optional here: a standard effect (`File`, `Net`, `Log`) has none, and only the marker effect `Alloc<Ctx>` carries them (whereas every `impl` requires its `<TypeArgs>`). The path and args are direct children of `ProvidesClause`, matching the locked grammar one-for-one. That the provided effect name resolves project-globally to one `effect` declaration ([../effects.md#name-uniqueness](../effects.md#name-uniqueness)), and that the file's operations mirror that effect's signatures, are semantic checks for a later pass — the parser captures the shape and accepts a multi-segment path without comment, the same stance every other declaration production takes.
- **`mod` leaves the top-level dispatch.** Before slice 28, `mod` was a placeholder decl keyword (E0012) in the top-level item loop and a member of the `is_top_level_decl_start` sync set. Both are now removed: a `mod` token only ever opens the file header, so a second `mod` mid-file is an unexpected top-level token (E0013), not a nested module and not a resync point. The clause production lives in `lib.rs` beside `parse_module_header` (it extends the header, which is not a standalone declaration), not in its own file.

The one new diagnostic is E0101 (`expected effect name (identifier) after `provides``); a malformed generic list after the effect name reuses the slice-5 E0020, and the absence of the whole clause is not an error (it is optional — a regular module has no `provides`).

### Slice 29: actor declarations

Slice 29 lands `ActorDecl` — the actor block from [../actors.md](../actors.md) — and closes the declaration sub-cascade. It also retires the last top-level placeholder (`actor` was the final `E0012` row), so the parser now emits no `E0012`. Lives in `actor_decl.rs`.

```text
ActorDecl    ::= actor Ident { ActorMember* }
ActorMember  ::= ActorConst | SpawnSlot | ReceiveSlot
               | StateBlock | DespawnSlot | TestBlock | HttpSlot | FnDecl
ActorConst   ::= const Ident = Expr
SpawnSlot    ::= spawn   ParamList ReturnType? EffectClause? Block
DespawnSlot  ::= despawn ParamList ReturnType? EffectClause? Block
HttpSlot     ::= http    ParamList ReturnType? EffectClause? Block
ReceiveSlot  ::= receive GenericArgs ( Pattern ) Block
```

`StateBlock` / `TestBlock` are reused verbatim from slice 27; `FnDecl` (internal helpers) from slice 7. The production reuses the slice-7 `parse_param_list` / `parse_return_type` / `parse_effect_clause` / `parse_block` helpers, so `spawn` / `despawn` / `http` are one shared helper parameterised by node kind (E0030..E0034 keep their meaning, and one shared body-open code E0110 covers all four function-shaped slots).

Five decisions are locked here:

- **No `uses { Effect <- Provider }` slot (locked 2026-05-24).** The earlier draft listed `uses` as a slot binding each effect an actor uses to a provider, via a new `<-` token. That mechanism was removed before the slice closed: *per-actor* provider binding is exactly the implementation polymorphism the language discourages (the same name resolving to different implementations in different actors). The DI graph is built **callee-driven** from each slot's effect rows (the effects an actor needs are *computed*, not declared); when an effect has several implementations, *which* one is selected lives in per-environment infra-as-code config (`config.{env}.ck`, `Effect <- Provider`), never per actor (see [../effects.md](../effects.md#resolving-an-effect-to-a-provider)). With no per-actor choice to declare, there is no binding slot. Custom test mocks are a derived effect (`effect X with Log { test { ... } }`), not a provider binding. The `<-` (`LArrow`) token and the now-dead `uses` keyword were removed from the lexer (`uses` lexes as an ordinary identifier again); `<-` returns when the config-file grammar is parsed, as the per-environment tie-break — it simply does not belong in an actor body.

- **`receive` / `despawn` / `http` are hard keywords**, completing the actor-slot set that `actor` / `spawn` / `state` already opened. Contextual recognition (the slice-27 `seed` approach) is infeasible here: the parser holds no source text, and `despawn()` / `http(...)` are structurally identical at the token level (`Ident (`), so only a distinct keyword tells the parser which slot it is. `receive` forces the issue independently — its binder `(msg)` / `(_)` is an *untyped* [pattern](#pattern-parsing) (the message type is the `<T>`), unlike the typed param lists of the other slots, so the parser must know it is in a `receive` before reaching the binder. The three keywords were added to the lexer table; pre-slice-29 fixtures using them as identifiers re-bless their tokens, the same keyword-promotion the slice-16 `for`/`in` change made.

- **An actor-root `const` carries no type annotation and no `;`** — `const Ident = Expr`, distinct from the module-level [`ConstDecl`](#slice-25-const-declarations) (`const Name : TypeExpr = Expr ;`). It is inside the actor (not at a module boundary), so the type is inferred, and it is a block-style slot, so it carries no statement terminator. This keeps the module-`const` gate (mandatory annotation + `;`) intact while matching every actor example in [../actors.md](../actors.md). The special names `lifetime` / `supervise` / `path` are resolver concerns, not the parser's.

- **`receive` parses its binder as a pattern, not a param list.** `receive GenericArgs ( Pattern ) Block` — the message type is the [`GenericArgs`](#slice-10-locked-surface) (`receive<CounterMsg>`), and the binder reuses the slice-13 pattern grammar so `(msg)` (an `IdentPattern`) and `(_)` (a `WildcardPattern`) both parse. `self` / `sender` / `stop()` being in scope is a resolver concern.

- **The slice-27 `test { }` block is extended, not duplicated.** `parse_test_block_body` now also dispatches `spawn` / `receive` / `despawn` to the actor slot productions, alongside `state` / `fn` / `seed fn`, so an actor's mock mirrors its surface ([../actors.md#test](../actors.md#test)). In an *effect* test block those keywords never appear; that an actor block carries them is a semantic check, the same superset-accept stance the parser takes everywhere. E0095's message widened accordingly.

Recovery is per-slot via `expect`, each leading keyword consumed unconditionally so the body loop always makes progress: missing actor name → E0102, missing `{` after the header → E0103, unterminated body → E0104, a stray member token → E0105 (wrapped in an `Error` node, loop continues). Inside the slots: a `receive` missing its `<...>` → E0106, missing `(` → E0107, missing `)` → E0108; an actor `const` missing its name → E0109, missing `=` → E0111; a function-shaped slot (or `receive`) missing its body `{` → E0110. Missing param lists, return types, effect clauses, binder patterns, and block closers reuse the existing E0030..E0036 / E0056 codes.

### Slice 30: `seed` keyword promotion

Slice 30 promotes `seed` from a contextual identifier to a **hard keyword**, completing the test-block surface that slice 27 opened. **Status:** ✅ landed (global slice #43). Touches `ck_lex` (one keyword-table entry) and `ck_parser/src/test_decl.rs` (one dispatch change). No grammar additions — the `seed fn` production already exists; this slice tightens how its modifier is tokenized.

```text
SeedFn ::= seed FnDecl                            -- seed is a hard keyword from this slice on
```

Three decisions are locked here:

- **`seed` is promoted to a hard keyword (locked 2026-05-28).** The earlier "contextual identifier" rationale from slice 27 rested on two documented uses of `seed` as an ordinary `Ident` — a member-access path (`l.seed.clear()`) and a record field name (`TestStarted { ..., seed: u64 }`) — both of which have since been recognized as design drift and removed. `seed fn`s are **precedence-marked auto-run setup** that the test runner invokes before the test body; tests never reach into them via member access. `TestStarted.seed` was renamed to `TestStarted.rnd_seed` to distinguish "random seed for replay" from the `seed fn` modifier. With both legitimate identifier positions gone, the contextual-recognition trick has no remaining justification; promotion to keyword removes the `Ident fn` lookahead in `parse_test_block_body` and gives the parser a cleaner dispatch. See [project-seed-keyword design memory](#) (canonical), [../effects.md#mocks-as-parameters](../effects.md#mocks-as-parameters), and [02-lexer.md · keyword table](02-lexer.md#token).

- **The CST shape is unchanged.** A `seed fn` still produces a [`SyntaxKind::SeedFn`](02-lexer.md) node wrapping a `FnDecl`, exactly as in slice 27. The only difference is how the leading `seed` token is recognized: pre-slice-30 it lexed as `Ident` and the parser used an `Ident fn` lookahead inside `parse_test_block_body`; from slice 30 on, it lexes as the `Seed` keyword and the parser dispatches on `at(SyntaxKind::Seed)` directly. The `parse_seed_fn` body, the `FnDecl` it consumes, and every CST consumer downstream are untouched.

- **Pre-slice-30 fixtures using `seed` as an identifier re-bless their tokens.** Same pattern as the `Receive` / `Despawn` / `Http` promotion in slice 29 and the `For` / `In` promotion in slice 16: a fixture that wrote `seed` in any identifier position (a record field, a member-access path) now lexes that occurrence as the `Seed` keyword and likely fails to parse — and that is the intended signal, because the design drift has been removed everywhere it was legitimate. The slice's PR re-blesses any remaining occurrence (none expected after the doc sweep that landed with the design lock).

**Recovery / diagnostics.** No new codes. The pre-existing E0095 "expected a test member (`state`, `fn`, `seed fn`, `spawn`, `receive`, `despawn`) or `}`" already covers a malformed member; the `seed` keyword being recognized rather than missed only sharpens E0095's accuracy (a stray `seed` outside a test block lexes cleanly and produces an unexpected-token error wherever the parent grammar lands). The slice's gating fixture is structural: the existing slice-27 test-block tests pass without modification (the `SeedFn` shape they assert on is unchanged), and a new fixture exercises `seed` outside any test block to verify it is now a keyword and not an identifier.

## Type expressions

A type expression appears in every type position — return types, params, record / data / state fields, generic arguments, `const` annotations, and the `: TypeExpr` of a [type-assert pattern](#pattern-parsing). The grammar is:

```text
TypeExpr  ::= TypePath GenericArgs?   -- one type
UnionType ::= TypeExpr (or TypeExpr)+ -- an `or`-union
TypePath  ::= Ident (:: Ident)*
```

**`or`-unions.** `parse_type_expr` parses one `TypeExpr`, then greedily folds a trailing `or TypeExpr` chain into a `UnionType` via a checkpoint. A single type stays a **bare** `TypeExpr` (no wrapper); only a genuine union pays for the extra node — the same "wrap only when the operator is present" rule the block loop applies to `ExprStmt` and the Pratt loop to `BinaryExpr`, so the slice-5 CST shape is unchanged for the overwhelmingly common single-type case.

**Size bounds.** A bounded collection carries its maximum size as an ordinary **type-level argument** inside the generic list — `List<Int, 12>`, `Map<String, Int, 100>`, `String<256>`, `Buffer<u8, 4096>` (per [../types.md · Collections carry a maximum size](../types.md#collections-carry-a-maximum-size)). The size is the `size` [named lowercase parameter](../types.md#how-the-bound-is-enforced--named-lowercase-parameter) filled positionally, like any generic argument; `parse_generic_args` accepts an `IntLit` (and `StringLit` / `_`) as a bare type-level-value token. There is **no** separate bound syntax — the earlier `( IntLit )` suffix (`List<Int>(12)`) and its `SizeBound` node were retired 2026-05-29 in favour of this uniform form. The slot accepts a single `IntLit` only — *"the compiler accepts only literal size arguments today"*; const-parameterised sizes ([../open-questions.md](../open-questions.md)) and size arithmetic are deferred. The rule that *every collection type carries a bound* (and a non-collection cannot) is a type-system concern (`E07xx`), not the parser's.

`or` is the **only** boolean keyword that produces a type ([../syntax.md#boolean-operators-type-algebra-vs-value-algebra](../syntax.md#boolean-operators-type-algebra-vs-value-algebra): *"In type position, only `or` produces a type (a union); `and` is constraint-only"*). The fold is **greedy and lookahead-free** because in every type position a following `or` can only continue the union — a return type stops at `effect` / `{` / `where`, a param at `,` / `)`, a generic arg at `,` / `>`, a `const` / state field at `=` — none of which is `or`. There is therefore no value-vs-type `or` ambiguity to resolve in type position (the value-level `or` lives on the separate expression path, where it is the loosest-tier logical connective — see the [boolean-keyword algebra](#boolean-keyword-algebra-value-position-precedence-locked-2026-06-03)). The one interaction point is the right side of a value-position `is`: it is parsed by `parse_type_expr_single` (not `parse_type_expr`), so a trailing `or` there is the value-level connective, never a union continuation — `x is Cat or x is Dog` is two tests joined by `or`, and `x is (Cat or Dog)` is the parenthesized union form. `and` / `not` / `is` / `is not` never enter type position; constraints (`where T is not List<_>`) are a later constraint-clause concern.

A union inside a generic argument (`List<Task or TaskErr>`, `Map<String or EmptyString, Int>`) parses for free: the member fold stops at the arg-list `,` / `>`, so `parse_generic_args`' separator logic is untouched.

**No new diagnostic code.** A missing member after `or` (`-> Task or {`) reuses **E0019** ("expected type") from `parse_type_expr_single`; the leading `or` is consumed unconditionally before the member parse, so the fold loop always advances and a `UnionType` node is still produced over the good member plus an errored one (recovery, not a hang). `_` placeholders in type position (`List<_>`) remain unparsed — they are a separate, still-deferred type-expression item, independent of unions.

## Pattern parsing

Patterns appear in `match` arms, `let`-bindings, function parameters, and `catch` binders. All productions below are locked:

- Literal patterns (`42`, `"foo"`, `'x'`, `true`).
- Identifier patterns (`x`).
- Wildcard `_` per [../syntax.md#the-wildcard-_](../syntax.md#the-wildcard-_).
- List patterns (`[]`, `[x]`, `[x, ..xs]`, `[..xs, y]`, `[x, ..mid, y]`) per [../syntax.md#list-patterns](../syntax.md#list-patterns).
- Record patterns (`Point { x, y }`, `User { name, .. }`) per [../records.md](../records.md).
- Sum-variant patterns (`Some(x)`, `None`, `FileErr::NotFound`).
- Type-asserting patterns (`s: String`) per project-cklang memory.
- `when` guard suffix per [../syntax.md#pattern-guards-with-when](../syntax.md#pattern-guards-with-when) — landed with `MatchArm` in slice 14, not slice 13: the production has no caller outside match arms, so wiring it earlier would have landed unreachable code. See [Slice 14](#slice-14-match).

### Slice 13: patterns

Slice 13 ships every pattern production except the `when` guard, and folds the slice-12 `LetStmt` type-annotation slot into the new pattern grammar.

```text
Pattern        ::= LiteralPattern | WildcardPattern | ListPattern
                 | ConsPattern    | IdentPattern
                 (optionally suffixed `: TypeExpr` -> TypeAssertPattern)
ConsPattern    ::= PathExpr ( PatternArgList | FieldPatternList )?
PatternArgList ::= ( Pattern (, Pattern)* ,? )
FieldPatternList::= { FieldPattern (, FieldPattern)* ,? }
FieldPattern   ::= Ident ( : Pattern )? | RestPattern
ListPattern    ::= [ ListPatternElem (, ListPatternElem)* ,? ]?
ListPatternElem::= Pattern | RestPattern
RestPattern    ::= .. Ident?
TypeAssertPattern ::= Pattern : TypeExpr        (greedy at top level)

LetStmt        ::= let Pattern = Expr ;         -- slice 13 generalises the slice-12 slot
```

The disambiguation rules are:

- A single bare `Ident` (no `::`, no `(`, no `{`) is an `IdentPattern`. The parser does not decide whether the name binds or refers to a no-payload variant; the resolver does, via case + scope. The convention from `project_cklang` is PascalCase = type/variant, lowercase = value, but enforcement lives in name resolution, not the parser.
- An `Ident` followed by `::` (path step or turbofish), `(`, or `{` enters `ConsPattern`; its `PathExpr` head is unconditionally wrapped so payload-bearing and payload-less constructor patterns share one AST projection.
- Turbofish (`::<`) in pattern position is handled by the shared `parse_path_expr` production: slice 24 lifted the deferral in lockstep with value-position paths, and the pattern-side lookahead in `parse_ident_or_cons_pattern` collapses to a single-token check (`nth(1) == Colon2`) — both the path-step and turbofish branches now route through `ConsPattern`.
- The `:` separator inside `FieldPattern` (`Point { x: a }`) is consumed by the field-pattern production *before* recursing into the value pattern, so the inner pattern never sees it. Outside a field, top-level `Pattern :` is greedily folded into `TypeAssertPattern`.

The slice-12 `LetStmt ::= let Ident (: TypeExpr)? = Expr ;` collapses into `LetStmt ::= let Pattern = Expr ;`. `let x: Int = 5;` parses as a `LetStmt` containing a `TypeAssertPattern` whose inner is `IdentPattern(x)`. One mechanism (type-asserting patterns) replaces two (binding + annotation), and the resolver continues to see a `TypeExpr` nested under the let — `find_first(LetStmt, TypeExpr)` keeps returning `Some` for the same shapes as before.

E0053 stays at the `let` slot and broadens its message from "expected binding name (identifier) after `let`" to "expected pattern after `let`". The slot's grammatical role is unchanged, only the accepted shape widened. To avoid double-firing with the generic E0056 from `parse_pattern_primary`, `parse_let_stmt` guards the call with `is_pattern_start(...)`: a non-pattern-start token emits E0053 directly and skips `parse_pattern`; a pattern-start token hands off to the pattern parser, which owns its own slot-internal diagnostics.

`when` guard suffix: deferred to slice 14 (see the note in `slices.md` and the row at the top of this section). The production lands with `MatchArm`, where it has a caller.

## Statements and blocks

`Block` is `{ Stmt* Expr? }` per [../syntax.md#statements](../syntax.md#statements). The optional trailing expression is the implicit return per project-cklang memory. Slice 11 shipped the `{ Expr? }` portion; slice 12 fills the `Stmt*` slot with `LetStmt` and `ExprStmt`, both terminated by `;`. Slice 15 (see below) lands the remaining statement-keyword forms — `CatchStmt`, `DeferStmt`, `ReturnStmt` — closing the cascade for block-internal statements.

### Slice 15: catch / defer / return

Slice 15 lands the keyword-introduced statement forms per the dependency cascade locked 2026-05-21 (`patterns → match → catch/defer/return → for`). The grammar reuses every existing production — slice-13 patterns for the catch binder, the slice-10 Pratt parser for the value / body expressions — so the production is small: three node kinds and one dispatch helper.

> **Retired: the `AssertStmt` form.** Slice 15 originally also landed an `AssertStmt ::= assert ( Expr ) ;` production (with diagnostics E0064/E0065). It was **removed** when the assert model moved to the ambient `Assert` effect (see [../assert.md](../assert.md)): `assert` is no longer a keyword, and `Assert::guard(p)` / `Assert::check(p, hint)` parse as ordinary call-expressions (an `ExprStmt`). The narrowing recognizer for `Assert::guard` is a later-stage concern. E0064/E0065 are retired and not re-used, the same way slice 29 retired E0012.

```text
Stmt        ::= LetStmt | ExprStmt
              | CatchStmt | DeferStmt | ReturnStmt
CatchStmt   ::= catch ( Pattern ) Block
DeferStmt   ::= defer Expr ;
ReturnStmt  ::= return Expr? ;
```

Dispatch lives in the new `Parser::try_parse_stmt_keyword` helper inside `parse_block_body`. The helper sits ahead of the speculative expression parse because `catch` / `defer` / `return` are not in the slice-10 primary set — falling through would fire E0048 and never enter the slot-specific production. `let` joined the same dispatch in slice 12 for the same reason. (`Assert::*` is *not* a dispatch keyword — it is a path-expression call handled by the speculative parse like any other call.)

Terminator uniformity:

- **`DeferStmt` / `ReturnStmt`** end with `;`, per the slice-12 statement-terminator rule ([../syntax.md#statements](../syntax.md#statements)). The shared E0055 ("expected `;` to terminate statement") covers a missing terminator at every call site — the slot's grammatical role is the same regardless of which keyword introduces the statement.
- **`CatchStmt`** is block-bodied: its closing `}` is the terminator, mirroring `fn`/`impl`/`trait` declarations and matching the doc examples in [../errors.md](../errors.md#catch--type-directed-interception-of-raises). No `;` follows the catch body.

Per-slot disambiguation:

- **Catch binder** — `parse_pattern` from slice 13. The canonical shape `e: SqlErr` parses as a `TypeAssertPattern` because the slice-13 greedy `: TypeExpr` suffix folds before the closing `)`. The parser accepts any pattern in the binder slot; the named-payload-type contract (`catch(e: SqlErr)`, or the wildcard `catch(e: _)` — never an envelope wrapper) is enforced by the resolver / type-checker, not the grammar.
- **Defer body** — `parse_expr(0)`. The expression slot accepts any expression; multi-statement bodies use the slice-11 block-as-primary form (`defer { stmt; stmt; };`). The outer `;` terminates the defer statement; the inner `;` terminates statements inside the block. Two semicolons, one rule.
- **Return value** — `parse_expr(0)`. The expression slot is optional: a one-token peek (`Semicolon` immediately after `return`) takes the bare-return branch (`return;` is shorthand for `return ();` in `-> Unit` functions per [../syntax.md#statements](../syntax.md#statements)). First-return-wins semantics are a resolver / interpreter concern; the parser only captures the syntactic shape.

Recovery is per-slot via `expect`:

- **Catch** — missing `(` → E0066, missing `)` → E0067, missing `{` → E0068 at the cursor. The remaining slots still parse so downstream stages see a well-shaped `CatchStmt`. A malformed binder pattern fires E0056 (the slice-13 generic "expected pattern" code) — no slot-specific code, mirroring how slice 13 / 14 let `parse_pattern` own its diagnostics at most call sites.
- **Defer** — a missing expression after `defer` is named by E0048 (from `parse_primary`); a missing `;` is named by E0055.
- **Return** — a missing `;` is named by E0055; the bare-return branch is unambiguous and emits no diagnostic.

Block-loop progress is guaranteed: each production consumes its leading keyword unconditionally before running its slot-specific recovery, so a malformed statement still moves the cursor forward and the surrounding block resumes at the next token. This is the same invariant slice 12's `LetStmt` established for `let`.

### Slice 16: for

Slice 16 lands `ForStmt` and closes the dependency cascade locked 2026-05-21 (`expressions → blocks → statements → patterns → match → catch/defer/return → for` — see [Expression parsing](#expression-parsing)). The production reuses every existing piece: slice-13 patterns for the binder, slice-10 expression for the iterable, slice-11 block for the body. Only the one node kind, three diagnostics (E0069..E0071), and one branch in `try_parse_stmt_keyword` are new.

```text
Stmt    ::= LetStmt | ExprStmt
          | CatchStmt | DeferStmt | ReturnStmt
          | ForStmt
ForStmt ::= for Pattern in Expr Block
```

The same dispatch helper that fires for slice-15 statement keywords also handles `for`; the cursor sees the `for` token, calls `parse_for_stmt`, and the production owns the rest. Like `CatchStmt`, the body's closing `}` is the statement terminator — no `;` follows.

Per-slot disambiguation:

- **Binder** — `parse_pattern` from slice 13. The slice-13 greedy `: TypeExpr` suffix folds before `in` is reached, so `for x: User in users` parses with a `TypeAssertPattern` binder for free — the same property `catch (e: T)` exercises. Constructor / list / wildcard binders are all accepted at the grammar level; the resolver / pattern checker enforces refutability when the iterable's element type is known.
- **`in` keyword** — `expect(In, "E0070", ...)`. A new reserved keyword added to the lexer's keyword table alongside `for`; the lexer recognizes both via `keyword_lookup`.
- **Iterable** — `parse_expr(0)`. `{` is not in the slice-10 postfix / infix tables, so the iterable parse stops cleanly at the body brace without lookahead — the same mechanism `parse_match_expr`'s scrutinee uses (slice 14).
- **Body** — `parse_block` from slice 11. All slice-12+ statement forms work inside a `for` body, including nested `for` loops; the block production handles its own recovery, the for-statement does not need to re-implement it.

Recovery is per-slot via `expect`:

- **Missing pattern** (`for in xs { ... }`) — E0069 at the cursor (slot-specific, mirroring how slice 12's `let` owns E0053 instead of letting the generic E0056 fire from `parse_pattern_primary`).
- **Missing `in`** (`for x xs { ... }`) — E0070 at the cursor; the iterable and body still parse so downstream stages see a well-shaped `ForStmt`.
- **Missing `{` to open body** (`for x in xs { ... }` truncated to `for x in xs }`) — E0071 at the cursor; the `ForStmt` closes without a body, and the surrounding block's brace-balance scan picks up the cleanup.
- **Malformed binder, iterable, or body** — owned by `parse_pattern`, `parse_expr`, and `parse_block` respectively; no slot-specific code at this level.

Block-loop progress is guaranteed for the same reason as slice 15: `parse_for_stmt` consumes the leading `for` keyword unconditionally before any slot-specific recovery, so a malformed `for` still moves the cursor forward and the surrounding block resumes at the next token.

`for` and `in` are added to the lexer's keyword table by slice 16. Pre-slice-16 fixtures using `for` or `in` as identifiers are re-blessed: their tokens flip from `Ident` to `For` / `In`. This is intentional — the keyword promotion is the whole point of the slice.

### Slice 17: lambda

Slice 17 lands `LambdaExpr`, `LambdaParamList`, and `LambdaParam`, opening the expression sub-cascade (slices 17–24) after the main parser cascade closed in slice 16. The lambda is wired in as a [`parse_primary`](#expression-parsing) branch on `(` so it composes with the slice-10 Pratt operators without a second dispatch layer — `(x: Int) => x + 1` is one `LambdaExpr` whose body is a `BinaryExpr`; `f((x: Int) => x)` is a `CallExpr` whose argument is a `LambdaExpr`; the canonical motivating shape `xs.map((x: Int) => x * 2)` parses for free.

```text
LambdaExpr      ::= LambdaParamList => Expr
LambdaParamList ::= ( ( LambdaParam (, LambdaParam)* ,? )? )
LambdaParam     ::= Ident : TypeExpr
```

Lambda parameters carry a **mandatory** type annotation ([../syntax.md#lambda-syntax](../syntax.md#lambda-syntax), locked 2026-05-27): `(x: Int) => ...`, like every other parameter, so the type checker [synthesizes the lambda's `Fn` type from its annotations](type-system/inference.md) rather than recovering them from context. `parse_lambda_param` consumes the binder `Ident`, then `expect`s `:` (**E0112** if absent) and a `TypeExpr` via the shared `parse_type_expr` — the same type-position production every other annotation slot uses, so a `::`-qualified or generic type (`(t: Todo::Task) => …`, `(xs: List<Int>) => …`) parses for free. A missing annotation reports the single actionable E0112 and recovers binder-only: `parse_type_expr` runs only when the colon is present, so a bare `(x) =>` does **not** cascade into E0019. The colon code is distinct from the `FnDecl` param colon (E0032) because the grammatical slot differs (lambda parameter vs function parameter), keeping the per-code stable-message invariant intact.

(Slice 17 originally shipped bare-`Ident` params, before the annotation design was locked; this annotation requirement landed as a follow-up slice — see [slices.md](slices.md) — which extended `LambdaParam` and added E0112. The arity micro-examples in the disambiguation section below are written bare because they illustrate the paren-vs-lambda scan, which is annotation-agnostic.)

#### Disambiguation: `(` opens what?

A leading `(` in expression position can mean three things, all locked before slice 17:

- **Lambda parameters** — `(x) =>`, `() =>`, `(x, y) =>`, `(x,) =>`.
- **Parenthesized expression** — `(1 + 2)`, `(foo)`.
- **Call argument list** — postfix slot, e.g. the second `(` in `f(x)`.

The call case is handled by the slice-10 postfix loop and never enters `parse_primary`, so the primary slot only has to decide between **lambda** and **paren-expression**. The decision is a single-shot, non-consuming, paren-balanced scan from the `(` to its matching `)`, followed by one peek at the next non-trivia token:

- If that token is `FatArrow` (`=>`) → lambda.
- Otherwise → paren expression.

This stretches the [Lookahead](#lookahead) table's "two-token" guidance — the scan is O(token-length-of-the-param-list) — but does **not** introduce backtracking: nothing is consumed, no node is opened, no diagnostic is emitted during the peek. The scan terminates at the matching `)` or at EOF (whichever comes first); a malformed expression like `(x` simply falls through to the paren-expression branch, which emits its existing E0049 recovery — no new failure mode.

The lambda case enters `parse_lambda_expr` with the cursor still on the leading `(`, so the production owns the full `( ... ) =>` consumption and the `parse_paren_expr` code path is untouched.

#### Per-slot disambiguation

- **Param list** — bare-Ident loop with the same eat-comma-then-peek convention as `parse_param_list` / `parse_variant_positional`. Trailing commas are absorbed at the loop level (`(x, y,) =>` is well-formed); a non-Ident, non-`)` token at the start of an iteration fires E0074 and is wrapped in an `Error` node so multi-error recovery works.
- **`=>`** — `expect(FatArrow, "E0072", ...)`. In practice the disambiguator only enters the lambda branch when `=>` was seen, so this code surfaces on mid-edit source where the scan and the consumer disagree about what's "next" (e.g. when post-param recovery broke before consuming the trailing `)`).
- **Body** — `parse_expr(0)`. Single-expression bodies (`(x) => x * 2`) and brace-delimited bodies (`(p) => { let b = read(p); parse(b) }`) parse through one slot — the latter uses the slice-11 block-as-primary form, so there is no second body-grammar rule. A missing body expression is named by E0048 (from `parse_primary`); no slot-specific code.

Block-loop progress is guaranteed: `parse_lambda_expr` consumes the leading `(` unconditionally before any slot-specific recovery, so the surrounding Pratt loop always sees forward motion even on a malformed lambda.

The peek-into-token-vector helper (`Parser::at_lambda_start`) is intentionally local to the lambda module — it is the only production that needs balanced-paren lookahead, and exposing the helper crate-wide would invite later slices to lean on it instead of staying within the predictive-LL(1) discipline.

### Slice 18: list literals

Slice 18 lands `ListExpr` as a `parse_primary` branch on `LBracket`, mirroring the slice-13 `ListPattern` grammar — same brackets, same trailing-comma rule, same eat-comma-then-peek loop — but each element is a full expression and there is no rest sigil. `[]` is the empty-list literal per [../syntax.md#list-patterns](../syntax.md#list-patterns) ("`[]` is also the literal for constructing an empty list; its element type is inferred from context.").

```text
ListExpr ::= [ ( Expr (, Expr)* ,? )? ]
```

The production composes with the slice-10 Pratt operators for free: `[1, 2] + xs` parses as `BinaryExpr(ListExpr, +, PathExpr)`; `xs.append([3])` parses as `CallExpr` whose argument is a `ListExpr`; `[(x) => x * 2]` parses as `ListExpr` containing one `LambdaExpr` element. Every primary-as-element shape works because the element slot calls `parse_expr(0)` — the same slot the slice-15 `defer` / `return` productions use.

Per-slot disambiguation:

- **Elements** — `parse_expr(0)`. Termination is the slice-10 Pratt rule: an element ends at the first non-infix token after its trailing primary. `,` and `]` are not infix operators, so a comma-less element list (e.g. one trailing element on its own line) and a comma-bearing list parse identically. One mechanism handles both.
- **Trailing comma** — absorbed by the loop's eat-comma-then-peek convention, identical to `parse_arg_list` / `parse_list_pattern` / `parse_param_list`. `[1, 2, 3,]` is well-formed.
- **Empty list** — `[]` exits the loop on the first iteration via the `RBracket` branch; no element is parsed and no diagnostic fires.

Recovery is per-slot via `expect`-shaped emit:

- **Missing `]` at EOF** — E0075 at the cursor; the `ListExpr` closes without the bracket, the surrounding block's brace-balance scan picks up the cleanup. Mirrors `parse_list_pattern`'s E0057 at the same slot, with a distinct code because the slot's grammatical role is distinct (expression list vs pattern list).
- **Stray token between element and `,` / `]`** — E0075 at the offending position, the loop breaks. The outer Pratt loop and the surrounding block recovery handle the trailing junk via the existing slice-11 brace-balance scan, so cursor progress is guaranteed.
- **Malformed element** — owned by `parse_expr`'s existing E0048; no slot-specific code, mirroring how the slice-15 `defer` / `return` slots delegate missing-RHS diagnostics to the expression parser.

Block-loop progress is guaranteed: `parse_list_expr` consumes the leading `[` unconditionally before any slot-specific recovery, so the surrounding Pratt loop always sees forward motion even on a malformed list literal.

The choice of a distinct E-code (E0075) instead of reusing E0057 (`parse_list_pattern`'s close-bracket code) follows the same rule as E0030 (`(` to open fn param list) vs E0049 (`(` opening a paren-expression): same delimiter, different grammatical slot, distinct stable-message code. A future merge would erase a slot's identity from the diagnostic stream.

### Slice 19: record literals

Slice 19 lands `RecordExpr`, `RecordExprFieldList`, and `RecordExprField` as a **conditional postfix** on `{` in the slice-10 Pratt loop. The construction grammar is the named-field form from [../records.md#construction](../records.md#construction):

```text
RecordExpr          ::= PathExpr { RecordExprFieldList }   -- postfix after path
RecordExprFieldList ::= RecordExprField (, RecordExprField)* ,?
RecordExprField     ::= Ident : Expr
```

Pun-shorthand (`Point { x }`, `Point { x, y }`) is intentionally **not** in the grammar (locked 2026-05-22). Every field is `Ident : Expr`, and the `:` is the discriminator. The reason is the `{`-collision with the body brace of every block-bodied control-flow form already in the parser — slice 14 `match Scrutinee { ... }`, slice 16 `for x in Iterable { ... }`, slice 21 `if Cond { ... }`, slice 22 `while Cond { ... }` — and the cklang principle that every operator has exactly one job. Without an additional syntactic signal, a `Path {` postfix would slurp the body brace of any of those constructs into a `RecordExpr`. The `:` is that signal: it is not part of any other depth-0 expression shape, so its presence at the first field is what tells the parser the brace belongs to a record literal instead of an enclosing production.

#### Disambiguation: `Path { ... }` opens what?

A `{` after a `PathExpr` in the postfix slot has two possible meanings:

- **A record literal** — `Point { x: 1, y: 2 }`, `Config { host: "ex.com" }`.
- **A block in the surrounding production's body slot** — the body of `match scrutinee { ... }`, `for x in iterable { ... }`, etc. — and the path expression is just the scrutinee / iterable.

The decision is a single-shot, non-consuming, balanced-`(){}[]` scan from the `{` to its matching `}`, checking the first field's disposition:

1. The first two non-trivia tokens past `{` must be `Ident` then `:` (any trivia in between is allowed). Otherwise → **not a record**.
2. Past the `:`, scan with paren/brace/bracket balance for the first depth-0 token of `,`, `}`, or `->`:
   - `,` or `}` first → **record literal** (`Point { x: 1, ...` / `Point { x: 1 }`).
   - `->` first → **not a record** (the brace is a match body whose first arm is a `Pattern : TypeExpr -> Expr` shape).
   - EOF or unbalanced close first → **not a record** (let outer recovery handle the brace).

The scan stretches the parser's "two-token lookahead" guidance — it is O(token-length-of-the-field-value) — but introduces no backtracking: nothing is consumed, no node is opened, no diagnostic is emitted during the peek. The same shape powers slice-17's lambda-vs-paren disambiguator in [`lambda.rs`](#slice-17-lambda).

The `->` carve-out is what keeps slice-14 / slice-15 working. Slice 15 documents `e: T` as the canonical catch-binder shape — a [`TypeAssertPattern`] formed by slice 13's greedy `: TypeExpr` suffix — and that same shape is the natural first arm of a `match`: `match e { x: T -> y }`. Without the `->` veto, the disambiguator would classify `e { x: T -> y }` as a record literal on `e`, eating the match body. Other block-bodied productions (`for` / `if` / `while`) don't carry top-level `Ident :` at all, so the same carve-out covers them by absence.

Per-slot disambiguation:

- **Path head** — any `PathExpr` (single- or multi-segment). The path is the receiver of the postfix; the checkpoint mechanism wraps it under the `RecordExpr` node so `Foo::Bar { x: 1 }` shares one CST shape with `Bar { x: 1 }`.
- **Field name** — single `Ident`. Pun-shorthand is not in the grammar; a field-name `Ident` not followed by `:` emits E0077, and the field-value parse still runs so downstream stages see a well-shaped field.
- **Field value** — `parse_expr(0)`, identical to slice-18's list-element slot and slice-15's `defer` / `return` value slots. Composes with every primary (lambda, list, nested record, match, block) and every Pratt operator for free.
- **Trailing comma** — absorbed by the loop's eat-comma-then-peek convention, identical to `parse_arg_list` / `parse_list_pattern` / `parse_param_list` / `parse_list_expr`.

Recovery is per-slot via `expect`-shaped emit:

- **Missing `}` at EOF** — E0076 at the cursor; the `RecordExpr` closes without the brace, the surrounding block's brace-balance scan picks up the cleanup. Mirrors `parse_field_pattern_list`'s E0059 at the same slot, with a distinct code because the slot's grammatical role is distinct (record-literal field list vs destructuring field-pattern list).
- **Field name without `:`** — E0077 at the cursor; the value parse still runs so downstream stages see a `RecordExprField` whose `:` token is replaced by a zero-width `Error` and whose value child is well-shaped. A future "missing `:`" suggester can rewrite `Point { x }` to `Point { x: x }` from this exact diagnostic site.
- **Stray non-`Ident` token in field-name position** — E0078 at the offending position, the token is wrapped in an `Error` node, the loop continues so multi-error recovery works.
- **Malformed field-value expression** — owned by `parse_expr`'s existing E0048; no slot-specific code.
- **`Path { ... }` shape that the disambiguator rejected** — no diagnostic is emitted by slice 19. The brace falls through to whatever production owns the next token. In the `for` / `match` body case this is the desired outcome; in the bare-expression-statement case (e.g. `Point { x }` as a top-level expression) the block-loop sees two expressions where only one is allowed and emits its existing slice-11 recovery diagnostic.

Block-loop progress is guaranteed: `parse_record_expr` consumes the leading `{` unconditionally before any slot-specific recovery, so the surrounding Pratt loop always sees forward motion even on a malformed record literal.

The disambiguator helper (`Parser::at_record_expr_start`) is intentionally local to `record_expr.rs` — it is the only production that needs balanced-brace lookahead with the `:` / `->` split, and exposing it crate-wide would invite later slices to lean on it instead of staying within the predictive-LL(1) discipline.

### Slice 20: indexing

Slice 20 lands `IndexExpr` as an **unconditional postfix** on `[` in the slice-10 Pratt loop, alongside `.` (member) and `(` (call). The grammar is the bracketed-receiver form:

```text
IndexExpr ::= Receiver [ Expr ]              -- postfix at left = 70
```

Exactly one index expression — no `xs[i, j]` multi-arg form. Multi-dimensional indexing (matrices, n-d arrays) is a type / overload concern, not a parser one; if it lands later it lands as `xs[i][j]` (a chain of `IndexExpr` postfixes, free under the existing loop) or as an explicit tuple inside the slot (`xs[(i, j)]` once tuple expressions arrive).

#### Disambiguation: `[` opens what?

A leading `[` in expression position has two meanings, split by whether a primary has already been parsed:

- **List-literal primary** — `[1, 2, 3]`, `[]`. Reached via `parse_primary`'s `LBracket` branch (slice 18); the `[` is the first token of the expression.
- **Index postfix** — `xs[0]`, `(a + b)[k]`, `f()[i]`. Reached via `parse_postfix_loop`; the `[` follows an already-parsed primary (path, paren-expr, call, member, list literal, record literal, block, match, lambda).

The split is resolved by *where in the Pratt loop the token is seen*, not by lookahead. `parse_primary` only sees `[` at the start of a fresh expression; `parse_postfix_loop` only sees `[` when a receiver is in hand. No new helper, no balanced scan, no peek beyond `current()`.

Chained access (`xs[0][1]`) is built by the loop folding successive `[` postfixes over the receiver, mirroring how `.` chains build `a.b.c` and how `(...)`/`[...]` mixes compose (`f()[0]`, `xs[0]()`, `xs[0].field` all parse for free).

Per-slot disambiguation:

- **Receiver** — any expression already on the Pratt loop's checkpoint stack. The checkpoint mechanism wraps everything from the receiver's start to the closing `]` under the `IndexExpr` node, so `f()[0]` is `IndexExpr(CallExpr(PathExpr, ArgList), Literal)` with one node shape regardless of receiver complexity.
- **Index expression** — `parse_expr(0)`, identical to slice-18's list-element slot and slice-19's record-field-value slot. Composes with every primary (lambda, list, nested record, match, block, parenthesized arithmetic) and every Pratt operator for free; `xs[a + b]`, `xs[f(k)]`, `xs[xs[0]]` all parse without slot-specific code.
- **Close bracket** — `expect(RBracket, "E0079", ...)`. A missing `]` emits one E0079 at the cursor and closes the `IndexExpr` without the bracket; the surrounding block's brace-balance scan picks up the cleanup.

Recovery is per-slot via `expect`-shaped emit:

- **Missing `]` at EOF or stray-token-after-expression** — E0079 at the cursor. Mirrors `parse_arg_list`'s E0050 at the same slot, with a distinct code because the slot's grammatical role is distinct (index slot vs argument list).
- **Empty index** (`xs[]`) — owned by `parse_expr`'s existing E0048 ("expected expression"); no slot-specific code. The trailing `]` consumes cleanly after the zero-width Error from `parse_primary`, so the diagnostic count is one. Mirrors how the slice-15 `defer` / `return` slots delegate missing-RHS diagnostics to the expression parser.
- **Malformed index expression** — owned by `parse_expr`'s existing E0048; no slot-specific code.

Block-loop progress is guaranteed: `parse_index_expr` consumes the leading `[` unconditionally before any slot-specific recovery, so the surrounding Pratt loop always sees forward motion even on a malformed index.

The choice of a distinct E-code (E0079) instead of reusing E0075 (`parse_list_expr`'s close-bracket code) or E0050 (`parse_arg_list`'s close-bracket code) follows the same rule as E0030 vs E0049 and E0057 vs E0075: same delimiter, different grammatical slot, distinct stable-message code. A merge would erase the slot's identity from the diagnostic stream.

### Slice 21: `if` / `else`

Slice 21 lands `IfExpr` and `ElseBranch` as a value-producing primary expression. `if` is wired in via `parse_primary`'s `If` branch so it composes with every slice-10 Pratt operator and slots into call arguments / record-field values / let-RHS / return-expression slots without a separate dispatch layer — exactly the uniformity that lets `match`, lambdas, list / record literals, and blocks all live in one slot.

```text
IfExpr     ::= if Expr Block ElseBranch?
ElseBranch ::= else (IfExpr | Block)
```

The grammar is block-bodied uniform with `match`-arms / `for`-body / `fn`-body — there is no brace-less single-expression form for `if` in v0. The condition is parenthesis-free per `../syntax.md` (`if parts.empty { ... }`); the predictive-LL discipline holds because `{` is not in the slice-10 postfix / infix tables, so the condition parse stops cleanly at the body brace without lookahead, the same trick that keeps the `match` scrutinee (slice 14) and the `for` iterable (slice 16) brace-free. One mechanism, three call sites.

#### Disambiguation: per-slot

- **Condition** — `parse_expr(0)`. Composes with every primary (call, member, index, binary, parenthesized arithmetic) and every Pratt operator for free; `if a + b { ... }`, `if is_ready(x) { ... }`, `if parts.empty { ... }` all parse without slot-specific code.
- **Then-branch** — `parse_block` from slice 11. Reuses the slice-11 block grammar so a then-branch with statements followed by an implicit-return trailing expression (`if c { let x = 1; x }`) parses with zero new code.
- **Else-branch** — peek past trivia. If the next non-trivia token is `Else`, open an `ElseBranch` node and dispatch on the token after `else`: `If` → recurse into `parse_if_expr` (this is how `else if c { ... }` falls out for free — no special `ElseIfBranch` kind, arbitrary-depth chains are just nested `IfExpr` children); `LBrace` → `parse_block`; anything else → E0081 at the cursor.

`else` without a leading `if` is intentionally invalid: the token is only meaningful as the trailing branch of an `IfExpr`. A bare `else` at expression position falls into `parse_primary`'s "no primary" arm and emits the generic E0048, the same treatment `when` gets outside a match-arm slot.

#### Composition with record literals

The slice-19 record-literal disambiguator (`at_record_expr_start` in `record_expr.rs`) already handles the `Path { ... }` collision: in `if x { 1 }` the disambiguator rejects the brace as a record literal (because `1` is not `Ident :`) and the `{` becomes the if-body. The shape `if Point { y: T } { ... }` is read as a record-literal condition followed by the if-body — same limitation `match` and `for` carry today, deferred to a future design conversation. No new lookahead is needed in slice 21.

#### Recovery

Per-slot via `expect`-shaped emit:

- **Missing `{` to open the then-branch** — E0080 at the cursor. The `IfExpr` closes without a body; the surrounding block's brace-balance scan handles cleanup. The trailing `else` (if any) is intentionally *not* read: an early return after E0080 leaves the stray `else` for the outer recovery rather than mis-attaching it to a malformed body. Mirrors `MatchExpr`'s E0061 and `ForStmt`'s E0071 at the same slot, with a distinct code because the slot's grammatical role is distinct (if-body vs match-body vs for-body).
- **Missing `{` or `if` after `else`** — E0081 at the cursor. The `ElseBranch` closes without a body; the offending token stays unconsumed so the outer recovery can re-enter on a recognized construct.
- **Malformed condition expression** — owned by `parse_expr` / `parse_primary`'s existing E0048; no slot-specific code.
- **Malformed then-branch / else-block body** — owned by `parse_block`'s existing E0036; no slot-specific code, mirroring how `MatchExpr` / `ForStmt` delegate body diagnostics to the inner production.

Block-loop progress is guaranteed: `parse_if_expr` consumes the leading `if` token unconditionally before any slot-specific recovery, so the surrounding Pratt loop always sees forward motion even on a malformed conditional.

The wrapper choice (`ElseBranch` instead of inlining the else-token + body directly under `IfExpr`) gives AST projections a single visible child for the optional slot, the same convention slice 14 uses for `WhenGuard`. The `else if` chain falls out for free because the inner production is another `IfExpr`: recursion handles arbitrary-depth chains, no special `ElseIfBranch` node — the parser stays inside the four-symbol uniformity rule (one mechanism per shape).

### Slice 22: `while`

Slice 22 originally landed `WhileExpr` as a value-producing primary expression wired into `parse_primary`. **MA1.1b (2026-07-03) RETIRED that expression production and re-homed `while` as a block-bodied STATEMENT** (`WhileStmt`, dispatched from `try_parse_stmt_keyword` beside `for`): iteration is a statement for BOTH loop forms (`docs/syntax.md` §Loops), so the body's closing `}` is the statement terminator — no trailing `;` — and a statement-position `while` composes with following statements and the block's tail exactly as a `for` does (the expression production demanded a `;` after the body, which contradicted the uniform-rules lock and §Loops' own examples). A `while` in expression position (`let _ = while … { … };`) no longer parses; nothing is lost — the loop was always `Unit`-valued, and a block ending in a `while` statement returns `Unit` exactly as the old tail-expression reading did.

**MA1.1 (2026-07-03) made the iteration bound mandatory grammar** (owner decision 2026-07-02, `decisions-scheduler-model.md` "Loops" — there is NO unbounded loop construct; indefinite execution is a scheduled actor, never a spin):

```text
WhileStmt  ::= while WhileBound Expr Block
WhileBound ::= < IntLit >
```

The `< IntLit >` marker wraps in a `WhileBound` node directly after the keyword — the iterative twin of `rec<N>`, mirroring `parse_rec_bound`'s shape and per-slot diagnostics: a bare `while` (no `<` directly after the keyword) is the hard error **E0123** (the policy-carrying message names the scheduled-actor alternative; recovery still parses the condition + body so later stages stay total), a missing bound literal is **E0124**, a missing `>` is **E0125**. The bound slot is unambiguous: only a `<` IMMEDIATELY after `while` opens it, so a comparison condition (`while x < 3 { … }`, itself already E0123 for the missing bound) never collides with the marker. The bare-`while` error lives in the parser — the bound is part of the `while` grammar, exactly as the `rec<N>` depth is `fn`-grammar — and `ck_syntax::WhileStmt::bound` reads `N` back off the marker (the `recursion_depth` reader shape) for the resolver's HIR lowering to CARRY (MA1.2's CFG back-edge + arena-sizing consume it). The pre-MA1.1 grammar was `WhileExpr ::= while Expr Block` (an expression — see the MA1.1b re-home above).

The grammar is block-bodied uniform with `match`-arms / `for`-body / `fn`-body / `if`-then — there is no brace-less single-expression form for `while` in v0. The condition is parenthesis-free per `../syntax.md` (`while parts.has_more { ... }`); the predictive-LL discipline holds because `{` is not in the slice-10 postfix / infix tables, so the condition parse stops cleanly at the body brace without lookahead — the same trick that keeps the `match` scrutinee (slice 14), the `for` iterable (slice 16), and the `if` condition (slice 21) brace-free. One mechanism, four call sites.

#### Disambiguation: per-slot

- **Condition** — `parse_expr(0)`. Composes with every primary (call, member, index, binary, parenthesized arithmetic, even a nested `if`) and every Pratt operator for free; `while a + b { ... }`, `while is_ready(x) { ... }`, `while parts.has_more { ... }` all parse without slot-specific code.
- **Body** — `parse_block` from slice 11. Reuses the slice-11 block grammar so a body with statements followed by an optional trailing expression (`while c { let x = step(); use(x) }`) parses with zero new code.

There is no trailing-branch slot: a `while` is its own terminator (the loop exits when the condition becomes false). A stray `else` after a `while` body therefore falls out at the surrounding parser level the same way a stray `else` after any non-`if` block does — there is no slot-specific recovery to add.

#### Composition with record literals

Same shape as slice 21's `if`: the slice-19 record-literal disambiguator already handles the `Path { ... }` collision, so `while x { 1 }` keeps `x` as the condition (the disambiguator rejects the brace because `1` is not `Ident :`) and the `{` becomes the while-body. The shape `while Point { y: T } { ... }` is read as a record-literal condition followed by the while-body — same limitation `if` / `match` / `for` carry today, deferred to a future design conversation. No new lookahead is needed in slice 22.

#### Recovery

Per-slot via `expect`-shaped emit:

- **Missing `{` to open the body** — E0082 at the cursor. The `WhileStmt` closes without a body; the surrounding block's brace-balance scan handles cleanup. Mirrors `IfExpr`'s E0080, `MatchExpr`'s E0061, and `ForStmt`'s E0071 at the same slot, with a distinct code because the slot's grammatical role is distinct (while-body vs if-body vs match-body vs for-body).
- **Malformed condition expression** — owned by `parse_expr` / `parse_primary`'s existing E0048; no slot-specific code.
- **Malformed body** — owned by `parse_block`'s existing E0036; no slot-specific code, mirroring how `IfExpr` / `MatchExpr` / `ForStmt` delegate body diagnostics to the inner production.

Block-loop progress is guaranteed: `parse_while_stmt` consumes the leading `while` token unconditionally before any slot-specific recovery, so the surrounding block loop always sees forward motion even on a malformed conditional; since MA1.1b the closing `}` terminates the statement, so a diagnosed loop (E0123) is ONE diagnostic — never a cascading E0036.

### Slice 23: range expressions

Slice 23 lands range expressions as a third infix tier between add/sub and comparison. The grammar is one production with two operator tokens:

```text
RangeExpr ::= Expr ( .. | ..= ) Expr
```

`..` is exclusive (half-open `[lo, hi)`), `..=` is inclusive (closed `[lo, hi]`). Both wrap under one node kind because inclusivity is a token-level discriminator, not a structural one — the AST projection exposes `lo()` / `hi()` / `inclusive()` accessors that walk the same node either way. Wiring lives entirely inside `expr.rs`'s Pratt loop: an `infix_binding_power` arm at `(35, 36)` plus an `infix_node_kind(op)` helper that returns `RangeExpr` for `DotDot` / `DotDotEq` and `BinaryExpr` for every other infix. Adding two arms instead of inlining keeps the loop body free of operator-specific branching — the same uniformity that lets every other binary share one wrapping shape.

#### Precedence rationale: post-arithmetic, pre-comparison

Two contractual properties decide the tier:

- **`a + 1 .. b * 2` reads as `(a + 1) .. (b * 2)`.** A range built from "first arithmetic value through last arithmetic value" is the common case (`0 .. n`, `start .. start + width`). Putting `..` *below* add/sub at `(35, 36)` vs `(40, 41)` makes that read fall out of the Pratt loop directly — no parens, no slot-specific code.
- **`a..b < c..d` reads as `(a..b) < (c..d)`.** Comparing two ranges by their bounds (e.g. for sort stability) is rare but unambiguous. Putting `..` *above* comparison at `(35, 36)` vs `(30, 31)` makes the ranges fold first; the comparison then operates on whole-range values. The alternative (comparison tighter than range) would parse `a..b < c..d` as `a..((b < c)..d)`, which is never what anyone means.

Both `..` and `..=` use the same numbers because inclusivity does not change either invariant.

#### Why a distinct node kind from `BinaryExpr`

Every other infix in the table — `+`, `*`, `<`, `==`, … — wraps under [`BinaryExpr`] and exposes a generic `op() / lhs() / rhs()` accessor triple. Range carves out its own [`RangeExpr`] kind because:

- **Inclusivity is a first-class projection field**, not a generic operator. `range.inclusive() -> bool` is what downstream stages (resolver, type checker, codegen) ask; folding that into a generic `op()` would force every consumer to re-discriminate on the token kind.
- **Lower / upper bound have distinct grammatical roles.** A `BinaryExpr` projection exposes `lhs()` and `rhs()` symmetrically because addition / comparison are symmetric. Range bounds are not — `lo()` and `hi()` carry semantic asymmetry the type system enforces (the resolver may reject `5 .. 3` after constant-folding). One node kind per distinct semantic shape is the same convention that gives `IfExpr`, `MatchExpr`, `WhileStmt`, `ForStmt`, and `LambdaExpr` their own node kinds despite each being structurally close to a function call.

The Pratt loop knows which kind to wrap by branching on the operator token (`infix_node_kind`). Same mechanism, two destinations.

#### Scope: infix only

Prefix `..b` ("up to b"), postfix `a..` ("from a onwards"), and bare `..` ("everything") are intentionally **not** in slice 23. The slot's grammatical role here is "range *between* two values"; the open-ended forms are a different design conversation (what does `xs[..3]` mean — is `..3` a value or a slice spec? what type does `0..` have without an upper bound?) that the slices.md row 23 lock does not unblock. Adding them later is additive on the parser side: a new prefix arm in `parse_primary` and a new postfix arm in `parse_postfix_loop`, with the same `(35, 36)` numbers.

The pattern-side `..` rest sigil (slice 13: `[x, ..xs]`, record `{ name, .. }`) is unaffected. It lives in `parse_pattern`, which never reaches the expression Pratt loop, and it wraps under [`RestPattern`], not [`RangeExpr`]. One token, two grammatical roles, two non-overlapping productions — the same way `[` is a list-literal opener in expression position and a list-pattern opener in pattern position.

#### Recovery

No new diagnostic code. Slice 23 has no close token, so the only failure mode is a missing RHS expression (`a..`, `a..=`). The Pratt loop's existing flow handles this: after consuming the operator, it recurses into `parse_expr(36)`, which calls `parse_primary`, which sees a non-primary-start token (EOF or otherwise) and emits the slice-10 **E0048** ("expected expression") at the cursor — then returns an empty `Error` node so the `RangeExpr` still has an RHS child. The wrapping `RangeExpr` closes; the surrounding production sees a complete (if error-bearing) tree.

The "Pratt fills in an Error LHS when the operator appears with no real LHS" path (the slice-19 recovery story for `..rest` inside a malformed list literal — see `program_match.cktest`) is reused unchanged: `parse_primary` emits E0048, returns an empty `Error` node, and the Pratt loop wraps it as the RangeExpr's LHS. This is what cleaned up the cascading E0075/E0062 diagnostics in that fixture (re-blessed 2026-05-22 on the slice 23 commit) — five fewer false-positive errors on the same broken-input source.

#### Composition with existing slices

- **Slice 16 `for x in 0..10 { ... }`** parses with zero new code: the iterable slot is `parse_expr(0)`, the range folds, and `{` stops the parse at the body brace because `{` is not in the infix table.
- **Slice 18 `[0..10]`** parses as a single-element list whose element is a `RangeExpr`. List-of-ranges is a typechecker concern; the parser accepts whatever `parse_expr(0)` returns per element.
- **Slice 20 `xs[0..3]`** parses with the range inside the index slot. Whether `List<T>::index` accepts a range is a stdlib / overload concern that lives downstream.
- **Slice 14 `match x { 0..10 -> ... }`** does **not** compose: pattern-position range matching is not in slice 23 (the pattern grammar lives in `parse_pattern`, not in the expression Pratt loop). A range-as-pattern feature is a separate slice if it ever lands.

## Error recovery

Goal: produce a CST that covers the full input even on malformed source, so downstream stages see every problem.

### Strategy

- **Token-level synchronization.** Each top-level rule has a synchronization set — tokens that "look like the start of the next declaration." On mid-rule failure, the parser emits an `Error` node containing what it consumed, then advances to the nearest synchronization token before continuing.
- **Brace / bracket balance.** Open delimiters push a stack frame; close delimiters pop. An unmatched close emits an `Error` and is skipped; an unmatched open at EOF closes virtually with an `unterminated` diagnostic.
- **Missing required tokens.** If a production expects `:` (e.g. between a record field name and type) and finds something else, it emits a zero-width `Error` token in that slot and continues. The diagnostic points at the expected position.
- **Cascading error suppression.** Subsequent errors derived from the same recovered state are suppressed by default; only the first per region surfaces, with verbose mode available to see all of them.

### Synchronization sets

- **Top-level**: any of `mod`, `fn`, `record`, `data`, `effect`, `actor`, `trait`, `impl`, `const`, `test`. A parser lost at top level resumes at the next of these.
- **Block-internal**: `}`, `;`, statement keywords (`let`, `defer`, `return`).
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

Parser-emitted diagnostics continue the lexer's stable `E000X` registry from [02-lexer.md#diagnostic-codes](02-lexer.md#diagnostic-codes). Slice 3 introduces the first two parser codes; slice 5 adds the top-level item loop, `RecordDecl`, and a minimal `TypeExpr` production along with their diagnostics; slice 6 adds `DataDecl` and the three variant shapes; slice 7 adds `FnDecl` (signature + brace-balanced `Block` placeholder body) and its eight diagnostics; slice 8 adds `TraitDecl` / `TraitMethod` and their five diagnostics (E0037..E0041); slice 9 adds `ImplDecl` and its five diagnostics (E0042..E0046); slice 10 adds the Pratt expression core and its six diagnostics (E0047..E0052). Slice 11 introduces no new codes — it generalizes E0036's message from "function body" to "block" since `parse_block` is now shared across every block-close site (fn body, impl-method body, block-as-primary). Slice 12 adds `LetStmt` / `ExprStmt` and their three diagnostics (E0053..E0055). Slice 13 adds the pattern grammar and five new diagnostics (E0056..E0060), and broadens E0053's message from "expected binding name (identifier) after `let`" to "expected pattern after `let`" (the slot's grammatical role didn't change, only the accepted shape). Slice 14 adds the `MatchExpr` / `MatchArm` / `WhenGuard` grammar and three new diagnostics (E0061..E0063). Slice 15 adds the keyword-introduced statement productions (`CatchStmt` / `DeferStmt` / `ReturnStmt`) and their diagnostics (E0066..E0068); E0055 is reused at the `Defer`/`Return` call sites because the missing-`;` slot has the same grammatical role wherever it appears. (Slice 15 also originally landed an `AssertStmt` with E0064/E0065; that production was retired when the assert model moved to the ambient `Assert` effect — see the [retirement note](#slice-15-catch--defer--return) — and E0064/E0065 are not re-used.) Slice 16 adds `ForStmt` and three new diagnostics (E0069..E0071), closing the main parser cascade. Slice 17 adds `LambdaExpr` / `LambdaParamList` / `LambdaParam` and three new diagnostics (E0072..E0074), opening the expression sub-cascade. Slice 18 adds `ListExpr` (list literals: `[a, b, c]`, `[]`) and one new diagnostic (E0075), continuing the expression sub-cascade. Slice 19 adds `RecordExpr` / `RecordExprFieldList` / `RecordExprField` (record literals: `Point { x: 1, y: 2 }`) and three new diagnostics (E0076..E0078) — the record literal is a conditional postfix on `{` after a path, behind a balanced-brace lookahead that requires the first field to be `Ident :` with `,` or `}` (not `->`) at depth 0. Pun shorthand is intentionally out of the grammar (locked 2026-05-22): the `:` is the discriminator, so every field is `Ident : Expr`. Slice 20 adds `IndexExpr` (`Receiver [ Expr ]`) as an unconditional `[` postfix in the Pratt loop alongside `.` and `(...)`, and one new diagnostic (E0079); the `[`-as-list-literal vs `[`-as-index split is resolved by *where in the loop the token is seen* (`parse_primary` vs `parse_postfix_loop`) — no lookahead. Slice 21 adds `IfExpr` (`if Expr Block ElseBranch?`) and `ElseBranch` (`else (IfExpr | Block)`) as a value-producing primary in `parse_primary`, and two new diagnostics (E0080, E0081); `else if` chains fall out for free as nested `IfExpr` children inside an outer `ElseBranch` (no special `ElseIfBranch` kind), and the parenthesis-free condition is brace-free for the same reason match's scrutinee and for's iterable are — `{` is not in the postfix / infix tables. Slice 22 adds `WhileExpr` (`while Expr Block`) as a value-producing primary in `parse_primary`, and one new diagnostic (E0082); the value is `Unit` but the syntactic slot is uniform with slice 21's `IfExpr`, and the brace-free condition reuses the same `{`-not-in-postfix/infix mechanism — one trick, four call sites (`if`, `while`, `match`, `for`). Slice 23 adds `RangeExpr` (`Expr .. Expr`, `Expr ..= Expr`) as a third infix tier at `(35, 36)` between add/sub and comparison, and a new `DotDotEq` lexer token; **no new diagnostic code** is introduced — the operator has no close token, so the only failure mode (missing RHS) is owned by the slice-10 E0048 from `parse_primary`. Slice 23 also re-blessed `tests/lex/program_match.cktest` because the range operator now cleanly absorbs `..rest` inside the broken `[x, ..rest] =>` list expression of that fixture, eliminating five cascading false diagnostics — recovery quality improvement, not a regression. Slice 24 adds turbofish (`::<T>`) in value position and introduces **no new diagnostic code** — the `::` and `<...>` slots reuse the existing E0052 / E0020. Slice 25 adds `ConstDecl` (`const Name : TypeExpr = Expr ;`) and four new diagnostics (E0083..E0086); a module-level `const` is a binding, so its missing-`;` slot gets its own code (E0086) rather than reusing the statement E0055 — the grammatical role is "terminate a top-level const", not "terminate a block statement". Slice 26 adds `EffectDecl` / `EffectOp` (`effect Name <Generics>? { fn-signature* }`) and five new diagnostics (E0087..E0091); operation signatures reuse the slice-7 param-list / return-type / effect-clause helpers verbatim (E0030..E0034 carry the same meaning), and the bundled `test { }` mock block stays deferred to slice 27 — until then an effect body recovers over a `test` block the same way a trait body recovers over a stray inner block (E0090, brace-balanced). The effect-declaration name code (E0087) is distinct from the effect-*clause* name code (E0034) because the slot's grammatical role differs (declaring an effect vs referencing one in a function's effect row). Slice 27 adds `TestDecl` / `TestBlock` / `StateBlock` / `StateField` / `SeedFn` (top-level `test fn` and the bundled `test { }` mock block) and nine new diagnostics (E0092..E0100), and broadens E0090's message from "expected `fn` to start an effect operation, or `}`" to "expected `fn`, `test`, or `}` in effect body" now that an effect body dispatches `test` to a real production instead of brace-balancing over it. The three reused `parse_fn_decl` call sites (test fn, test-block op, seed fn) introduce no fn-signature codes — E0029..E0035 carry their meaning unchanged. `seed` is a contextual identifier (not a keyword), so a seed fn is recognized by the `Ident fn` shape and needs no lexer change. Slice 28 adds the `ProvidesClause` (`mod Ident provides TypePath GenericArgs?`) as an optional clause on the module header and **one** new diagnostic (E0101, `expected effect name (identifier) after `provides``); the effect reference reuses `parse_type_path` + optional `parse_generic_args` (E0020 covers a malformed generic list), and removing `mod` from the top-level dispatch means a stray mid-file `mod` now emits the generic E0013 instead of the placeholder E0012. The `provides` keyword was already lexed (no lexer change). Slice 29 adds `ActorDecl` and its slot kinds (`ActorConst` / `SpawnSlot` / `ReceiveSlot` / `DespawnSlot` / `HttpSlot`, reusing `StateBlock` / `TestBlock` / `FnDecl`) and ten new diagnostics (E0102..E0111); the function-shaped slots reuse the slice-7 codes (E0030..E0034) and the block-close E0036, and the `receive` binder reuses the slice-13 E0056. It adds the `receive` / `despawn` / `http` keywords to the lexer and **removes** the `<-` (`LArrow`) token and the `uses` keyword introduced earlier in the same slice — the `uses { Effect <- Provider }` binding fell away because effects resolve callee-driven and provider selection is per-environment, never per-actor (see [Slice 29](#slice-29-actor-declarations)). Slice 29 also **retires E0012**: `actor` was the last placeholder declaration, so the placeholder parser and its code were removed and the parser no longer emits E0012 (the slice-26/28 note that a stray mid-file `mod` emits E0013 is unaffected). A later follow-up slice extends slice 17's `LambdaParam` with a **mandatory** `: TypeExpr` annotation (lambda parameters are annotated, never inferred — [../syntax.md#lambda-syntax](../syntax.md#lambda-syntax), locked 2026-05-27) and adds **one** new diagnostic (E0112, `expected `:` after lambda parameter name`); the annotation reuses `parse_type_expr` and the colon code is distinct from the FnDecl param colon E0032 because the grammatical slot differs. A subsequent follow-up briefly added a `SizeBound` suffix (`( IntLit )`, e.g. `List<Int>(12)`) with two diagnostics (E0113/E0114); **that suffix was retired 2026-05-29** when the bounded-collection size became an ordinary type-level argument (`List<Int, 12>` — the `size` named lowercase parameter filled like any generic argument). The `SizeBound` node, its `parse_size_bound` reader, and E0113/E0114 were removed; `parse_generic_args` already accepts the `IntLit` slot. The rule that *every collection type carries a bound* (and a non-collection cannot) is a type-system concern (`E07xx`), not the parser's. E0113/E0114 are not re-used. The type-declaration slice (2026-05-29) lifts the five-keyword carve-up ([../types.md](../types.md), Q4 lock): two new keywords (`type`, `newtype`) and the `TypeAliasDecl` / `NewtypeDecl` productions (three new diagnostics — E0115 missing alias name, E0116 missing `=`, E0117 missing newtype name); `parse_generic_params` grows an optional `: TypeExpr` annotation per binder (named lowercase parameters — the binder Ident stays a direct child, the type hangs off as a `TypeExpr` sibling, so binder readers are untouched; a missing type reuses E0019); `parse_composes_clause` lets each composed trait carry `GenericArgs` (`composes Collection<T, size>`) and `parse_trait_decl` now accepts a `composes` clause (traits compose traits, Q4); `parse_generic_args` accepts type-level value / wildcard arguments (`IntLit` / `StringLit` / `_`) as bare tokens the type-arg readers skip; `parse_data_variant` grows an optional turbofish slot (`AdminRole::<Admin>`, reusing the value-position `::<T,…>`); `parse_fn_decl` grows a `where` clause (`where T is Sized<_, _>`, flat `TypeExpr is TypeExpr` predicates under `WhereClause`, **one** new diagnostic E0118 for a missing `is`); and the expression core gains the `with` operator (`WithExpr`, a low-precedence left-associative infix whose right operand is either a `{ field: value }` record literal or a projection source) plus the empty-literal turbofish (`{}::<T>`, reusing `RecordExpr` with an empty field list — a bare `{}` with no turbofish stays a `Block`). The `with` operator and empty-literal turbofish introduce **no** new diagnostic codes (missing operands reuse the slice-10 E0048). The trait-field slice (2026-05-29) lets a `trait` body hold **field declarations** alongside method signatures (`trait Identified { id: u64 }`, [../traits.md#trait-fields](../traits.md#trait-fields)): `parse_trait_body` dispatches a leading `Ident` to `parse_record_field`, so a trait body field reuses the `RecordField` production verbatim (the same node a `record` body and a named-variant payload emit — one field projection across all three), and a malformed field reuses the record-field codes (E0018 missing `:`, E0019 missing type). **No new diagnostic code** — E0040's message broadens from "expected `fn` to start a trait method, or `}`" to "expected `fn`, a field name, or `}`" now that the slot accepts a field, the same widening E0036 (slice 11) and E0090 (slice 27) took when their grammar grew. The intrinsic-body slice (2026-06-30) adds the `= intrinsic` body form (`fn name(…) -> Ret = intrinsic`): the reserved `intrinsic` keyword (lexer) and an `IntrinsicBody` node, parsed by `parse_intrinsic_body` when a `=` follows a fn signature, with **one** new diagnostic (E0119, a `=` not followed by `intrinsic`). It is legal exactly where a bodyless (abstract) `fn` is — module level (`allow_bodyless`) — and reuses the existing E0035 path to reject it inside `impl` / `actor` / `test`; a bodyless `fn` (no `Block`, no `IntrinsicBody`, meaning *abstract declaration*) stays a distinct CST shape. The fn's floor target is not in source — the membership of its `Module::op` name in the closed floor registry is a resolve-stage check (E0309, `ck_resolve`), not the parser's. See [stdlib-floor-gaps §3](stdlib-floor-gaps.md). The recursion-bound slice (FS5.2, 2026-07-02) adds the `rec<N>` depth marker on `FnDecl` (`RecBound`) and three diagnostics (E0120..E0122 — missing `<`, missing depth literal, missing `>`). The loop-bound slice (MA1.1, 2026-07-03) makes the `while` iteration bound **mandatory grammar** (`while<N> Expr Block`, the `WhileBound` node — owner decision `decisions-scheduler-model.md` "Loops": there is no unbounded loop; indefinite work is a scheduled actor) and adds three diagnostics mirroring the `rec<N>` trio: E0123 (a bare `while` — the policy-carrying missing-bound error), E0124 (missing bound literal), E0125 (missing `>`). The re-home addendum (MA1.1b, 2026-07-03) retires slice-22's `WhileExpr` expression production: `while` becomes the block-bodied statement `WhileStmt` (`try_parse_stmt_keyword`, beside `for`) — closing `}` terminates it, no `;`, no new code — fixing the statement-position parse gap and the E0123+E0036 recovery cascade. The values-V3c slice (2026-07-13) lets a `newtype`'s `= TypeExpr` tail be followed by a `composes` clause — the authored root-`Types.ck` order, `newtype String<size: Size> = (| position: usize, len: usize |) composes Sized<String, size>, …` (previously the trailing clause fell out of the declaration and died as top-level E0013); **no new diagnostic code** (the clause reuses `parse_composes_clause`, and the leading rep-less position is unchanged).

| Code  | Meaning                                                            | Where emitted                                                                          |
|-------|--------------------------------------------------------------------|----------------------------------------------------------------------------------------|
| E0009 | file must start with `mod <Name>` header                           | first non-trivia token of `SourceFile` is not `Mod`, or file has no non-trivia tokens  |
| E0010 | expected module name (identifier) after `mod`                      | `parse_module_header` after consuming `Mod`                                            |
| E0012 | declaration form not yet parsed in this slice (**retired slice 29**) | formerly: top-level loop sees a locked-but-unimplemented decl keyword. `actor` was the last such; no longer emitted. Code retained (not reused) to keep the registry stable |
| E0013 | unexpected token at top level (expected a declaration keyword)     | top-level loop sees a token that is neither a decl keyword nor `Eof`                   |
| E0014 | expected record name (identifier) after `record`                   | `parse_record_decl` after consuming `Record` if the next non-trivia token is not Ident |
| E0015 | expected `{` after record header                                   | `parse_record_decl` if the body `{` is missing                                         |
| E0016 | expected `}` to close record body                                  | `parse_record_body` hits Eof before the closing `}`                                    |
| E0017 | expected field name (identifier) or `}`                            | `parse_record_body` sees a non-Ident, non-`}` token mid-body                           |
| E0018 | expected `:` after record field name                               | `parse_record_field` after consuming the field name                                    |
| E0019 | expected type                                                      | `parse_type_expr` / `parse_type_path` cannot find an Ident at a type position          |
| E0020 | expected `>` to close generic list                                 | `parse_generic_params` / `parse_generic_args` hit Eof or non-`,`/`>` after an element  |
| E0021 | expected identifier in composes clause                             | `parse_composes_clause` cannot find an Ident at a clause-member position               |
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
| E0036 | expected `}` to close block                                        | `parse_block` reaches EOF, or finds trailing junk between the expression and the close |
| E0037 | expected trait name (identifier) after `trait`                     | `parse_trait_decl` after consuming `Trait` if the next non-trivia token is not Ident   |
| E0038 | expected `{` after trait header                                    | `parse_trait_decl` if the body `{` is missing                                          |
| E0039 | expected `}` to close trait body                                   | `parse_trait_body` hits Eof before the closing `}`                                     |
| E0040 | expected `fn`, a field name, or `}`                                | `parse_trait_body` sees a non-`fn`, non-`Ident`, non-`}` token mid-body                |
| E0041 | expected trait method name (identifier) after `fn`                 | `parse_trait_method` after consuming `Fn` if the next non-trivia token is not Ident    |
| E0042 | expected trait name (identifier) after `impl`                      | `parse_impl_decl` after consuming `Impl` if the next non-trivia token is not Ident     |
| E0043 | expected `<...>` type arguments after impl trait name              | `parse_impl_decl` if the `<TypeArgs>` clause is missing (every impl requires one)      |
| E0044 | expected `{` after impl header                                     | `parse_impl_decl` if the body `{` is missing                                           |
| E0045 | expected `}` to close impl body                                    | `parse_impl_body` hits Eof before the closing `}`                                      |
| E0046 | expected `fn` to start an impl method, or `}`                      | `parse_impl_body` sees a non-`fn`, non-`}` token mid-body                              |
| E0047 | boolean-keyword operator requires parentheses (precedence not yet decided) | `parse_expr` sees `and` / `or` / `not` / `is` / `is not` in an expression slot         |
| E0048 | expected expression                                                | `parse_primary` cannot find a literal, identifier, `(`, or unary `-` at the cursor     |
| E0049 | expected `)` to close parenthesized expression                     | `parse_paren_expr` cannot find the closing `)` after the inner expression              |
| E0050 | expected `)` to close argument list                                | `parse_arg_list` hits Eof or non-`,`/`)` after an argument                              |
| E0051 | expected a field name or tuple index after `.`                     | `parse_postfix` consumes `.` and finds neither an `Ident` nor an `IntLit` (tuple index) on the right |
| E0052 | expected identifier after `::`                                     | `parse_path_expr` consumes `::` and finds no Ident on the right                         |
| E0053 | expected pattern after `let`                                       | `parse_let_stmt` after consuming `Let` if the cursor is not at a pattern-start token (slice 13 broadened the message; slot unchanged) |
| E0054 | expected `=` in let binding                                        | `parse_let_stmt` after the pattern if `=` is missing                                   |
| E0055 | expected `;` to terminate statement                                | `parse_let_stmt` after the RHS expression if `;` is missing (suppressed when RHS failed) |
| E0056 | expected pattern                                                   | `parse_pattern_primary` cannot find a literal, identifier, `_`, or `[` at the cursor   |
| E0057 | expected `]` to close list pattern                                 | `parse_list_pattern` hits Eof or non-`,`/`]` after an element                          |
| E0058 | expected `)` to close pattern argument list                        | `parse_pattern_arg_list` hits Eof or non-`,`/`)` after a pattern                       |
| E0059 | expected `}` to close field pattern list                           | `parse_field_pattern_list` hits Eof or non-`,`/`}` after a field                       |
| E0060 | expected field name (identifier) or `..` in field pattern          | `parse_field_pattern_list` sees a non-Ident, non-`..`, non-`}` token mid-body          |
| E0061 | expected `{` to open match body                                    | `parse_match_expr` after the scrutinee if the body `{` is missing                       |
| E0062 | expected `}` to close match body                                   | `parse_match_body` hits Eof, or sees a non-pattern-start token where an arm should start |
| E0063 | expected `->` in match arm                                         | `parse_match_arm` after the pattern (and optional `when` guard) if `->` is missing      |
| E0064 | _retired_ — was "expected `(` after `assert`"                      | retired with the `AssertStmt` production (assert model moved to the ambient `Assert` effect); not re-used |
| E0065 | _retired_ — was "expected `)` to close assert"                     | retired with the `AssertStmt` production; not re-used                                   |
| E0066 | expected `(` after `catch`                                         | `parse_catch_stmt` after consuming `Catch` if the next non-trivia token is not `(`      |
| E0067 | expected `)` to close catch binder                                 | `parse_catch_stmt` after the binder pattern if `)` is missing                           |
| E0068 | expected `{` to open catch body                                    | `parse_catch_stmt` after the binder's `)` if `{` is missing (the catch body is a `Block`) |
| E0069 | expected pattern after `for`                                       | `parse_for_stmt` after consuming `For` if the cursor is not at a pattern-start token (slot-specific; see slice 12's E0053 precedent) |
| E0070 | expected `in` after for-loop pattern                               | `parse_for_stmt` after the binder pattern if `In` is missing                            |
| E0071 | expected `{` to open for-loop body                                 | `parse_for_stmt` after the iterable expression if `{` is missing (the body is a `Block`) |
| E0072 | expected `=>` in lambda                                            | `parse_lambda_expr` after the param list if `FatArrow` is missing                       |
| E0073 | expected `)` to close lambda parameters                            | `parse_lambda_param_list` hits Eof or a non-`,`/`)` token after a parameter             |
| E0074 | expected parameter name (identifier) or `)` in lambda parameters   | `parse_lambda_param_list` sees a non-Ident, non-`)` token at the start of an iteration  |
| E0075 | expected `]` to close list literal                                 | `parse_list_expr` hits Eof or a non-`,`/`]` token after an element                       |
| E0076 | expected `}` to close record literal                               | `parse_record_expr_field_list` hits Eof or a non-`,`/`}` token after a field             |
| E0077 | expected `:` in record field (pun shorthand not supported in v0)   | `parse_record_expr_field` after the field-name Ident if `:` is missing                   |
| E0078 | expected field name (identifier) or `}` in record literal         | `parse_record_expr_field_list` sees a non-Ident, non-`}` token mid-body                  |
| E0079 | expected `]` to close index expression                             | `parse_index_expr` hits a non-`]` token after the index expression                       |
| E0080 | expected `{` to open if-body                                       | `parse_if_expr` after the condition if `{` is missing (the then-branch is a `Block`)     |
| E0081 | expected `{` or `if` after `else`                                  | `parse_else_branch` after consuming `Else` if the next non-trivia token is neither       |
| E0082 | expected `{` to open while-body                                    | `parse_while_stmt` after the condition if `{` is missing (the body is a `Block`)         |
| E0083 | expected constant name (identifier) after `const`                  | `parse_const_decl` after consuming `Const` if the next non-trivia token is not Ident     |
| E0084 | expected `:` after constant name                                   | `parse_const_decl` after the name Ident (the type annotation is mandatory)               |
| E0085 | expected `=` in constant declaration                               | `parse_const_decl` after the type annotation if `=` is missing                           |
| E0086 | expected `;` to terminate constant declaration                     | `parse_const_decl` after the value expression if `;` is missing                          |
| E0087 | expected effect name (identifier) after `effect`                   | `parse_effect_decl` after consuming `Effect` if the next non-trivia token is not Ident   |
| E0088 | expected `{` after effect header                                   | `parse_effect_decl` if the body `{` is missing                                           |
| E0089 | expected `}` to close effect body                                  | `parse_effect_body` hits Eof before the closing `}`                                      |
| E0090 | expected `fn`, `test`, or `}` in effect body                       | `parse_effect_body` sees a token that is none of `fn` / `test` / `}` mid-body (slice 27 broadened the message; a `test` block is now a real production) |
| E0091 | expected effect operation name (identifier) after `fn`             | `parse_effect_op` after consuming `Fn` if the next non-trivia token is not Ident         |
| E0092 | expected `fn` after `test` (a test function is `test fn name(...)`) | `parse_test_decl` after consuming top-level `Test` if the next non-trivia token is not `fn` |
| E0093 | expected `{` to open test block                                    | `parse_test_block` if the body `{` is missing                                            |
| E0094 | expected `}` to close test block                                   | `parse_test_block_body` hits Eof before the closing `}`                                  |
| E0095 | expected `state`, `fn`, `seed fn`, or `}` in test block            | `parse_test_block_body` sees a token that starts no member and is not `}`                |
| E0096 | expected `{` to open state block                                   | `parse_state_block` if the body `{` is missing                                           |
| E0097 | expected `}` to close state block                                  | `parse_state_block_body` hits Eof before the closing `}`                                 |
| E0098 | expected field name (identifier) or `}` in state block            | `parse_state_block_body` sees a non-Ident, non-`}` token mid-body                        |
| E0099 | expected `:` after state field name                                | `parse_state_field` after the field-name Ident if `:` is missing                         |
| E0100 | expected `=` to give the state field an initial value              | `parse_state_field` after the type annotation if `=` is missing (the value is mandatory) |
| E0101 | expected effect name (identifier) after `provides`                 | `parse_provides_clause` after consuming `Provides` if the next non-trivia token is not Ident |
| E0102 | expected actor name (identifier) after `actor`                     | `parse_actor_decl` after consuming `Actor` if the next non-trivia token is not Ident |
| E0103 | expected `{` after actor header                                    | `parse_actor_decl` if the body `{` is missing |
| E0104 | expected `}` to close actor body                                   | `parse_actor_body` hits Eof before the closing `}` |
| E0105 | expected an actor member (`const`, `spawn`, `receive`, `state`, `despawn`, `test`, `http`, `fn`) or `}` | `parse_actor_body` sees a token that starts no member and is not `}` |
| E0106 | expected `<...>` message-type arguments after `receive`            | `parse_receive_slot` if the `<` of the message-type list is missing |
| E0107 | expected `(` to open receive binder                                | `parse_receive_slot` after the generic args if `(` is missing |
| E0108 | expected `)` to close receive binder                               | `parse_receive_slot` after the binder pattern if `)` is missing |
| E0109 | expected constant name (identifier) after `const`                  | `parse_actor_const` after consuming `Const` if the next non-trivia token is not Ident |
| E0110 | expected `{` to open actor slot body                               | a `spawn` / `despawn` / `http` / `receive` slot if its body `{` is missing (shared across all four) |
| E0111 | expected `=` in actor constant declaration                         | `parse_actor_const` after the name if `=` is missing (an actor const has no type annotation; the value is mandatory) |
| E0112 | expected `:` after lambda parameter name                           | `parse_lambda_param` after the binder Ident if `:` is missing (lambda parameters carry a mandatory type annotation; distinct slot from the FnDecl param colon E0032) |
| E0113 | _(retired 2026-05-29)_                                             | was "expected integer literal in size bound"; the `( IntLit )` size-bound suffix was retired in favour of the type-level-argument form (`List<Int, 12>`). Not re-used. |
| E0114 | _(retired 2026-05-29)_                                             | was "expected `)` to close size bound"; retired with the `SizeBound` suffix. Not re-used. |
| E0115 | expected type alias name (identifier) after `type`                 | `parse_type_alias_decl` after consuming `Type` if the next non-trivia token is not Ident |
| E0116 | expected `=` in type alias                                         | `parse_type_alias_decl` after the name / generics if `=` is missing — `type Id u64` |
| E0117 | expected newtype name (identifier) after `newtype`                 | `parse_newtype_decl` after consuming `Newtype` if the next non-trivia token is not Ident |
| E0118 | expected `is` in where clause                                      | `parse_where_clause` after a predicate's constrained type if `is` is missing — `where T Sized<_, _>` |
| E0119 | expected `intrinsic` after `=` to mark a floor-intrinsic body       | `parse_intrinsic_body` when a `=` after a fn signature is not followed by the reserved `intrinsic` keyword (there is no `fn f() = expr` form — `= intrinsic` is the only `=`-introduced body) |
| E0120 | expected `<` after `rec` to open the recursion-depth bound          | `parse_rec_bound` (FS5.2) when `rec` is not followed by `<` — the depth marker is `rec<N>` |
| E0121 | expected an integer recursion-depth bound in `rec<…>`               | `parse_rec_bound` when the `<` is not followed by an `IntLit` |
| E0122 | expected `>` to close the recursion-depth bound `rec<…>`            | `parse_rec_bound` when the depth literal is not followed by `>` |
| E0123 | a `while` loop must declare its iteration bound: `while<N>` — there is no unbounded loop; indefinite work is a scheduled actor (decisions-scheduler-model.md) | `parse_while_stmt` (MA1.1) when `while` is not directly followed by `<` — the bound is mandatory grammar, the iterative twin of `rec<N>`; recovery still parses the condition + body |
| E0124 | expected an integer iteration bound in `while<…>`                   | `parse_while_bound` when the `<` is not followed by an `IntLit` |
| E0125 | expected `>` to close the iteration bound `while<…>`                | `parse_while_bound` when the bound literal is not followed by `>` |
| E0130 | expected `\|)` to close tuple type                                   | `parse_tuple_type` (Stage G) when a `(\| T, U` type list is not closed by `\|)` |
| E0131 | expected `\|)` to close tuple literal                               | `parse_tuple_expr` (Stage G) when a `(\| e1, e2` literal is not closed by `\|)` |

## Open questions

- ~~Newline sensitivity — does any production care about a newline?~~ **Closed by slice 12.** `;` is the statement terminator and braces enclose blocks; newlines stay trivia at every level the parser cares about. The lexer still emits `Newline` as a distinct trivia kind so the formatter can rebuild line breaks, but no production reads it.
- Whether `Docstring` is its own CST node or a synthetic grouping over `DocComment` trivia. Build decision; defer.
- E0010 span anchoring — slice 3 reports E0010 at the *next non-trivia token's start* (often EOF). Pointing at the position *immediately after* the `Mod` token (before trivia) might be more useful UX. Revisit when more "expected X" diagnostics land and the right convention emerges.
- Per-fixture stage limiting (`# stages: lex` / `# stages: parse`) for `tests/lex/` fixtures that don't want parser noise. Defer until the noise becomes a maintenance burden.
