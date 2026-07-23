# plan_ui_html.md — the component language: closed HTML, closed CSS, one bounded node table

The grammar half of the UI family (umbrella: `plan_ui_native.md`; reactivity:
`plan_ui_reactivity.md`). This file fixes **what parses** — the closed,
bounded v0 subsets of HTML and CSS a component's `view { }` / `style { }`
blocks are written in — and **what it becomes**: a flat, index-linked node
table plus a flat rule table, the style-resolution law, and the one-pass
layout law. The discipline throughout is `plan_actor_networking.md` §3b's:
a closed production set, every bound priced, everything outside the set
**rejected by name**, deferrals consumer-driven.

Every decision here is **(PROPOSED — owner ratification pending)** unless
cited to existing law.

---

## 0. The one rule

> **A component's markup is data with a compile-time shape. It parses — once,
> at build (bootstrap: at spawn) — into a flat table of bounded records; the
> table's structure never changes at runtime, only the bound values in it.
> There is no DOM: nothing is created, appended, or removed while the
> program runs; a "dynamic" region of the view is a statically-declared node
> whose *content* (text, visibility, repetition count within a declared
> bound) is the dynamic thing.**

This is the bounded-everything stance applied to markup, and it is what
makes the reactivity law compile-time-computable (`plan_ui_reactivity.md`
§3): because the node set is static, "which nodes read `count`" is a
constant, and a mutation maps to a fixed patch set. The web platform's
`createElement`/`appendChild` world — an unbounded runtime tree — is the
foreign problem this rule refuses to import.

## 1. The HTML subset — the closed v0 grammar

**The subset is browser-valid by construction (owner ruling, 2026-07-23).**
The owner's "test the HTML and the reactivity through a browser" makes a
real browser the *reference renderer* for these grammars: everything the
v0 subsets admit must be plain, valid HTML/CSS that a stock browser
renders identically to the native renderer's law — which is why the
rosters below contain no invented tags, no custom syntax, and why the
Svelte-style control directives (`{#if}`/`{#each}`) stay rejected (§1e):
the subset must mean the same thing to the browser seat, the native seat,
and the compiler. Binding braces (`{name}`) and event attributes
(`onClick={Msg}`) never reach a browser — they are compiled away into the
node/binding tables; what the browser seat receives is their *serialized*
form (bound values in generated spans, htmx attributes on the shell —
`plan_ui_reactivity.md` §5a). **(PROPOSED as UH-P9.)**

### 1a. Productions

```
view        := element                          ; exactly ONE root element
element     := '<' tag attrs? '>' children '</' tag '>'
             | '<' tag attrs? '/>'              ; void form, any tag
             | '<' Component attrs? '/>'        ; child-actor mount (capitalized)
children    := (element | text | binding)*      ; ≤ C per element
attrs       := (attr)*                          ; ≤ A per element
attr        := name '=' '"' value '"'           ; plain attribute
             | name '=' '{' Ident '}'           ; event binding: message type
             | 'bind:value' '=' '{' Ident '}'   ; two-way sugar (plan_ui_reactivity §6)
text        := any bytes except '<' '{'         ; one run, ≤ T bytes
binding     := '{' Ident '}'                    ; a state field or reactive member
tag         := one of the CLOSED roster below
```

### 1b. The closed tag roster (v0)

| tag | meaning | notes |
|---|---|---|
| `div` | block/flex container | the layout workhorse |
| `span` | inline run | groups text + bindings |
| `p` | text block | block-level text |
| `button` | clickable | the one v0 interactive container |
| `input` | single-line text entry | void; `value`, `bind:value`, `onInput` |
| `img` | — | **rejected v0** — image decode (PNG/JPEG) is its own consumer-driven slice; nothing in the IDE gate needs it |
| `Component` (capitalized) | child-actor mount | resolved to a declared actor; the composition law itself (props/children/slots) is `docs/ui/composition.md`'s, deferred |

Anything not in the roster is a parse error naming the tag. Growing the
roster is a ledger row, never silent.

### 1c. The closed attribute roster (v0)

