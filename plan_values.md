# plan_values.md — first-class value types that cross every boundary

New work item (owner-requested 2026-07-07; slot into [plan.md](plan.md)'s work
order — see §"Ordering" below). **Goal:** make rich domain values — `Date`,
`Time`, `DateTime`, `Bool`, `Color`, `GeoCoord`, `Money`, `Tuple`, `Duration`, …
— *real root values*: constructible from a **manifest literal**, lowered to a
fixed frame layout, and able to (a) **cross a `fn` boundary** as a param / return
/ local / field / element and (b) **cross an actor boundary** as a serialized
message payload. Zero new keywords, zero new floor intrinsics — the ISA leaf
count does **not** grow.

## 1. The principle — a value type is a bounded, immutable POD

A "value type" is nothing exotic: it is a **bounded, immutable, pointer-free
record/`data`** ([[project_type_model]]). It is expressed with the five locked
declaration keywords ([[project_five_keyword_carve_up]]) — `record` / `data` —
**never a new keyword** and **never `newtype`** (`newtype` is reserved for the
irreducible floor, [[project_mutation_model]]). Its operations are CkLang in a
closed stdlib unit, **never compiler-invented** ([[project_stdlib_is_the_interface]]).
The floor stays pinned: no `Date`/`Money`/`Color` grain is ever a `= intrinsic`.

The reason these values do not cross boundaries **today** is a single ABI gap,
not a per-type problem — see §3. Fix that once and every value type below rides
it.

## 2. The catalog and its manifest shapes

