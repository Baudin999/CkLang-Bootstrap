// Types.ck — the type tier: every type the language ships is DECLARED here, in
// CkLang. The compiler holds NO built-in `String`, no hidden `List`, no `Color`
// table, no `Error` struct baked into Rust. This file IS the type roster. The
// compiler learns each type by compiling this file, exactly as it learns a user's
// `newtype` — "nothing is special" (CLAUDE.md), applied to the whole stdlib.
//
// The split (owner decision, 2026-07-10): `Types.ck` declares WHAT EXISTS — the
// scalar aliases, the base value types, the base `data`, the `Error` tier, and the
// real-world value-types. `Prelude.ck` declares the BEHAVIOUR (the operator traits
// and their Primitive impls). `Operators.ck` declares the operator SYMBOLS. These
// four core units — `Floor.ck`, `Types.ck`, `Prelude.ck`, `Operators.ck` — plus
// `Memory.ck` / `Test.ck` are always-linked stdlib units, in scope unqualified,
// never imported.
//
// TWO CONVENTIONS, stated once and used everywhere below:
//
//   • A `newtype N = R` is CONSTRUCTED `N(r)` and its representation is READ as
//     `v.value : R`. So `Money(0)` builds one and `m.value` is its `i64`. This is
//     the one accessor a world-type impl uses to reach its rep; there is no other.
//
//   • A world-type ships COMPLETE: its `newtype`, its `Literal` claim (the literal
//     syntax, plan_literals.md), AND its trait impls (`Add`/`Ord`/`Equals`/`Show`/
//     `Convert`). Operator support then needs ZERO edit to `Operators.ck` — an
//     operator is blind to concrete types (plan_operators §3a): declare `impl
//     Add<Money<c>>` and `+` works on `Money` with no operator change. The impls
//     below reach the machine only through the `Prelude.ck` traits — never a Floor
//     leaf directly (that is Prelude's job), never an `intrinsic` (that is Floor's).
//
// Manifest and repetitive ON PURPOSE, like Prelude.ck: every type and every impl
// is spelled out. Where a body needs a value type that lands in a later slice
// (Show's itoa/dtoa → plan_show; a currency rate → the app), the trait is DECLARED
// and the impl noted pending — never faked.
//
// Target-state: lands with plan_values_02 Steps 5–6 (`String<N>` + the world-type
// literal pipeline) and the traits/operators slices (plan.md slices 4–5).

mod Types

// ═══════════════════════════════════════════════════════════════════════════
//  Scalar aliases — familiar names, zero new identity (`type` is alias-only).
//  `Int`/`Float` exist so a learner has something familiar; each IS its target,
//  freely interchangeable, so `1 + 1` resolves straight to `impl Add<i64>`.
// ═══════════════════════════════════════════════════════════════════════════

type Int   = i64
type Float = f64
type Size  = u16                    // the type-level bound on every collection

// ── Compiler-known primitives (NOT declared here) ──
// The closed scalar set lowering selects by name (plan_values_02 §4a) is the floor
// of the type system and is known to the compiler directly: `Bool`, `bit`, `Char`,
// `i8`…`i64`, `u8`…`u64`, `f8`…`f64`, plus `Unit` (the one-value type) and
// `Nothing` (the stack-termination bottom). They need no CkLang declaration — they
// ARE the leaves everything else is built from. Everything below is a `newtype` /
// `record` / `data` over them.

// ═══════════════════════════════════════════════════════════════════════════
//  The bound spine — every collection carries its maximum size at the type level
//  (docs/types.md "Collections carry a maximum size"). `Sized` pins the bound as
//  both a type-identity slot and a readable field; `Collection` adds the length.
// ═══════════════════════════════════════════════════════════════════════════

trait Sized<T, size: Size> {
   fn size_of(c: T) -> Size            // = size, by construction (the named param)
}

trait Collection<T, size: Size> composes Sized<T, size> {
   fn len(c: T) -> usize               // the live count, always ≤ size
}

// ═══════════════════════════════════════════════════════════════════════════
//  Base value types — `String`/`List`/`Map`/`Set` are `newtype`s, not built-ins.
//  Each carries its `size` bound (the named-lowercase parameter) and composes the
//  behaviour traits it supports. Reps follow the value-type law (plan_values_02
//  §4a): a `String` is a two-word `(position, len)` offset into the actor region.
// ═══════════════════════════════════════════════════════════════════════════