| attribute | on | value form | becomes |
|---|---|---|---|
| `class` | any element | `"name"` — ONE class name | the style-resolution key (§5) |
| `id` | any element | `"name"` | a stable `NodeId` alias — the HTMX-style patch target (`plan_ui_reactivity.md` §5) |
| `value` | `input` | `{field}` binding | a bound value slot |
| `onClick` | `button`, `div` | `{MsgType}` | hit-test target → send that message to this component's ring |
| `onInput` | `input` | `{MsgType}` | key-driven message with the run payload |
| `bind:value` | `input` | `{field}` | sugar: `value={field}` + a generated setter message (`plan_ui_reactivity.md` §6) |

One class per element (v0): multi-class resolution needs a cascade order —
priced and deferred until a consumer needs it, per the strict-subset
discipline. `style="…"` inline styles are **rejected** (one place for
style: the `style` block — grep-ability, `docs/principles.md`).

### 1d. The bounds (every walk priced)

| bound | v0 value | what it prices |
|---|---|---|
| N — nodes per component | 256 | the node table (§3); the parse `while<N>` |
| D — nesting depth | 12 | the parser's open-element stack; = the type-nesting stance of JSON §3b (depth is structural, never dynamic) |
| C — children per element | 16 | fan-out per node |
| A — attributes per element | 8 | the attr walk |
| T — one text run | 256 bytes | text spans; a longer run is split by the author, never silently |
| tag length | 16 | the roster compare |
| attr name / class / id length | 32 | key compares |
| binding ident length | 64 | the member-name compare |
| whole `view` source | 16 384 bytes | the outer scan fence |

Exceeding a bound at parse is a **negative error code** (bootstrap
spelling) — malformed *source* is a build error, not a crash; the
`while<…>` ceilings sized from these bounds raise `IterationBound::Exceeded`
only on parser logic bugs (the §3a error-law split of
`plan_actor_networking.md`, applied to source text).

### 1e. Rejected productions (named, so absence is legible)