Each requested type maps to a `record`/`data` shape (proposed — the *existence*
and role follow [types.md](docs/types.md#standard-stdlib-types); exact fields are
Claude synthesis pending owner ratification):

| Value type | Manifest form | Notes |
|---|---|---|
| `Bool` | primitive, one word | **already crosses** (an i64-shaped word, `value.rs:122`); the trivial done case — it just needs to be *named* a value type |
| `Color` | `record { r, g, b, a }` (4 channels) | literal `#RRGGBBAA` (§4); one-word *packed* storage is a layout optimization needing the bit-ops slice ([plan_primes.md](plan_primes.md) ratchet #2) |
| `Date` | **view over** an `Instant` word | calendar day fields projected from the machine word — see below |
| `Time` | **view over** an `Instant` word | wall-clock-of-day fields, projected — not a separate clock |
| `DateTime` | **view over** an `Instant` word | the composite calendar view (+ zone?) |
| `Duration` | already in [types.md](docs/types.md#standard-stdlib-types) (signed length of time) | reuse — do not duplicate; the machine word `Date`/`Time` arithmetic produces |
| `GeoCoord` | `record { lat: f64, lon: f64 }` | `f64` is the native repr for now (owner, §8) |
| `Money` | `record { amount: f64, currency: Currency }` where `Currency` is a `data` enum | `f64` native for now (owner: repr doesn't matter yet); exact minor-unit `Int` is a possible later refinement (float-money is a known correctness footgun) |
| `Tuple` | positional structural value `(\| A, B, … \|)` | delimiters **locked** `(\|` … `\|)` (owner, §4) |

**Calendar values are views over the machine-time words (LOCKED, owner
2026-07-07).** `types.md` locks `Instant` (a wall-clock *point*, `Time::now()`),
`MonoInstant` (monotonic elapsed), and `Duration` — the **machine** time values.
`Date` / `Time` / `DateTime` are **views** *over* those words: they project
calendar fields (year/month/day, hour/minute/second) out of an `Instant`, and
their arithmetic produces / consumes `Duration`. There is **one** clock and one
stored representation (the machine word); the calendar types are a presentation
layer on top, not a parallel time system. Field extraction is CkLang over the
word (helped by the bit-ops slice, §8).

## 3. The one enabling mechanism — POD values cross the frame

This is the real work; everything else is literals + stdlib + serialize riding on
it. Today the frame ABI is a **closed six-variant hand-enum**
(`ck_lower/src/layout.rs:42` — `Int` / `Str` / `Variant` / `ListPtr` / `Byte` /
`Closure`), and:

- `Byte` is explicitly **"never a frame word"** (`layout.rs:52-56`) — the exact
  reason `primes_actor` must fold each `U8` flag up to an `Int` to pass it (the
  bottleneck from the primes review);
- there is **no general record-as-frame-value** that can be a param, return,
  field, or list element.

**Generalize:** a *bounded POD type* lowers to a **fixed, ordered sequence of
scalar words** (`i64` / `i8` / pointer) — its layout is already computed by the
record-layout law (`plan_record_fields`) — and the ABI passes and returns it as
that sequence (Cranelift multi-value, exactly how `String` already crosses as its
`(ptr, len)` pair, generalized to *N* words). This closes three gaps at once:

1. **records / value types cross a `fn` boundary** (params, returns, locals,
   fields, elements) — uniform, no per-type code;
2. **`U8` crossing** falls out as the degenerate 1-byte-POD case — retiring the
   primes u8→Int fold ([plan_primes.md](plan_primes.md) §"why the value model is
   the ceiling");
3. **`Tuple` / anonymous positional records** become expressible (a Tuple is just
   an unnamed POD sequence).

The `ValueRepr` enum stops being a closed catalog of *blessed* shapes and becomes
*"a bounded sequence of scalar words, described by the layout law."*

## 4. Literals — the Literals slice, folded in

Each value type gets a **manifest literal** ([[project_literals_slice]]): a lexer
token, a parser production, and a lowering to the type's canonical constructor.
Manifest-typed throughout — the literal *names or implies* its type; there is no
new checking-mode inference ([[project_synthesis_only_inference]] holds:
synthesis-only, turbofish `::<T>` the universal pin). A literal whose type is
genuinely ambiguous is a **pin site** (`::<T>` / annotation), never a guess.

- `Bool` — `true` / `false` (done).
- `Color` — `#RRGGBBAA` (8 hex digits, RGBA). A **new** token: `0x…` already
  lexes as a hex *integer* (`02-lexer.md:103`); `#…` is distinct and lowers to the
  `Color` constructor.
- `Date` / `Time` / `DateTime` — literal syntax **open** (owner). Sketch:
  `2026-07-07` / `13:45:00` / `2026-07-07T13:45:00`; each lowers to the machine
  `Instant` word the calendar type views. Range/validity checked at lower time (an
  invalid literal is a compile error, not a runtime raise).
- `Money` — amount + currency; syntax **open** (e.g. `12.50 USD`).
- `GeoCoord` — a coordinate literal; syntax **open**.
- `Tuple` — `(| a, b |)` positional, delimiters **locked** (owner 2026-07-07). A
  **new** token pair `(|` / `|)` — chosen because no cleaner symbol is ready, and
  deliberately a *general structural-grouping* delimiter (positional aggregate)
  that will scale to further use cases later, not a Tuple-only form. A `Tuple` is
  the degenerate anonymous POD sequence (§3), projected positionally (`.0` / `.1`).

## 5. Send / serialize — free for POD, codec path for String-backed

A **pointer-free** value type serializes by **copying its fixed words**
([[project_send_is_serialize]]: serialize → transmit → deserialize; only `imm` +
tags/ActorIds cross — and these values *are* `imm`). This makes a POD value type
the **ideal message payload**: fixed size, no arena pointers, memcpy-serializable.
A **String-backed** value type (one that carries `String` content) uses the codec
serialize path ([plan_counter.md](plan_counter.md) MA4, `Bytes.ck`). Resource
handles still **never** cross ([types.md](docs/types.md#actor-bounded-resources),
locked) — value types are exactly the *portable* values that locked rule already
says *do* cross.

## 6. Bounded / no-GC fit (nothing new to enforce)

Every value type is **fixed-size by construction**, so bounded-everything
([[project_bounded_collections]]) holds automatically — a scalar value type needs
no max-size type-arg; one that embeds a collection simply carries that
collection's bound. It lives in the frame / actor arena with no heap indirection
except `String` content, so it adds **zero** GC pressure ([[project_no_gc]]).

## 7. stdlib home + operators

Each type is a **closed stdlib unit** ([[project_closed_modules]]); its operations
(`Money::add`, `Date::plus_days`, `Color::channel`, `GeoCoord::distance`) are
**CkLang**, not floor. Operators resolve to **declared traits** (`Add` / `Eq` /
`Ord`) per [[project_stdlib_is_the_interface]]; the compiler invents no method.
`==` is value-algebra structural equality over the POD words
([[project_type_vs_value_operators]]).

## 8. Dependencies & ordering

- **The ABI generalization (§3) is the enabling core** and lands independent of
  everything else — it *also* retires the primes u8-can't-cross bottleneck, so it
  earns its keep twice.
- **Bit-ops slice** ([plan_primes.md](plan_primes.md) ratchet #2) — wanted for
  `Color` hex packing and `DateTime` field extraction.
- **`f64` scalar values** (owner: the native repr for `GeoCoord`, `Money`, and
  the higher-level measures for now) — add `f64` to the scalar word kinds §3's ABI
  passes, so a float crosses the frame and serializes like any 8-byte word. This
  is part of the §3 core, not a separate epic.
- **Serialize for String-backed types** rides [plan_counter.md](plan_counter.md)
  MA4's `Bytes.ck` codec.
- **Position vs [plan.md](plan.md):** this is a **language-surface** item, not
  runtime-blocking, but it is squarely on the real-app path — the North Star MMO
  snake ([[project_north_star_mmo_snake]]) needs coordinates (`GeoCoord` /
  `Tuple` / a `Point`), tick `Time`, and per-snake `Color`. It slots **after** the
  runtime work order (#1–#4) or in parallel once §3's ABI core is in.

## 9. Gate / done-when

A corpus app that, **for each value type**: constructs it from a literal, passes
it **across a `fn` boundary**, **sends it to another actor** and reads it back
**byte-exact** (the `mailbox_ring` proof-chain pattern — a broken layout and a
lucky value break different checks). The **floor ISA leaf count is UNCHANGED**
(the `floor_isa.rs` gate stays green — no new intrinsic). Each value type lands
with its round-trip proof recorded.

## Sources

[docs/types.md](docs/types.md#standard-stdlib-types) (stdlib types, primitives —
tentative, *"Tuple literal syntax is open"*) · `ck_lower/src/layout.rs`
(`ValueRepr`, the frame ABI) · [plan_primes.md](plan_primes.md) (bit-ops +
u8-can't-cross) · [plan_counter.md](plan_counter.md) (serialize codec) ·
send-is-serialize + actor-bounded-resources locks.
