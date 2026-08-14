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
// the core ROOT units — `Floor.ck`, `Alloc.ck`, `Types.ck`, `LiteralDSL.ck`,
// `Prelude.ck`, `Operators.ck` — are always-linked and in scope unqualified, never
// imported. The stdlib (`Buffer`, `File`, `Test.ck`, …) lives one tier up, on this root.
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
//  freely interchangeable, so `1 + 1` resolves straight to `impl Add<i64, i64, i64>`.
// ═══════════════════════════════════════════════════════════════════════════

type Int   = i64
type Float = f64
type Size  = u16                    // the type-level bound on every collection
                                    // (`usize` now lives in Floor.ck — the root owns its widths)

// ── The scalar leaves — DECLARED at the floor (`Floor.ck`), not known by name ──
// The closed scalar set — `i8`…`i64`, `u8`…`u64`, `f8`…`f64`, `Bool`, `bit`,
// `byte`, `Char` — is DECLARED in `Floor.ck` as opaque leaf `newtype`s, each
// carrying its machine facts in a `{ size, signed, float }` attribute block
// (plan_values_02 §4a, slice_primitives.md). So every leaf has a real `TypeId` and
// is an ordinary `Ty::Nominal` — there is NO `Ty::Primitive`/`String` special case
// and NO by-name lowering. `Unit` (the one-value type) and `Nothing` (the stack-
// termination bottom) are the two remaining compiler-known atoms. The aliases below
// give the leaves familiar names; everything else is a `newtype`/`record`/`data`
// over them.

// ═══════════════════════════════════════════════════════════════════════════
//  Floor-facing types — `usize`, `Region`, `Handle`, `TickHandle` are declared in
//  `Floor.ck` (the root; it depends on nothing, so it owns its own machine types).
//  They are in scope here unqualified, like every other stdlib name. `Types.ck` does
//  NOT redeclare them — it USES them (e.g. `String`'s `(position, len)` rep below).
// ═══════════════════════════════════════════════════════════════════════════

// `Function<Ret>` — NOT declared, and NOT needed (owner decision, 2026-08-12).
// The declaration-form decision this slot was waiting on is made: the function
// type is spelled STRUCTURALLY,
// `Fn(T, U) -> R`, never as a generic over its return alone (a handler's
// PARAMETERS are half its contract — `Floor::tick`'s handler takes the captures
// the registration passed it).
//
// It is not a new type, only a new spelling. `ck_types::Ty::Fn` has always
// existed — it is what a bare function name synthesizes to in value position —
// and `arena_size/mod.rs:518` has always classified it
// `unsizable(path, "Fn", UnboundedReason::Opaque)`: no runtime representation,
// so no frame slot. It may be NAMED at a boundary and never stored; a record
// field of function type is refused at lowering, and a call THROUGH a
// function-typed value is refused at codegen (there is no closure conversion,
// and the no-fn-pointer lock says there will not be one). Both are pinned in
// `tests/capability/fn_type_as_record_field.cktest` and
// `fn_type_param_names_a_handler.cktest`.
//
// `Floor::tick`'s `handler: Fn(Region, Int) -> Int` is the one thing that needed
// it, and it needs exactly the safe half: the handler is INLINED at its
// registration site — a static site tag → direct call — never a stored pointer.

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
//
// The rep is SPELLED, not compiler-known-by-name (nothing is special): a `String`
// value is the two-word descriptor `(| position, len |)` — `position` is a byte
// offset into the actor region, `len` the live byte count. It lowers by the SAME
// generic value-type law as `Money`/`Color`/`Region`; there is no `resolve ==
// "String"` arm. `size` is the type-level CAPACITY bound (`len ≤ size`, the §2
// measure) — a phantom in the 2-word descriptor that governs the region extent
// `position` points into, exactly as `u16`'s width rides its name (slice_primitives).
newtype String<size: Size> = (| position: usize, len: usize |) composes Sized<String, size>, Equals, Ord, Show, Concat
type    String = String<64>          // bare `String` ≡ `String<64>` — LOCKED RULE (owner, 2026-07-11):
                                     // this same-name alias is MANDATORY. The name `String` resolves BY
                                     // ARITY — bare `String` → this default `String<64>`; `String<N>` →
                                     // the parameterized newtype. So `hint: String`, `Show -> String`,
                                     // and `Error.hint` are all `String<64>`. The resolver MUST carry a
                                     // same-name alias + parameterized newtype together; that IS the rule,
                                     // not a fixup to work around. Bounded-everything holds: 64 is a bound.