Comments (`<!-- -->`), DOCTYPE/PI, entities beyond `&lt; &gt; &amp;`
(v0: those three only), namespaces, unquoted/single-quoted attribute
values, implicit closing (`<p>` auto-close), raw `<` in text, CDATA,
`<script>`/`<style>` elements (style has its block; script *is* the actor),
multi-class, inline `style=`, conditional/loop template directives
(`{#if}`/`{#each}` — Svelte's control tags): v0 expresses conditionality as
a bound value (visibility) and repetition as a component-declared bounded
list region; the template-directive surface is a later ledger row once the
IDE gate shows what it actually needs. Each rejection keeps the parser
single-pass and the node set static (§0).

## 2. The CSS subset — the closed v0 grammar

### 2a. Productions

```
sheet       := rule*                            ; ≤ R rules
rule        := selector '{' decl* '}'           ; ≤ P decls per rule
selector    := '.' name | '#' name | tag        ; ONE simple selector
decl        := property ':' value ';'
```

No combinators, no descendant/child selectors, no pseudo-classes
(`:hover` v0-rejected — hover styling is a state field the pointer-enter
message sets: reactivity, not a style-engine feature), no media queries,
no `!important`, no custom properties, no shorthand expansion beyond the
roster below. One selector per rule; one class per element (§1c) — so
resolution is a table lookup, not a cascade engine (§5).

### 2b. The closed property roster (v0)

| property | values | layout/paint |
|---|---|---|
| `display` | `flex` \| `none` | layout kind; `none` = layed out to zero + unpainted |
| `flex-direction` | `row` \| `column` | main axis |
| `flex` | integer 0-15 | grow weight (0 = sized by content/basis) |
| `width`, `height` | `<int>px` \| `<int>%` | fixed or parent-relative basis |
| `padding`, `margin`, `gap` | `<int>px` (one value) | box spacing |
| `background` | `#RRGGBB[AA]` | fill color |
| `color` | `#RRGGBB[AA]` | text color |
| `border` | `<int>px #RRGGBB[AA]` | solid only, one width, one color |
| `font-size` | `<int>px` | v0: selects the cell size — must match a loaded font size (PSF2 cells, `plan_ui_native.md` §6); a mismatch is a build error |
| `overflow` | `clip` \| `scroll` | `scroll` marks the node a scroll region (offset state lives in the component — a scroll is a message like any other) |

Colors are the **landed `Color` value type** (`Types.ck` —
`#RRGGBB[AA]` → packed `u32`, the `Literal<Color>` claim): the CSS parser
reuses the same pack law; no second color type exists. Numeric values are
the digit-accumulate parse (`RouteParser::parse_int` law). Everything
outside the roster is a parse error naming the property.

### 2c. The bounds

| bound | v0 value | prices |
|---|---|---|
| R — rules per component | 32 | the rule table |
| P — declarations per rule | 12 | the decl walk |
| selector name length | 32 | = the class/id bound (§1d) |
| value token length | 32 | the value parse |
| whole `style` source | 8 192 bytes | the outer fence |

## 3. The node model — one flat table, index-linked

**There are no pointers and no tree objects.** A component's view is one
table, `List<Node, N>` (bootstrap: a flat region of N × sizeof(Node)
bytes, the RouteParser-captures spelling), in **document order** (parents
precede children — the property the parser guarantees and the layout walk
exploits). Links are indices; `-1`/`0xFFFF` is "none".

```ck
// Ui.ck (PROPOSED placement) — the node record. "Name things what they
// are": it is a Node; the table is the view; an index is a NodeId.
type NodeId = u16

record Node {
  kind:       u8,          // Element | Text | Binding | Mount (a closed data in the real spelling)
  tag:        u8,          // roster index (elements) — div=0, span=1, …
  parent:     NodeId,
  next_sib:   NodeId,      // document-order sibling chain
  first_kid:  NodeId,
  span_off:   u16,         // into the component's template text pool:
  span_len:   u16,         //   text bytes / binding ident / mount name
  class_ref:  u8,          // rule-table index resolved at build (§5); 0xFF none
  id_ref:     u8,          // patch-target alias table index; 0xFF none
  handler:    u8,          // event-message tag (onClick/onInput); 0xFF none
  bind_ref:   u8,          // binding-table index (§4); 0xFF none
}
```

```
sizeof(Node)     = word-rounded 16 bytes packed (the values-slice u8/u16
                   packing law; until it lands, the bootstrap flat-region
                   spelling uses one word per field = 88 bytes — the stone's
                   layout, migrating mechanically)
node table       = 8 (len) + N × sizeof(Node)
                 = 8 + 256 × 16                                =  4 104   (target)
template text pool = 16 384 (the §1d source bound; spans point into it)
```

(The umbrella's §7 ledger uses the conservative 64-byte figure; the target
packed figure above supersedes it downward when the values slice lands —
shrink is the legal direction.)

The **Text/Binding split**: a static text run is `Text` (its span is the
content); a `{count}` is `Binding` (its span is the member name at parse
time; `bind_ref` indexes the binding table after lower). A `Binding` node's
*current* rendered bytes live in the component's **bound-value slots**
(`String<T>` each, one per binding — part of the actor record, so the
record fold prices them), over-written on recompute — never in the table.

## 4. The desugar — `view`/`style` → four `const` tables + glue

The `actor`-is-sugar law (`plan_actor_state.md` §2a) applied again: purely
structural, hand-writable, the gates write the right column by hand.

| in the sugar | desugars to |
|---|---|
| `view { <markup> }` | `const nodes: List<Node, N>` + the template text pool + `const bindings: List<Binding, B>` (member ↔ node) |
| `{count}` / `{doubled}` | one `Binding` row `{ node, member, slot }` + a `String<T>` bound-value slot field on the actor record |
| `onClick={Inc}` | `handler = tag(Inc)` on the node; the Surface's hit-test sends `Inc` to this instance's ring (id-addressed — the `ConnToken` shape: the mount registered the instance id with the Surface) |
| `style { rules }` | `const rules: List<Rule, R>`; each node's `class_ref` resolved against it at build (§5) |
| *(from the reactivity lower)* | `const deps: …` the write-set → patch-set table + the per-handler patch glue — `plan_ui_reactivity.md` §4 owns this row |

Worked example — the `Counter` of `plan_ui_native.md` §2:

```
template pool: "counter\0Inc\0count\0 × 2 = \0doubled\0…"
nodes:
  0  Element div    parent -   kid 1   class .counter
  1  Element button parent 0   kid 2   handler Inc
  2  Binding count  parent 1   sib 3   bind_ref 0
  3  Text " × 2 = " parent 1   sib 4
  4  Binding doubled parent 1          bind_ref 1
bindings:
  0  { node 2, member count,   slot s0: String<8>  }
  1  { node 4, member doubled, slot s1: String<8>  }
rules:
  0  .counter { display:flex; padding:8px; background:#1E1E2EFF }
```

Five nodes, two bindings, one rule — and the whole dependency analysis of
`plan_ui_reactivity.md` §3 reads off these constants.

## 5. Style resolution — a build-time table lookup, not a cascade

With one simple selector per rule and one class per element, resolution is
total and static **(PROPOSED)**:

1. specificity is the fixed order **tag < class < id** — later wins;
2. each node's effective declarations = roster defaults, overlaid by the
   matching tag rule, then its class rule, then its id rule;
3. computed **at build** into a per-node `Style` record (the resolved
   properties, ~10 fields ≈ 40 bytes packed; `class_ref` in the node is
   the bootstrap spelling of this row);
4. there is **no runtime selector matching, no inheritance walk** — the
   two inherited properties (`color`, `font-size`) are folded down the
   tree once at build.

Dynamic styling — hover, focus, "selected line" — is **state**, not style
machinery: a class-toggle desugars to a binding whose recompute swaps the
node's resolved-style index between two build-time-resolved records
(`plan_ui_reactivity.md` §4). The cascade engine of the web is rejected
whole; this is the "no runtime dependency tracking" stance applied to
selectors.

## 6. The layout law — one bounded pass, flex-subset

**(PROPOSED)** One algorithm, two axes, document order, no measure/arrange
ping-pong, no constraint solver:

```
layout(node, avail_w, avail_h):                       ; root gets the window
  1. resolve basis: width/height px → fixed; % → of avail; else content
     (text: run_len × cell_w, one line v0; container: sum/max of kids)
  2. main axis: fixed+basis kids first; leftover ÷ Σ flex weights to the
     flex kids (integer division over Floor::udiv — landed leaf)
  3. cross axis: stretch to container minus padding (v0: stretch only —
     align-items is a deferred roster row)
  4. place kids at cursor + gap steps; recurse (depth ≤ D = 12, the static
     nesting bound — recursion depth is structural, the JSON-depth law)
  5. write Rect { x, y, w, h } into the rects table
```

Costs: one visit per node — `while<N>` total; re-layout runs **only on the
damaged subtree** (the patch names its node; layout walks that node's
subtree only — text-content patches that can't resize a monospace cell
skip layout entirely). Scroll regions clip painting to their rect and
offset children by the component's scroll state; scrollbars are ordinary
nodes.

Worked numbers (the `Counter`, window 400×64, cell 8×16, pad 8, defaults
elsewhere):

```
node 1 button: text runs = "5" (1 cell) + " × 2 = " (7) + "10" (2) = 10 cells
               basis w = 10×8 = 80, h = 16
node 0 div:    flex row, pad 8 → button at (8,8) 80×16; div = 400×32
rects: [ (0,0,400,32), (8,8,80,16), (8,8,8,16), (16,8,56,16), (72,8,16,16) ]
```

Every number is integer arithmetic over declared constants and the window
size — reproducible in a stone without a screen (`layout_flex`, umbrella
§9·4).

## 7. Parse timing — build-time target, spawn-time bootstrap, runtime never*

Who runs the parser, honestly (`plan_ui_native.md` §8):

| phase | who parses | status |
|---|---|---|
| **target** | the `view`/`style` sugar slice, at build — templates become the §4 `const` tables in the binary; parse errors are compile errors | its own later compiler slice (**PROPOSED**) |
| **bootstrap** | `Html.ck`/`Css.ck` — pure CkLang over landed leaves — at **spawn**, once, into the actor's own tables | `Html.ck` v0 landed with this plan (the `html_parse` stone); `Css.ck` is build-order step 3 |
| **runtime** | *never for native.* The one runtime consumer is the **web target's inbound direction** — and there isn't one: HTMX-style updates flow *outward* (the program emits fragments; it never parses HTML off the wire — `plan_ui_reactivity.md` §5) | — |

\* So the pure-CkLang parser is not a stopgap: it is the **self-hosting
investment** — the same `Html.ck` the spawn-time bootstrap uses is the
parser the self-hosted compiler's sugar slice will call at build. Nothing
is thrown away; the *timing* migrates, the code does not.

**The parser's shape** (landed, `tests/corpus/stdlib`-adjacent stone —
see `tests/corpus/html_parse`): the `RouteParser` discipline verbatim —
span-based single pass over `Floor::load::<u8>`, `while<…>` ceilings from
§1d, an explicit `D`-deep open-element stack in a scratch region, a flat
node table out, negative codes for malformed source, zero allocation
beyond the caller's regions, no `/`/`%`, two-word ABI (debt #50). The v0
stone covers elements + nesting + one attribute + text; bindings/events
land with the `Css.ck` step (they are span classifications, not new
machinery).