// Text is a value with structure, never `char[]`. `String` is STRUCTURALLY
// NON-EMPTY (≥1 char); the empty case is its own type `EmptyString` (docs/types.md
// "The String and EmptyString types"). `""` self-types to `EmptyString`, `"x"` to
// `String`. `String` composes `Concat` (`++`), never `Add` (`+` is purely numeric).
newtype String<size: Size> composes Equals, Ord, Show, Concat
record  EmptyString {}                                      // the single inhabitant, `""`

// The homogeneous, bounded sequence. `List` composes `Concat` (`++`, list append),
// never `Add`. The empty former `[]` is `List.Empty<T>` (plan_values_02 §2a).
newtype List<T, size: Size>   composes Collection<T, size>, Equals, Ord, Show, Concat

// The bounded key→value map and the bounded set. `Map` has no ordering (its keys
// do, but the map is unordered); `Set` likewise.
newtype Map<K, V, size: Size> composes Collection<V, size>, Equals, Show
newtype Set<T, size: Size>    composes Collection<T, size>, Equals, Show

// `Tuple` is the positional, HETEROGENEOUS product — `(| 1, "hi", true |)` is
// `Tuple<Int, String<8>, Bool>` (plan_values_02 §2a). It is variadic-arity, so it
// is the compiler-known structural product (an unnamed `record` over its ordered
// fields), not a fixed `newtype` decl — its lowering is the generic value-type law.

// `Bytes` — the immutable byte sequence (docs/types.md). Its role is under review:
// plan_intrinsics §3 condemns the `Bytes::of_str`/`str_len` word-selectors as
// non-1:1, to be re-expressed as CkLang over `String` in the prelude/String slice.
// Declared here once that re-expression settles; not faked ahead of it.

// ═══════════════════════════════════════════════════════════════════════════
//  Base `data` — the one nullable. There is NO `Result`/`Either`/`Err<T>` wrapper
//  (errors are data, returned in an `or`-union — §Error below); `Option` is the
//  ordinary "maybe a value", never an error envelope (docs/types.md "Generics").
// ═══════════════════════════════════════════════════════════════════════════

data Option<T> {
   None,
   Some(T),
}

// ═══════════════════════════════════════════════════════════════════════════
//  The Error tier — an error is DATA, never a wrapper (decisions-error-and-type-
//  model.md). `Error` is a TRAIT that CONTRIBUTES four fields (mixin, not
//  inheritance): a concrete error is `data X composes Error { … }`. The author
//  supplies `hint` (meaning); the compiler/runtime supply the rest (navigation).
// ═══════════════════════════════════════════════════════════════════════════

trait Error {
   hint:       String                 // required — the non-empty trailing arg at construction
   site:       SourceLoc              // provided — compiler-injected file:line:col
   stacktrace: List<Frame, 64>        // provided — runtime snapshot AT CREATION (bound: 64 frames)
   cause:      Error or NoCause       // provided — the in-scope handled error, else NoCause
}

// Supporting types (roster per docs/stdlib/type_err.md; the full field shapes of
// `Frame`/`SourceLoc` settle with the stdlib design phase — declared here so the
// `Error` header type-checks, refined there).
record NoCause {}                                    // zero-field sentinel for `cause`
record Frame      { fn_name: String, site: SourceLoc }   // one element of a stacktrace
record SourceLoc  { file: String, line: u32, col: u32 }  // compiler-injected creation site

// The bare `Error` `Assert::guard` raises on a failed predicate — never in any
// function's `or` surface (docs/stdlib/type_err.md).
record AssertViolation composes Error {}

// The catastrophic conditions — each an ordinary `Error`, no `Exception::*` family
// (removed 2026-05-28). Produced by `Panic::raise`, not returned.
record OutOfMemory   composes Error {}
record Unreachable   composes Error {}
record HardwareFault composes Error {}

// ═══════════════════════════════════════════════════════════════════════════
//  The Literal claim — a `newtype` claims its literal syntax by implementing
//  `Literal<T>`. FORM A: the CLAIMED type is the trait's parameter, exactly like
//  `Add<T>` / `Ord<T>` — there is NO `impl Literal for T` form. The marker spelling
//  and the pattern DSL are the OPEN forks of plan_literals §3; `Marker` / `Pattern`
//  / `Captures` are the roster slots here, refined when that grammar is ratified.
// ═══════════════════════════════════════════════════════════════════════════