// The empty case carries the SAME descriptor, spelled again — a two-word
// `(| position, len |)` whose `len` is statically 0 — not a fieldless `record`.
// A `""` lowers to the same two-word string constant `"x"` does, so a zero-word
// shape was a fiction the size path had to cover with a carve-out that read
// `String`'s width for `EmptyString`. Spelling it here retires that carve-out.
newtype EmptyString = (| position: usize, len: usize |)     // the single inhabitant, `""`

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
//  model.md). `Error` is a TRAIT that CONTRIBUTES three fields (mixin, not
//  inheritance): a concrete error is `data X composes Error { … }`. The author
//  supplies `hint` (meaning); the compiler/runtime supply the rest (navigation).
//
//  A LOCATION IS A SPAN, and THE TRACE IS NOT A FIELD (ruling #46 (3),
//  plan_call_stack §2.3, landed 2026-08-14):
//
//   • `SourceLoc` is `(file, start, end)` — the triple the raise cell and the
//     meta wire already carry. Not a file NAME, not a line, not a column: the
//     reader holds the source and derives all three. No strings in the binary
//     — a name table is bytes in every shipped binary serving a path that must
//     never run, and span-only is what keeps the emit reproducible.
//   • `stacktrace: List<Frame, 64>` is DELETED. Its `64` was a magic capacity
//     (CLAUDE.md §1 rule 3): a fixed stdlib page cannot spell a PER-PROGRAM
//     derived bound, so the field could not be repaired where it stood. The
//     trail now lives in the raise cell as a Ring whose capacity IS the unit's
//     maximum call depth in frames, computed once by the compiler
//     (`ck_lower::raise_cell`). `Frame` stays: it is the shape of one block of
//     that Ring, and the shape the crash report reads back.
// ═══════════════════════════════════════════════════════════════════════════

trait Error {
   hint:       String                 // required — the non-empty trailing arg at construction
   site:       SourceLoc              // provided — compiler-injected raise-site span
   cause:      Error or NoCause       // provided — the in-scope handled error, else NoCause
}

// Supporting types (roster per docs/stdlib/type_err.md).
record NoCause {}                                    // zero-field sentinel for `cause`
record Frame      { fn_site: SourceLoc, call_site: SourceLoc } // one block of the crash trail
record SourceLoc  { file: u32, start: u32, end: u32 }          // a SPAN, resolved by the reader

// The bare `Error` `Assert::guard` raises on a failed predicate — never in any
// function's `or` surface (docs/stdlib/type_err.md).
record AssertViolation composes Error {}

// The catastrophic conditions — each an ordinary `Error`, no `Exception::*` family
// (removed 2026-05-28). Produced by `Panic::raise`, not returned.
record OutOfMemory   composes Error {}
record Unreachable   composes Error {}
record HardwareFault composes Error {}

// ═══════════════════════════════════════════════════════════════════════════
//  The Literal claim — a `newtype` claims its literal syntax by composing `Literal<T>`
//  and writing an `impl Literal<T>` block (FORM A: the claimed type is the trait
//  PARAMETER, like `Add<T>`/`Ord<T>`; ONE impl syntax, no `impl … for …`). The claim
//  vocabulary — `Marker`, `Pattern`, `Captures`, the `Literal<T>` trait — and the whole
//  bounded-regular pattern DSL (character classes, the closed grammar-form set, and the
//  capture-typing rule that gives `caps.name` its type) now live in **`LiteralDSL.ck`**,
//  their own root unit. `Types.ck` just WRITES the claims (`impl Literal<Color>`, …
//  below), in scope unqualified. The grammar is settled (LiteralDSL.ck, plan_literals §3).
// ═══════════════════════════════════════════════════════════════════════════