## 8. Build order & the stone

This file's rows in the umbrella's §9 order: **1** `Html.ck` + `html_parse`
(landed); **3** `Css.ck` + `css_parse`; **4** the layout law +
`layout_flex`. The stone's witness contract:

- **`html_parse`** (`tests/corpus/html_parse`, gated by
  `ck_driver/tests/html_parse_run.rs`): parse
  `<div class="tree"><span>a.ck</span><span>b.ck</span><p>ok</p></div>`
  into the flat table; assert node count, kinds, tags, parent links, the
  class span, and a text span **byte-for-byte**; assert one malformed
  input (unclosed element) returns the negative code. Freestanding-clean
  (empty NEEDED, no libc/ck_rt, low KB) — the `messaging_run.rs` shape.

---

**Ratification ledger — all PROPOSED (owner ratification pending):**

- **UH-P1** — the v0 HTML productions + closed tag/attribute rosters
  (§1a-c); `img`, multi-class, inline `style=`, template directives, and
  the §1e list rejected/deferred by name.
- **UH-P2** — the HTML bounds table (§1d) and the error-vs-raise split for
  source text.
- **UH-P3** — the v0 CSS productions, single simple selector, closed
  property roster (§2); `Color` literal reuse; `:hover`-as-state.
- **UH-P4** — the flat index-linked node model, `Node`/`NodeId`, bound
  values in actor-record slots, no runtime tree mutation (§0, §3).
- **UH-P5** — the `view`/`style` desugar tables; hand-written in gates
  (§4).
- **UH-P6** — build-time style resolution, tag<class<id, no runtime
  cascade; dynamic styling is state (§5).
- **UH-P7** — the one-pass flex-subset layout law + damaged-subtree
  re-layout (§6).
- **UH-P8** — parse timing: build-target / spawn-bootstrap / runtime-never;
  `Html.ck` as the self-hosting parser (§7).
- **UH-P9** *(under the owner ruling 2026-07-23)* — the subsets are
  browser-valid by construction; the browser is the reference renderer
  validating the grammars; the serialized form (generated binding spans,
  shell-owned htmx attributes) is what the browser seat receives (§1,
  `plan_ui_reactivity.md` §5a).

**References:** `plan_ui_native.md` (umbrella); `plan_ui_reactivity.md`
(bindings, patches, the web direction); `plan_actor_networking.md` §3b (the
closed-grammar discipline); `RouteParser.ck` / `Http.ck` (the span-walk
idiom); `Types.ck` (`Color`, `String<N>`, the bounds spine);
`LiteralDSL.ck` (compile-time content precedent); `docs/ui/composition.md`
*(unwritten — owns props/children/slots)*.