data    Marker   { Prefix(String), Suffix(String), Embedded(String) }   // a positioned trigger
newtype Pattern  = String     // bounded-regular grammar source (the backtick DSL, plan_literals §3)
newtype Captures = String     // named captures from one match — exact shape pending §3

trait Literal<T> {
   const markers: List<Marker, 4>          // ≥1 lexically-unambiguous triggers
   const pattern: Pattern                  // the payload grammar (bounded regular)
   fn    from_literal(caps: Captures) -> T // captures → representation; const-evaluable
}

// ═══════════════════════════════════════════════════════════════════════════
//  World-types — money, colour, coordinates, units, time: the POINT of the value
//  law, machine-checked so the compiler proves they aren't confused. Each ships
//  COMPLETE — `newtype` + `Literal<T>` + trait impls.
//
//  NO BLANKET IMPLS. CkLang is specific: a tag-parameterised type like `Money<c>`
//  gets ONE concrete impl PER tag (`Money<USD>`, `Money<EUR>`, …), never a single
//  `impl Add<Money<c>>` covering all currencies. The language never guesses that a
//  family is uniform — you write each member. (This is why the forms below are
//  expanded per tag, and why unlocked rosters — Length's units, the temporal reps —
//  are stubs, not invented tag-sweeps.)
// ═══════════════════════════════════════════════════════════════════════════

// The currency tags — a CLOSED set, and that closure IS the safety. Because
// `Currency` is a `data` sum, `Money<currency: Currency>` admits ONLY its variants:
// `Money<ZZZ>` is a compile error (no such variant). An OPEN tag —
// `Money<currency: String<3>>` — would instead type-check `Money<"ZZZ">`, a nonsense
// currency the compiler could not reject. So the tag is `Money<USD>` (a `Currency`
// variant), never `Money<"USD">` (a bare string that would let any 3 letters in).
// Two are locked (USD/EUR, plan_literals §4); add GBP/JPY/… here, each with its OWN
// concrete impls below — no blanket shortcut.
data Currency { USD, EUR }

// ── Color — a packed RGBA `u32`, `#RRGGBB[AA]`. No arithmetic; ordered by value. ──
newtype Color = u32 composes Literal, Ord, Equals, Show

impl Literal<Color> {
   const markers = [ Prefix("#") ]
   const pattern = `<rgb: hex{6}> <a: hex{2}>?`               // #RRGGBB or #RRGGBBAA
   fn from_literal(c) = Color(pack(c.rgb, c.a ?? 0xFF))
}
impl Ord<Color> {
   fn lt(a: Color, b: Color) -> Bool = a.value <  b.value     // delegate to the u32 impl
   fn le(a: Color, b: Color) -> Bool = a.value <= b.value
   fn gt(a: Color, b: Color) -> Bool = a.value >  b.value
   fn ge(a: Color, b: Color) -> Bool = a.value >= b.value
}
impl Equals<Color> {
   fn equals(a: Color, b: Color)     -> Bool = a.value == b.value
   fn not_equals(a: Color, b: Color) -> Bool = a.value != b.value
}
// impl Show<Color> — hex format `#RRGGBBAA`; body is CkLang over the arena, lands
// with plan_show (needs the itoa/hex writer). Declared complete, body pending.

// ── Money<c> — `i64` minor units, currency in the type. Dual markers per currency
//    (plan_literals §4). Arithmetic stays within one currency; cross-currency is
//    `Convert`, never a coercion (explicit — that IS the safety). ──
newtype Money<currency: Currency> = i64 composes Literal, Add, Sub, Ord, Equals, Show, Convert

impl Literal<Money<USD>> {
   const markers = [ Prefix("$"), Suffix("USD") ]
   const pattern = `<whole: digit+ sep ','> '.' <cents: digit{2}>`     // $1,000.50
   fn from_literal(m) = Money(m.whole * 100 + m.cents)
}
impl Literal<Money<EUR>> {
   const markers = [ Prefix("€"), Suffix("EUR") ]
   const pattern = `<whole: digit+ sep '.'> ',' <cents: digit{2}>`     // €1.000,50
   fn from_literal(m) = Money(m.whole * 100 + m.cents)
}