// ═══════════════════════════════════════════════════════════════════════════
//  World-types — money, colour, coordinates, units, time: the POINT of the value
//  law, machine-checked so the compiler proves they aren't confused. Each ships
//  COMPLETE — `newtype` + `Literal<T>` + trait impls.
//
//  NO BLANKET IMPLS. CkLang is specific: a tag-parameterised type like `Money<c>`
//  gets ONE concrete impl PER tag (`Money<USD>`, `Money<EUR>`, …), never a single
//  `impl Add<Money<c>, Money<c>, Money<c>>` covering all currencies. The language never guesses that a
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

// ── Literal fold helpers — the const-evaluable arithmetic the `from_literal`
//    folds call (plan_literals §5: capture fields + Prelude arithmetic +
//    const-folding `match`; NO loops, NO I/O). `pack` packs `#RRGGBB[AA]` into a
//    `u32` (the intlike→intlike §1.4 coercion narrows the i64 arithmetic to the
//    Color rep). `signed` applies the N/S/E/W sign to a degree. `days_from_civil`
//    is Howard Hinnant's branch-free civil→epoch day count — spelled with `match`
//    (surface `if` lowers to Unsupported, debt #64). ──
fn pack(rgb: Int, alpha: Int) -> u32 = {
   let packed = (rgb * 256) + alpha;
   packed::u32
}

fn signed(deg: Float, dir: Char) -> Float =
   match (dir::Int == 83) || (dir::Int == 87) { true -> 0.0 - deg, false -> deg }   // 'S'=83 'W'=87 → south/west negative

fn days_from_civil(y0: Int, m: Int, d: Int) -> Int = {
   let y   = match m <= 2 { true -> y0 - 1, false -> y0 };
   let era = (match y >= 0 { true -> y, false -> y - 399 }) / 400;
   let yoe = y - (era * 400);
   let mp  = match m > 2 { true -> m - 3, false -> m + 9 };
   let doy = ((((153 * mp) + 2) / 5) + d) - 1;
   let doe = ((((yoe * 365) + (yoe / 4)) - (yoe / 100)) + doy);
   ((era * 146097) + doe) - 719468
}

// ── Color — a packed RGBA `u32`, `#RRGGBB[AA]`. No arithmetic; ordered by value. ──
newtype Color = u32 composes Literal, Ord, Equals, Show

impl Literal<Color> {
   const markers = [ Marker::Prefix("#") ]
   const pattern = `<rgb: hex{6}> <a: hex{2}>?`               // #RRGGBB or #RRGGBBAA
   fn from_literal(c: (| rgb: Int, a: Option<Int> |)) -> Color =
      Color(pack(c.rgb, match c.a { Some(v) -> v, None -> 0xFF }))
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
   const markers = [ Marker::Prefix("$"), Marker::Suffix("USD") ]
   const pattern = `<whole: digit+ sep ','> '.' <cents: digit{2}>`     // $1,000.50
   fn from_literal(m: (| whole: Int, cents: Int |)) -> Money<USD> = Money((m.whole * 100) + m.cents)
}
impl Literal<Money<EUR>> {
   const markers = [ Marker::Prefix("€"), Marker::Suffix("EUR") ]
   const pattern = `<whole: digit+ sep '.'> ',' <cents: digit{2}>`     // €1.000,50
   fn from_literal(m: (| whole: Int, cents: Int |)) -> Money<EUR> = Money((m.whole * 100) + m.cents)
}

