# CkLang for Zed — context-aware highlighting

This extension does not do "keyword coloring for children". Every identifier is
colored by **where its value comes from** — its lineage. The tree-sitter
grammar (`editors/tree-sitter-cklang`) gives every binding role a distinct
node, so the highlight queries can trace origin without a symbol table.
CkLang makes this honest in a way most languages can't: manifest typing, no
ambient state, and `with mut` as the *only* mutation form mean a value's
origin and every write to it are syntactically visible.

## The lineage model

| Capture | Meaning — "this name…" |
|---|---|
| `variable.parameter` | …entered through the signature (caller lineage) |
| `variable.definition` | …was born here by `let`; this is its one value, forever |
| `variable.special.mutable` | …was born by `let mut`; it can be re-written |
| `variable.special.state` | …is actor-scope `let mut` — the ONLY persistent state in the program |
| `variable.special.mutation` | …is being written, right here (`with mut`); every write site in the program looks like this |
| `variable.pattern` | …was born by destructuring (`match` arm, `for`, `catch`/`trap`) |
| `attribute.effect` | …is a capability — the function's declared side-channel lineage (`effect Log, Net`) |
| `type.actor` | …names an actor: the one runtime boundary |
| `type.message` | …is the message type of a `receive<M>` — the dispatch itself |
| `type.builtin` | …is a floor scalar / root type (also fires on `x::u8` coercion targets: the width is part of the value's story) |
| `preproc` | …is `intrinsic.<opcode>` — one machine emission, verbatim (Floor.ck only) |
| `number.bound` | …is a compile-time bound: `while<4096>`, `rec<N>`, `List<T, 8>` — the bounded-everything spine, made visible |
| `variant` | …is a sum-type tag (`Maybe::Some`, variant declarations, tag patterns) |
| `function.special` | …is boundary surface: `spawn` / `receive` / `main` |
| `constructor` | …is a birth site — a value is constructed here |

Reading a function body then works like this: *italic cyan* came from the
caller; *plain* names are immutable facts; *amber bold* can change; *red bold*
outlives the call (actor state); every place anything actually changes is a
loud mutation mark; and the `effect` row tells you every side channel before
you read a single line.

## Install (dev extension)

The grammar lives inside the CkLang repo; Zed fetches it from the local clone
at a pinned commit.

1. Commit the `editors/` directory (Zed can only fetch committed revisions).
2. Stamp the grammar rev: `./sync-grammar-rev.sh` (rewrites `rev` in
   `extension.toml` to the repo's HEAD).
3. In Zed: `zed: install dev extension` → pick `editors/zed-cklang`.
4. Open any `.ck` / `.ckh` file.

After changing the grammar or queries: commit, re-run `sync-grammar-rev.sh`,
then `zed: rebuild dev extension`.

## The palette — make the lineage pop

Default themes render the fallback keys (`variable`, `variable.special`,
`attribute`, `type`, `preproc`, `number`) — already usable, but the full
lineage distinction needs per-role styles. Add this to your Zed
`settings.json` (colors tuned for dark themes; adjust to taste):

```jsonc
"experimental.theme_overrides": {
  "syntax": {
    "variable.parameter":        { "color": "#56b6c2", "font_style": "italic" },
    "variable.pattern":          { "color": "#73c991", "font_style": "italic" },
    "variable.special.mutable":  { "color": "#e5c07b", "font_weight": 700 },
    "variable.special.state":    { "color": "#e06c75", "font_weight": 700 },
    "variable.special.mutation": { "color": "#d19a66", "font_weight": 700 },
    "attribute.effect":          { "color": "#c678dd", "font_weight": 700 },
    "type.actor":                { "color": "#e06c75", "font_weight": 700 },
    "type.message":              { "color": "#56b6c2", "font_weight": 700 },
    "function.special":          { "font_weight": 700 },
    "number.bound":              { "font_weight": 700 },
    "preproc":                   { "font_style": "italic" }
  }
}
```

## Compile / run / test from inside Zed

`runnables.scm` puts ▶ buttons in the gutter, bound to the tagged tasks in
the repo's `.zed/tasks.json`:

- **`test fn …`** → `ckc test <stone-dir>` — compiles the stone and runs its
  in-language `test fn`s in the `ckc` container, verdicts reconciled from the
  meta stream (tag `ck-test`)
- **`fn main` / `actor Main`** → `ckc run <stone-dir>` (tag `ck-run`)
- **`mod` header** → `ckc check <file>` — front-end diagnostics, no container
  (tag `ck-check`)

`task: spawn` additionally offers: check with `--traps` (paste-ready trap.md
blocks), run with `--mem` (calculated vs measured arena), corpus inspect for
the current stone (`scripts/test.sh --corpus:<stone>`), the stone's Rust
driver gate (`cargo test -p ck_driver --test <stone>_run`), the full quality
gates, the grammar gate, and extension reinstall.

Granularity is honest about the runtime: ckc compiles a *stone* (the file's
directory — app + stdlib closure), so a `test fn`'s button runs its stone's
whole suite; there is no per-test selection in the CLI today.

## Honest limitations

- Zed's highlighting engine has no `locals.scm`, so a bare *read* of a local
  deeper in a body is not linked back to its definition site — it renders as
  plain `variable` unless context (call, path, coercion, projection, mutation)
  refines it. Definition sites, write sites, and every origin role above are
  exact. Full def→ref linkage belongs to a future CkLang language server
  (semantic tokens), which this extension can then declare.
- `x::y` is one grammar surface for both path steps and coercions (the
  language resolves it by what `y` names); the queries disambiguate by case
  and by the closed scalar roster, which is exact for the corpus.

## Quality gate

`editors/tree-sitter-cklang/check-corpus.sh` regenerates the parser and fails
(non-zero) unless **every** `.ck`/`.ckh` in the repo (root stdlib +
`tests/corpus/**`) parses with zero error nodes and the highlight query
compiles. Run it before committing grammar or corpus changes; wire it into
pre-commit and CI so editor support can never drift behind the language.