// Arithmetic — ONE concrete impl per currency (no blanket). USD and EUR carry
// identical bodies but are DISTINCT impls; `usd + eur` never type-checks — they are
// different types, so there is no single `T` (plan_operators §3a, strict-in).
impl Add<Money<USD>> { fn add(a: Money<USD>, b: Money<USD>) -> Money<USD> = Money(a.value + b.value) }
impl Add<Money<EUR>> { fn add(a: Money<EUR>, b: Money<EUR>) -> Money<EUR> = Money(a.value + b.value) }
impl Sub<Money<USD>> { fn sub(a: Money<USD>, b: Money<USD>) -> Money<USD> = Money(a.value - b.value) }
impl Sub<Money<EUR>> { fn sub(a: Money<EUR>, b: Money<EUR>) -> Money<EUR> = Money(a.value - b.value) }
impl Ord<Money<USD>> {
   fn lt(a: Money<USD>, b: Money<USD>) -> Bool = a.value <  b.value
   fn le(a: Money<USD>, b: Money<USD>) -> Bool = a.value <= b.value
   fn gt(a: Money<USD>, b: Money<USD>) -> Bool = a.value >  b.value
   fn ge(a: Money<USD>, b: Money<USD>) -> Bool = a.value >= b.value
}
impl Ord<Money<EUR>> {
   fn lt(a: Money<EUR>, b: Money<EUR>) -> Bool = a.value <  b.value
   fn le(a: Money<EUR>, b: Money<EUR>) -> Bool = a.value <= b.value
   fn gt(a: Money<EUR>, b: Money<EUR>) -> Bool = a.value >  b.value
   fn ge(a: Money<EUR>, b: Money<EUR>) -> Bool = a.value >= b.value
}
impl Equals<Money<USD>> {
   fn equals(a: Money<USD>, b: Money<USD>)     -> Bool = a.value == b.value
   fn not_equals(a: Money<USD>, b: Money<USD>) -> Bool = a.value != b.value
}
impl Equals<Money<EUR>> {
   fn equals(a: Money<EUR>, b: Money<EUR>)     -> Bool = a.value == b.value
   fn not_equals(a: Money<EUR>, b: Money<EUR>) -> Bool = a.value != b.value
}
// impl Convert<Money<USD>, Money<EUR>> (and the reverse) — rate-based arithmetic,
// NOT the `::T` coercion path (plan_values_02 §4d); the rate is app-supplied, so the
// impl lands where the rate lives. impl Show<Money<USD>> / <Money<EUR>> — per
// currency, land with plan_show. Both declared complete, bodies pending.

// ── Geo — a `(lat, lon)` pair of `f64`. `°` + N/S/E/W is the marker (plan_literals
//    §4). Ordered lexicographically (lat, then lon). ──
newtype Geo = (| lat: f64, lon: f64 |) composes Literal, Ord, Equals, Show

impl Literal<Geo> {
   const markers = [ Embedded("°") ]
   const pattern = `<lat: deg> '°' <latd: NS> ' ' <lon: deg> '°' <lond: EW>`   // 40.7128°N 74.0060°W
   fn from_literal(g) = Geo(signed(g.lat, g.latd), signed(g.lon, g.lond))
}
impl Equals<Geo> {
   fn equals(a: Geo, b: Geo)     -> Bool = a.value.lat == b.value.lat and a.value.lon == b.value.lon
   fn not_equals(a: Geo, b: Geo) -> Bool = !(a == b)
}
// impl Ord<Geo> — lexicographic (lat first, lon to break ties); CkLang over the
// `f64` `Ord`. impl Show<Geo> — `lat°N lon°W` format (plan_show). Both declared
// complete, bodies pending their dependency.

// ── Length, Date / Time / DateTime — ROSTER STUBS, deliberately not expanded.
//    Length's unit set and conversion factors, and the temporal representation +
//    literal syntax, are NOT owner-locked. Writing per-unit / per-tag impls now
//    would be inventing unlocked design — as forbidden here as a blanket impl. Each
//    lands complete, with its OWN concrete impls per tag (the `Money` pattern above),
//    once the owner locks the unit set + factors (`Length`) and the temporal model
//    (`Date`/`Time`/`DateTime`) — plan_values_02 §4d, "as the owner designs them".