// Arithmetic — ONE concrete impl per currency (no blanket). USD and EUR carry
// identical bodies but are DISTINCT impls; `usd + eur` never type-checks — coherence
// has no row for the pair `[Money<USD>, Money<EUR>]`, and the widening is not written
// (unlike the numeric tower, cross-currency is `Convert`, never an implicit coerce —
// plan_coherence §1, keyed on the operand pair; plan_values_02 §4d).
impl Add<Money<USD>, Money<USD>, Money<USD>> { fn add(a: Money<USD>, b: Money<USD>) -> Money<USD> = Money(a.value + b.value) }
impl Add<Money<EUR>, Money<EUR>, Money<EUR>> { fn add(a: Money<EUR>, b: Money<EUR>) -> Money<EUR> = Money(a.value + b.value) }
impl Sub<Money<USD>, Money<USD>, Money<USD>> { fn sub(a: Money<USD>, b: Money<USD>) -> Money<USD> = Money(a.value - b.value) }
impl Sub<Money<EUR>, Money<EUR>, Money<EUR>> { fn sub(a: Money<EUR>, b: Money<EUR>) -> Money<EUR> = Money(a.value - b.value) }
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
   const markers = [ Marker::Embedded("°") ]
   const pattern = `<lat: deg> '°' <latd: NS> ' ' <lon: deg> '°' <lond: EW>`   // 40.7128°N 74.0060°W
   fn from_literal(g: (| lat: Float, latd: Char, lon: Float, lond: Char |)) -> Geo =
      Geo(signed(g.lat, g.latd), signed(g.lon, g.lond))
}
impl Equals<Geo> {
   fn equals(a: Geo, b: Geo)     -> Bool = a.value.lat == b.value.lat and a.value.lon == b.value.lon
   fn not_equals(a: Geo, b: Geo) -> Bool = !(a == b)
}
// impl Ord<Geo> — lexicographic (lat first, lon to break ties); CkLang over the
// `f64` `Ord`. impl Show<Geo> — `lat°N lon°W` format (plan_show). Both declared
// complete, bodies pending their dependency.

// ── Length — ROSTER STUB, deliberately not expanded. Length's unit set and
//    conversion factors are NOT owner-locked; writing per-unit impls now would be
//    inventing unlocked design. Lands complete with its OWN per-unit impls once the
//    owner locks the units + factors (plan_values_02 §4d).

// ═══════════════════════════════════════════════════════════════════════════
//  Temporal types (owner-locked 2026-07-10) — instants, dates, times, and the two
//  SPANS between them. Each is a `newtype` over one `i64`, so the machine sees a
//  single word (the value-type law). LOCKED REPRESENTATIONS (veto to change):
//
//    Date      = i64  days since 1970-01-01 (UTC civil date)
//    Time      = i64  nanoseconds since midnight (0 ≤ t < 86_400·10⁹)
//    DateTime  = i64  nanoseconds since the Unix epoch, UTC (timezone is a Show concern)
//    TimeSpan  = i64  nanoseconds, signed (Go's `time.Duration`; ±292-year range)
//    DateSpan  = i64  whole days, signed
//
//  The differences the owner named — the POINT of having two span types — produce a
//  DIFFERENT type than their operands:
//    Time     - Time     -> TimeSpan        DateTime - DateTime -> TimeSpan
//    Date     - Date     -> DateSpan
//  So `-` here binds to `Sub<A, B, R>` — the fully general binary-op trait (two
//  operand types, one output; owner-locked 2026-07-10, plan_traits §1a). The impls
//  below are in TARGET FORM; they register once slice 4 lands the `Op<A,B,R>` trait
//  defs — declared complete, never faked. The mixed instant±span impls
//  (`DateTime + TimeSpan -> DateTime`) fall out of the same generality.
// ═══════════════════════════════════════════════════════════════════════════

newtype TimeSpan = i64 composes Literal, Add, Sub, Ord, Equals, Show
newtype DateSpan = i64 composes Add, Sub, Ord, Equals, Show
newtype Date     = i64 composes Literal, Ord, Equals, Show
newtype Time     = i64 composes Literal, Ord, Equals, Show
newtype DateTime = i64 composes Literal, Ord, Equals, Show

