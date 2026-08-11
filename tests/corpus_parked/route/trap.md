# Traps — route (STILL PARKED)

This app is **not** in `tests/corpus/`, so nothing here is machine-reconciled —
the corpus gate sweeps `tests/corpus/` only. This file records what a 2026-08-11
revival pass established, so the next attempt starts from facts rather than from
the 2026-07 parking note.

## It is NOT redundant with `corpus/route_parse` — keep it

The two are the compile-time and run-time halves of HTTP dispatch and share no
code. `route_parse` exercises the stdlib's `RouteParser::match_route`: a
single-pass, span-based byte walk that matches an *incoming path* against a
*pattern* and fills a caller-owned captures region. `route/` is the other end —
it turns a pattern **string** into the typed `Route` AST of
docs/http-routing.md (`record Route`, `data Segment { Literal, Placeholder }`,
`Modifier`, `TypeRef`), which is the structure the compiler, the OpenAPI emitter,
the editor's endpoint inspector and AI tooling all consume. Deleting it would
delete the AST contract, not a duplicate.

## Why it stays parked — list patterns do not reach match-arm position

`Parser.ck` is a recursive descent over `List<Char>`, and **every one of its
eleven functions dispatches on a list pattern in a match arm**:

```
match pattern.chars() {
  ['/']          -> Route::Route { segments: [] }
  ['/', ..rest]  -> …
  cs: List<Char> -> RouteErr::Malformed(…)
}
```

That is docs/syntax.md · "List patterns" verbatim — the doc's own example is a
`match` with `[]` / `[x]` / `[x, ..rest]` / `[..init, y]` arms. Today the form is
landed **only in `let` destructuring** (`tests/parser/pattern/list_with_rest.cktest`,
`tests/types/let_destructure_*`, `corpus/let_destructure`). Probed in arm
position: `[]` alone parses; `[x]`, `[x, ..rest]`, `[1]`, `[..init, 9]` all fail
— the `[` is taken for an index expression (`E0079`) and the arm list unwinds
into the usual `E0062`/`E0063`/`E0048` recovery. Ninety-plus of this app's
ninety-eight diagnostics are that one cascade, and there is no landed rewrite
that keeps the app: an index-and-length walk would be a different program.

Two smaller items sit behind it:

- **`String.chars()` / `String::from_chars(…)`** — the two string primitives the
  lexing leans on, flagged PROVISIONAL at every use site in the file's own
  header (the practice `tests/corpus/README.md` sanctions for a pending stdlib
  op). `E0301: cannot find from_chars in data type String`. Unbuilt, not
  invented.
- **One `E0146`** (same-precedence chaining without parentheses) inside
  `classify`, on a line the list-pattern cascade has already mangled — recheck it
  once the cascade clears rather than trusting the position.

Revive when list patterns reach match-arm position.

## Not a compiler gap — what was stale and is now fixed in place

So the next pass does not re-do it:

- **`out = out ++ [cur]; cur = [];`** in `split_on` — there is no bare `=`
  reassignment in CkLang, by design (docs/actors.md; `corpus/let_mut_local`).
  The `let mut` accumulators grow and empty in place: `out.append(cur)`,
  `cur.clear()`, `cur.append(c)` — the same in-place list ops
  `corpus/mock_mutate` uses.
- **`-> ()`** in `Main.ck`'s three error-lane tests — the `Unit` literal does not
  parse (documented, docs/types.md:188); the empty block `-> { }` is the landed
  Unit-valued arm body.
