# Problem class: the literal-claim engine cannot fold an optional capture

**Cells: 7** · **Debt #71 is the spine of it.**

`impl Literal<T>` lets a type CLAIM a surface syntax: a marker, a capture
pattern, and a `from_literal` fold from the captures to the value. Simple
claims work. Every claim in `Types.ck` whose pattern contains an OPTIONAL group
parks, and three adjacent faults finish the class off.

## The mechanism

Four distinct faults, listed by how many cells each owns:

1. **An optional capture poisons the synthesized captures record to `Unknown`**
   (debt #71). The pattern `<rgb: hex{6}> <a: hex{2}>?` should synthesize
   `(| rgb: Int, a: Option<Int> |)`. The `?` makes the whole record `Unknown`,
   so `from_literal` has no fields to build from and the fold parks. **4 cells.**
2. **`inner_match` drops a capture's trailing unit char**, so a multi-group
   duration cannot be covered by any arrangement of its groups. **1 cell.**
3. **A capture may reference a shipped `const` sub-pattern but never another
   CLAIM**, so `<d: Date> 'T' <t: Time> 'Z'` has no lexer. **1 cell.**
4. **A `from_literal` body over a named-tuple capture is not evaluable** — the
   claim lexes and type-checks and the fold body cannot run. **1 cell.**

Fault 1 is the one worth attacking: it is four of seven cells and it is the
only one that is a single mechanism rather than a single claim.

## The cells

| cell | observed | fault |
|---|---|---|
| `color_literal_parks_on_its_optional_capture` | `codegen: Unsupported` | 1 — optional capture ABSENT |
| `color_literal_alpha_form_parks_too` | `codegen: Unsupported` | 1 — the same optional capture PRESENT |
| `timespan_seconds_literal_parks` | `codegen: Unsupported` | 1 — four optional groups |
| `timespan_millis_literal_parks` | `codegen: Unsupported` | 1 + marker-prefix ambiguity |
| `timespan_multi_group_literal_does_not_lex` | `typecheck: E0008, E0048, E0048, E0055` | 2 — trailing unit char dropped |
| `datetime_literal_does_not_lex` | `typecheck: E0008, E0008, E0036, E0048, E0055, E0146` | 3 — a capture naming another CLAIM |
| `geo_literal_parks_on_its_fold_body` | `codegen: Unsupported` | 4 — fold body not evaluable |

## Worked examples

### 1. Fault 1 — the optional capture, both ways

`Types.ck:347` claims:

```ck
impl Literal<Color> {
   const markers = [ Marker::Prefix("#") ]
   const pattern = `<rgb: hex{6}> <a: hex{2}>?`               // #RRGGBB or #RRGGBBAA
   fn from_literal(c: (| rgb: Int, a: Option<Int> |)) -> Color =
      Color(pack(c.rgb, match c.a { Some(v) -> v, None -> 0xFF }))
}
```

Both surface forms park, and this is the load-bearing observation: the `?` is a
property of the PATTERN, not of the lexeme, so the fault does not depend on
whether the optional group is actually present.

```ck
mod Main

fn main() -> Int {
  let c: Color = #FF0000;      // optional group ABSENT  -> codegen: Unsupported
  42
}
```

```ck
mod Main

fn main() -> Int {
  let c: Color = #FF0000AA;    // optional group PRESENT -> codegen: Unsupported
  42
}
```

Two cells, one fault, and the pair is what proves it is the pattern and not the
input.

### 2. Fault 1 at its widest — every group optional

`Types.ck:525`:

```ck
impl Literal<TimeSpan> {
   const markers = [ Marker::Suffix("s"), Marker::Suffix("m"), Marker::Suffix("h"), Marker::Suffix("ms") ]
   const pattern = `<h: digit+ 'h'>? <m: digit+ 'm'>? <s: digit+ 's'>? <ms: digit+ 'ms'>?`
   fn from_literal(d: (| h: Option<Int>, m: Option<Int>, s: Option<Int>, ms: Option<Int> |)) -> TimeSpan = …
}
```

```ck
mod Main

fn main() -> Int {
  let t: TimeSpan = 24s;       // codegen: Unsupported
  42
}
```

The extra observation in this cell: the lexeme `24s` is captured as **HOURS**.
So even once the record stops being `Unknown`, the group-assignment is wrong
and would fold to the wrong number — an under-cover fault sitting behind an
over-cover one.

`500ms` adds marker-prefix ambiguity on top: `Marker::Suffix("m")` is a prefix
of `Marker::Suffix("ms")`, and the shorter one wins.

### 3. Fault 2 — the trailing unit char

```ck
mod Main

fn main() -> Int {
  let t: TimeSpan = 2m13s;     // typecheck: E0008, E0048, E0048, E0055
  42
}
```

This is the spelling `Types.ck` names as the POINT of the format — "`133s`
never; `2m13s` yes". `inner_match` drops a capture's trailing unit char, so no
arrangement of the four groups covers it and the literal falls out of the lexer
into a parse cascade.

### 4. Fault 3 — a capture that names another claim

`Types.ck:544`:

```ck
impl Literal<DateTime> {
   const markers = [ Marker::Embedded("T") ]
   const pattern = `<d: Date> 'T' <t: Time> 'Z'`
   fn from_literal(x: (| d: Date, t: Time |)) -> DateTime = …
}
```

```ck
mod Main

fn main() -> Int {
  let d: DateTime = 2026-07-10T13:59:00Z;    // does not lex
  42
}
```

`DateTime` is the only claim in the roster whose captures are other CLAIMED
TYPES rather than character classes. A capture may reference a shipped `const`
sub-pattern; it may not reference another claim. Note the asymmetry this
creates: `Show<DateTime>` renders exactly this format, so the compiler can
PRINT a value it cannot READ.

### 5. Fault 4 — the fold body

`Types.ck:462`:

```ck
impl Literal<Geo> {
   const markers = [ Marker::Embedded("°") ]
   const pattern = `<lat: deg> '°' <latd: NS> ' ' <lon: deg> '°' <lond: EW>`
   fn from_literal(g: (| lat: Float, latd: Char, lon: Float, lond: Char |)) -> Geo =
      Geo((| signed(g.lat, g.latd), signed(g.lon, g.lond) |))
}
```

```ck
mod Main

fn main() -> Int {
  let g: Geo = 40.7128°N 74.0060°W;      // lexes, type-checks, body not evaluable
  42
}
```

The one claim in the roster whose pattern contains a SPACE, and the one that
gets furthest: it lexes and it type-checks. Only the fold body stops it.

## What one fix clears

**Make an optional capture synthesize `Option<T>` in the captures record
instead of poisoning it to `Unknown`.** That is debt #71 and it is four of the
seven cells — `Color` twice, `TimeSpan` twice.

Note the dependency: the synthesized field type is `Option<Int>` and the fold
body is `match c.a { Some(v) -> v, None -> 0xFF }`. That is a payload-carrying
union constructed and destructured — so **`problem_payload_layout.md` must land
first**, or debt #71 will fix the capture record and the cells will move from
`codegen: Unsupported` to `lower: PayloadLayout`.

The remaining three are one claim each, in ascending order of cost:

- `timespan_multi_group_literal_does_not_lex` — fix `inner_match` to keep the
  trailing unit char. Local, and it also corrects the `24s`-captured-as-hours
  mis-assignment.
- `geo_literal_parks_on_its_fold_body` — make a `from_literal` body over a
  named-tuple capture evaluable.
- `datetime_literal_does_not_lex` — let a capture reference another claim.
  The largest change: it makes claims compose, which is a design decision as
  much as an implementation one.