// Duration literals — `24s`, `2m13s`, `1h30m`, `500ms` — parse to a TimeSpan, the
// exact Money/Geo mechanism (a `Literal` claim over the §3 backtick DSL). Unit
// letters are the trigger; each group is optional; the payload folds to nanoseconds.
impl Literal<TimeSpan> {
   const markers = [ Marker::Suffix("s"), Marker::Suffix("m"), Marker::Suffix("h"), Marker::Suffix("ms") ]
   const pattern = `<h: digit+ 'h'>? <m: digit+ 'm'>? <s: digit+ 's'>? <ms: digit+ 'ms'>?`
   fn from_literal(d: (| h: Option<Int>, m: Option<Int>, s: Option<Int>, ms: Option<Int> |)) -> TimeSpan =
      TimeSpan(
         ((((match d.h { Some(v) -> v, None -> 0 }) * 3600) + ((match d.m { Some(v) -> v, None -> 0 }) * 60)) + (match d.s { Some(v) -> v, None -> 0 })) * 1_000_000_000
            + ((match d.ms { Some(v) -> v, None -> 0 }) * 1_000_000))
}

// ISO-8601 literals for the civil types (backtick DSL, plan_literals §3). The
// civil→epoch fold `days_from_civil` (declared above) is a bounded, branch-free
// day-count, `match`-spelled and const-evaluable (slice 8c).
impl Literal<Date> {
   const markers = [ Marker::Embedded("-") ]
   const pattern = `<y: digit{4}> '-' <mo: digit{2}> '-' <d: digit{2}>`      // 2026-07-10
   fn from_literal(x: (| y: Int, mo: Int, d: Int |)) -> Date =
      Date(days_from_civil(x.y, x.mo, x.d))
}
impl Literal<Time> {
   const markers = [ Marker::Embedded(":") ]
   const pattern = `<h: digit{2}> ':' <mi: digit{2}> ':' <s: digit{2}>`     // 13:59:00
   fn from_literal(x: (| h: Int, mi: Int, s: Int |)) -> Time =
      Time((((x.h * 60) + x.mi) * 60 + x.s) * 1_000_000_000)
}
impl Literal<DateTime> {
   const markers = [ Marker::Embedded("T") ]
   const pattern = `<d: Date> 'T' <t: Time> 'Z'`                             // 2026-07-10T13:59:00Z
   fn from_literal(x: (| d: Date, t: Time |)) -> DateTime =
      DateTime(((x.d.value * 86_400) * 1_000_000_000) + x.t.value)
}

// Ordering & equality — every temporal type orders by its i64 rep, delegating to the
// `i64` impls (the Color/Money pattern). Spelled per type (manifest, no blanket).
impl Ord<TimeSpan> { fn lt(a: TimeSpan, b: TimeSpan) -> Bool = a.value < b.value   fn le(a: TimeSpan, b: TimeSpan) -> Bool = a.value <= b.value   fn gt(a: TimeSpan, b: TimeSpan) -> Bool = a.value > b.value   fn ge(a: TimeSpan, b: TimeSpan) -> Bool = a.value >= b.value }
impl Ord<DateSpan> { fn lt(a: DateSpan, b: DateSpan) -> Bool = a.value < b.value   fn le(a: DateSpan, b: DateSpan) -> Bool = a.value <= b.value   fn gt(a: DateSpan, b: DateSpan) -> Bool = a.value > b.value   fn ge(a: DateSpan, b: DateSpan) -> Bool = a.value >= b.value }
impl Ord<Date>         { fn lt(a: Date, b: Date) -> Bool = a.value < b.value   fn le(a: Date, b: Date) -> Bool = a.value <= b.value   fn gt(a: Date, b: Date) -> Bool = a.value > b.value   fn ge(a: Date, b: Date) -> Bool = a.value >= b.value }
impl Ord<Time>         { fn lt(a: Time, b: Time) -> Bool = a.value < b.value   fn le(a: Time, b: Time) -> Bool = a.value <= b.value   fn gt(a: Time, b: Time) -> Bool = a.value > b.value   fn ge(a: Time, b: Time) -> Bool = a.value >= b.value }
impl Ord<DateTime> { fn lt(a: DateTime, b: DateTime) -> Bool = a.value < b.value   fn le(a: DateTime, b: DateTime) -> Bool = a.value <= b.value   fn gt(a: DateTime, b: DateTime) -> Bool = a.value > b.value   fn ge(a: DateTime, b: DateTime) -> Bool = a.value >= b.value }
impl Equals<TimeSpan> { fn equals(a: TimeSpan, b: TimeSpan) -> Bool = a.value == b.value   fn not_equals(a: TimeSpan, b: TimeSpan) -> Bool = a.value != b.value }
impl Equals<DateSpan> { fn equals(a: DateSpan, b: DateSpan) -> Bool = a.value == b.value   fn not_equals(a: DateSpan, b: DateSpan) -> Bool = a.value != b.value }
impl Equals<Date>         { fn equals(a: Date, b: Date) -> Bool = a.value == b.value   fn not_equals(a: Date, b: Date) -> Bool = a.value != b.value }
impl Equals<Time>         { fn equals(a: Time, b: Time) -> Bool = a.value == b.value   fn not_equals(a: Time, b: Time) -> Bool = a.value != b.value }
impl Equals<DateTime> { fn equals(a: DateTime, b: DateTime) -> Bool = a.value == b.value   fn not_equals(a: DateTime, b: DateTime) -> Bool = a.value != b.value }

// Span arithmetic — a span ± a span is a span. `Add<A,B,R>`/`Sub<A,B,R>` form.
impl Add<TimeSpan, TimeSpan, TimeSpan> { fn add(a: TimeSpan, b: TimeSpan) -> TimeSpan = TimeSpan(a.value + b.value) }
impl Sub<TimeSpan, TimeSpan, TimeSpan> { fn sub(a: TimeSpan, b: TimeSpan) -> TimeSpan = TimeSpan(a.value - b.value) }
impl Add<DateSpan, DateSpan, DateSpan> { fn add(a: DateSpan, b: DateSpan) -> DateSpan = DateSpan(a.value + b.value) }
impl Sub<DateSpan, DateSpan, DateSpan> { fn sub(a: DateSpan, b: DateSpan) -> DateSpan = DateSpan(a.value - b.value) }

// The DIFFERENCE impls — output type ≠ operand type, the reason the span types exist.
impl Sub<Time, Time, TimeSpan>         { fn sub(a: Time, b: Time)         -> TimeSpan = TimeSpan(a.value - b.value) }
impl Sub<DateTime, DateTime, TimeSpan> { fn sub(a: DateTime, b: DateTime) -> TimeSpan = TimeSpan(a.value - b.value) }
impl Sub<Date, Date, DateSpan>         { fn sub(a: Date, b: Date)         -> DateSpan = DateSpan(a.value - b.value) }

// The mixed instant ± span impls — fall out of `Op<A,B,R>` (a shifted instant/date).
impl Add<DateTime, TimeSpan, DateTime> { fn add(a: DateTime, b: TimeSpan) -> DateTime = DateTime(a.value + b.value) }
impl Sub<DateTime, TimeSpan, DateTime> { fn sub(a: DateTime, b: TimeSpan) -> DateTime = DateTime(a.value - b.value) }
impl Add<Date, DateSpan, Date>         { fn add(a: Date, b: DateSpan)     -> Date     = Date(a.value + b.value) }
impl Sub<Date, DateSpan, Date>         { fn sub(a: Date, b: DateSpan)     -> Date     = Date(a.value - b.value) }

// Standard TimeSpan methods (roster — signatures locked, surface pending). These are
// the ordinary constructors/accessors a duration needs; they land once the method /
// associated-function surface for a `newtype` is confirmed (they are pure `i64`
// arithmetic over `.value`, no new machinery):
//   TimeSpan.seconds(n) / .minutes(n) / .hours(n) / .millis(n)   — constructors
//   span.as_seconds() / .as_millis() / .as_nanos()               — extractors (truncating)
//   span.abs() -> TimeSpan   span.negate() -> TimeSpan            — sign ops
// impl Show<TimeSpan|Date|Time|DateTime|DateSpan> — canonical text (duration `2m13s`,
// ISO for the civil types); bodies are CkLang over the arena, land with plan_show.
