// Types.ck — the type tier's live base (grows toward the root `Types.ck` spec).
//
// This is the loader-live SEED of the root `Types.ck` (repo root — the authored
// spec). Landed incrementally: the primitives slice added the scalar aliases (the
// `Ty::Primitive` collapse needs `Int`/`Float`/`Size` to resolve as ordinary
// declared names); the values slice (V4) adds the base value-type roster —
// `String`/`EmptyString`/`List`/`Map`/`Set` — so the `Ty::String`/`Ty::EmptyString`
// variant collapse has real declared names to resolve against.
//
// Each alias is fully TRANSPARENT (the one generic alias law,
// `ck_resolve::alloc_item`): `Int` IS `i64` — the same `TypeId`, the same type,
// everywhere. `usize` is a Floor scalar alias (Floor.ckh), in scope unqualified
// here via the well-known-scalar registry, so the `String` rep resolves.
//
// The values-V4 OWNED DIVERGENCE (composes clauses trimmed until the traits
// slice landed) is CLOSED: the clauses below spell the authored root spec in
// full — the `Sized`/`Collection` spine plus the behaviour traits, which bind
// unqualified from `mod Prelude` (pinned 2026-08-15, tests/capability). The
// reps and the bounds are real. The rest of the root roster (the `Error` tier,
// the world value-types + their literal pipeline) is a later slice's; nothing
// here is deleted by it.

mod Types

// ── Scalar aliases — familiar names, zero new identity (`type` is alias-only) ──
type Int   = i64
type Float = f64
type Size  = u16                     // the type-level bound on every collection

// ═══════════════════════════════════════════════════════════════════════════
//  The bound spine — every collection carries its maximum size at the type level
//  (docs/types.md "Collections carry a maximum size"). `Sized` pins the bound as
//  both a type-identity slot and a readable field; `Collection` adds the length.
//  (traits T-2: the traits tier lands ahead of the world value-types, which are a
//  later slice's — plan.md slice 8.)
// ═══════════════════════════════════════════════════════════════════════════

trait Sized<T, size: Size> {
   fn size_of(c: T) -> Size            // = size, by construction (the named param)
}

trait Collection<T, size: Size> composes Sized<T, size> {
   fn len(c: T) -> usize               // the live count, always ≤ size
}

// ── Base value types — `String`/`List`/`Map`/`Set` are `newtype`s, not built-ins ──
// `String` is STRUCTURALLY NON-EMPTY; the empty case is its own type `EmptyString`.
// The rep is SPELLED, not compiler-known-by-name (nothing is special): a `String`
// value is the two-word descriptor `(| position, len |)` — `position` a byte offset
// into the actor region, `len` the live byte count. `size` is the type-level
// CAPACITY bound (`len ≤ size`). It lowers by the SAME generic value-type law as
// every POD `newtype`; there is no `resolve == "String"` arm.
//
// Each composes the behaviour traits it supports. The behaviour traits (`Equals`/
// `Ord`/`Show`/`Concat`) live in `Prelude.ck` (`mod Prelude`) and bind
// UNQUALIFIED — the composes probe is the compilation-global trait roster, not
// per-module scope (pinned 2026-08-15:
// composes_resolves_a_prelude_trait_unqualified,
// an_unknown_composes_trait_name_refuses). Authored toward the root spec;
// nothing here fakes a row.
newtype String<size: Size> = (| position: usize, len: usize |) composes Sized<String, size>, Equals, Ord, Show, Concat
type    String = String<64>          // bare `String` ≡ `String<64>` — LOCKED same-name
                                     // alias (owner, 2026-07-11): the name resolves BY
                                     // ARITY — bare `String` → this default `String<64>`,
                                     // `String<N>` → the parameterized newtype.
// `EmptyString` is the SAME descriptor, spelled again — a `(| position, len |)`
// pair whose `len` is statically 0. It is not a fieldless `record`: a `""` value
// lowers to the same two-word string constant every other literal does, so a
// zero-word shape was a fiction the size path had to paper over with a
// String-reads-EmptyString's-width carve-out. Spelling the representation here
// retires that carve-out — the width comes off this line, by the one
// declaration-read law, exactly as `String`'s and `List`'s do.
newtype EmptyString = (| position: usize, len: usize |)   // the single inhabitant, `""`

// The homogeneous, bounded sequence; the bounded key→value map; the bounded set.
// L0 — `List` carries the SAME two-word descriptor `String` does, one line
// above: `(| position, len |)`, a bounded immutable POD. This line is not
// documentation of a shape the compiler knows elsewhere; it IS the shape. Both
// declarations are read by one resolver into one row, so a list value and a
// string value are two words for the same reason, and neither type is named
// anywhere in the decision.
//
// Before it, `List` spelled no representation at all and the compiler fell back
// to a bare buffer-pointer word — which is why `len` had nothing to return, why
// an index past the written length read a slot nobody wrote, and why
// `[v, ..rest]` could not be built (a spread must copy `rest`'s elements and
// there was no count to copy). Three symptoms of one absent word.
//
// Nothing about a list is special: it is a value type, so it lowers by the same
// generic law as `String`, `Color`, `Money` and every other POD `newtype`. The
// element type `T` and the bound `size` are compile-time only — they fix the
// STRIDE and the reservation, never the two words a list value occupies.
newtype List<T, size: Size> = (| position: usize, len: usize |) composes Collection<T, size>, Equals, Ord, Show, Concat
newtype Map<K, V, size: Size> composes Collection<V, size>, Equals, Show
newtype Set<T, size: Size>    composes Collection<T, size>, Equals, Show

// ═══════════════════════════════════════════════════════════════════════════
//  Base `data` — the one nullable. There is NO `Result`/`Either`/`Err<T>` wrapper
//  (errors are data, returned in an `or`-union); `Option` is the ordinary "maybe a
//  value", never an error envelope (docs/types.md "Generics").
// ═══════════════════════════════════════════════════════════════════════════

data Option<T> {
   None,
   Some(T),
}

// ═══════════════════════════════════════════════════════════════════════════
//  The Error tier — an error is DATA, never a wrapper. `Error` is a TRAIT that
//  CONTRIBUTES three fields (mixin): a concrete error is `data X composes Error {…}`.
//  The author supplies `hint`; the compiler/runtime supply the rest.
//
//  A LOCATION IS A SPAN (ruling #46 (3), plan_call_stack §2.3). `SourceLoc` is
//  `(file, start, end)` — the same triple the raise cell and the meta wire
//  already carry — and never a file NAME, a line or a column: the reader holds
//  the source and derives all three. No strings in the binary; a name table is
//  bytes in every shipped binary serving a path that must never run.
//
//  THE TRACE IS NOT A FIELD HERE. `stacktrace: List<Frame, 64>` was deleted in
//  the same ruling: a fixed stdlib page cannot spell a PER-PROGRAM derived
//  bound, so its `64` was a magic capacity (CLAUDE.md §1 rule 3) — it proved
//  nothing and moved the crash. The trail lives in the raise cell, as a Ring
//  whose capacity IS the program's maximum call depth in frames, computed once
//  by the compiler (`ck_lower::raise_cell`). `Frame` stays: it is the shape of
//  one block of that Ring, and the shape the report reads back.
// ═══════════════════════════════════════════════════════════════════════════

trait Error {
   hint:       String                 // required — the non-empty trailing arg at construction
   site:       SourceLoc              // provided — compiler-injected raise-site span
   cause:      Error or NoCause       // provided — the in-scope handled error, else NoCause
}

record NoCause {}                                            // zero-field sentinel for `cause`
record Frame      { fn_site: SourceLoc, call_site: SourceLoc } // one block of the crash trail
record SourceLoc  { file: u32, start: u32, end: u32 }          // a SPAN, resolved by the reader

record AssertViolation composes Error {}                 // raised on a failed predicate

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
//  its `newtype` + trait impls (`Ord`/`Equals`/`Add`/`Sub`) here, LIVE.
//
//  NO BLANKET IMPLS. CkLang is specific: a tag-parameterised type like `Money<c>`
//  gets ONE concrete impl PER tag (`Money<USD>`, `Money<EUR>`, …), never a single
//  `impl Add<Money<c>, Money<c>, Money<c>>` covering all currencies. The language never guesses that a
//  family is uniform — you write each member. (This is why the forms below are
//  expanded per tag, and why unlocked rosters — Length's units, the temporal reps —
//  are stubs, not invented tag-sweeps.)
//
//  The `impl Literal<T>` CLAIMS are LIVE (slice 8c). Each claim's `from_literal`
//  param record is reconciled against the pattern's SYNTHESIZED captures — the
//  driver runs `LiteralDSL::capture_shape` over the pattern (the first production
//  use of the CkLang matcher) and substitutes the synthesized record for the
//  trait's `Captures` placeholder in the E0751 conformance check (plan_literals
//  §3/§5). The `LiteralClaims` settle pass also enforces marker uniqueness
//  (E0754) and presence (E0755). The fold helpers the claims call
//  (`pack`/`signed`/`days_from_civil`) are declared just below.
// ═══════════════════════════════════════════════════════════════════════════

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

// ── Show format helpers — the pure-CkLang text engines the world-type `Show`
//    impls below share. Built on the Prelude itoa engines (`show_i64` /
//    `show_padded`) + `Concat` (`++`); every body is integer
//    arithmetic — the float-rendering world types (Geo) stay PARKED on dtoa.
//    Formats: settled ones follow the in-file notes (Color `#RRGGBBAA`,
//    civil ISO, duration groups); the rest are marked PROPOSED at their impl. ──

// Floor division for a POSITIVE divisor (the civil-calendar eras need floored,
// not truncated, quotients for pre-1970 days). `fdiv(-1, 400)` is `-1`.
fn fdiv(a: Int, b: Int) -> Int {
   let q = a / b;
   let r = a % b;
   match (r != 0) && (a < 0) { true -> q - 1 false -> q }
}

// Epoch days → ISO `YYYY-MM-DD` — Howard Hinnant's branch-free civil_from_days
// (the exact inverse of `days_from_civil` above), then the padded writer:
// 4-digit year, 2-digit month/day (a year outside 0..9999 renders unpadded-wide
// or signed — the engine grows honestly, never truncates).
fn date_text(days: Int) -> String {
   let z = days + 719468;
   let era = fdiv(z, 146097);
   let doe = z - (era * 146097);
   let yoe = (((doe - (doe / 1460)) + (doe / 36524)) - (doe / 146096)) / 365;
   let y0 = yoe + (era * 400);
   let doy = doe - (((365 * yoe) + (yoe / 4)) - (yoe / 100));
   let mp = ((5 * doy) + 2) / 153;
   let d = (doy - (((153 * mp) + 2) / 5)) + 1;
   let m = match mp < 10 { true -> mp + 3 false -> mp - 9 };
   let y = match m <= 2 { true -> y0 + 1 false -> y0 };
   let dash: String = "-";
   // The 5-way concat is a `String<320>` under the `Concat` width fold; the
   // ISO date it holds ("2024-01-15") is 10 bytes. Narrow back to the canonical
   // `String<64>` return surface via the newtype-ctor round-trip (`Types.ck` TWO
   // CONVENTIONS: re-present the rep `(position, len)` in the default `String`).
   let wide = ((Prelude::show_padded(y, 4::usize) ++ dash) ++ (Prelude::show_padded(m, 2::usize) ++ dash)) ++ Prelude::show_padded(d, 2::usize);
   String((| wide.value.position, wide.value.len |))
}

// Nanoseconds-since-midnight → `HH:MM:SS` (PROPOSED: sub-second truncated —
// the Time literal grammar carries no fraction; Show mirrors the literal).
fn time_text(ns: Int) -> String {
   let h = ns / 3600000000000;
   let mi = (ns / 60000000000) % 60;
   let s = (ns / 1000000000) % 60;
   let colon: String = ":";
   // `String<320>` under the `Concat` width fold; the `HH:MM:SS` it holds is 8
   // bytes. Narrow back to the `String<64>` surface (the newtype-ctor round-trip).
   let wide = ((Prelude::show_padded(h, 2::usize) ++ colon) ++ (Prelude::show_padded(mi, 2::usize) ++ colon)) ++ Prelude::show_padded(s, 2::usize);
   String((| wide.value.position, wide.value.len |))
}

// Minor units → `-W.CC` decimal text (PROPOSED: no grouping separators — the
// literal's `1,000` grouping is input sugar; Show emits the plain decimal).
// Sign is carried explicitly so `-50` minor renders `-0.50` (a truncated
// `whole` of 0 would otherwise drop it); every magnitude is remainder-bounded,
// so the full i64 range (MIN included) renders exactly.
fn money_text(minor: Int) -> String {
   let whole = minor / 100;
   let mag = match whole < 0 { true -> 0 - whole false -> whole };
   let rem = minor % 100;
   let cents = match rem < 0 { true -> 0 - rem false -> rem };
   let sbuf = Alloc::os_acquire(1::usize);
   Floor::store::<u8>(Floor::address_at(sbuf, 0::usize), 45::u8);
   let sign_len = match minor < 0 { true -> 1 false -> 0 };
   let sign = Bytes::as_str(sbuf, sign_len);
   let dot: String = ".";
   // `String<256>` under the `Concat` width fold; the `-W.CC` decimal it holds is
   // short. Narrow back to the `String<64>` surface (the newtype-ctor round-trip).
   let wide = ((sign ++ Prelude::show_i64(mag)) ++ dot) ++ Prelude::show_padded(cents, 2::usize);
   String((| wide.value.position, wide.value.len |))
}

// Signed nanoseconds → duration groups `[-][Nh][Nm][Ns][Nms]`, zero groups
// omitted (`133s` never; `2m13s` yes — mirrors the TimeSpan literal), `0s` for
// the zero span. PROPOSED: sub-millisecond truncated (the literal grammar's
// finest unit is `ms`). Each component magnitude is a remainder (or a /3600
// quotient), so negation never overflows — i64::MIN renders exactly.
fn span_text(ns0: Int) -> String {
   let total_s = ns0 / 1000000000;
   let rem_ns = ns0 % 1000000000;
   let ms0 = rem_ns / 1000000;
   let ms = match ms0 < 0 { true -> 0 - ms0 false -> ms0 };
   let h0 = total_s / 3600;
   let h = match h0 < 0 { true -> 0 - h0 false -> h0 };
   let m0 = (total_s / 60) % 60;
   let m = match m0 < 0 { true -> 0 - m0 false -> m0 };
   let s0 = total_s % 60;
   let s = match s0 < 0 { true -> 0 - s0 false -> s0 };
   let hu: String = "h";
   let mu: String = "m";
   let su: String = "s";
   let msu: String = "ms";
   let zu: String = "0s";
   // Each group is a `Number ++ Unit` concat — a `String<128>` under the
   // `Concat<String<sa>, String<sb>, String<sa + sb>>` width fold — narrowed
   // back to the canonical `String<64>` (the newtype-ctor round-trip, `Types.ck`
   // TWO CONVENTIONS: re-present the rep words `(position, len)` in the default
   // `String` value) so both `match` arms carry the same width. The content
   // ("5h", "13ms") is far under 64; the fold's summed width is a conservative
   // type-level bound, never the runtime length. Group selection is a `match`
   // on the magnitude with the String in the arms — the group when nonzero,
   // the empty literal when zero (cells `string_param_as_match_arm_result` /
   // `string_param_and_empty_literal_match_arms`; the `take_if` detour retired
   // with gap_selfhost T14).
   let hw = Prelude::show_i64(h) ++ hu;
   let ht = match h != 0 { true -> String((| hw.value.position, hw.value.len |)) false -> ""::String<64> };
   let mw = Prelude::show_i64(m) ++ mu;
   let mt = match m != 0 { true -> String((| mw.value.position, mw.value.len |)) false -> ""::String<64> };
   let sw = Prelude::show_i64(s) ++ su;
   let st = match s != 0 { true -> String((| sw.value.position, sw.value.len |)) false -> ""::String<64> };
   let msw = Prelude::show_i64(ms) ++ msu;
   let mst = match ms != 0 { true -> String((| msw.value.position, msw.value.len |)) false -> ""::String<64> };
   let bodyw = ((ht ++ mt) ++ st) ++ mst;
   let body = String((| bodyw.value.position, bodyw.value.len |));
   let zt = match Bytes::str_len(body) == 0 { true -> zu false -> ""::String<64> };
   let full = body ++ zt;
   let sbuf = Alloc::os_acquire(1::usize);
   Floor::store::<u8>(Floor::address_at(sbuf, 0::usize), 45::u8);
   let sign_len = match ns0 < 0 { true -> 1 false -> 0 };
   let fullw = Bytes::as_str(sbuf, sign_len) ++ full;
   String((| fullw.value.position, fullw.value.len |))
}

// One uppercase hex digit of `v` at bit offset `shift` (PROPOSED: uppercase —
// the literal's `hex` class admits both cases; Show emits `A`..`F`).
fn hex_char(v: u64, shift: u64) -> u8 {
   let d = (v >> shift) & 15::u64;
   let code = match d < 10::u64 { true -> 48::u64 + d false -> 55::u64 + d };
   Floor::ireduce::<u64, u8>(code)
}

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
// Show<Color> — `#RRGGBBAA` (the in-file settled format; alpha always spelled,
// `FF` for the opaque default — mirrors the widest literal form): '#' + 8 hex
// nibbles of the packed u32, most significant first, via `hex_char`.
impl Show<Color> {
   fn show(c: Color) -> String {
      let buf = Alloc::os_acquire(9::usize);
      let v = Floor::uextend::<u32, u64>(c.value);
      Floor::store::<u8>(Floor::address_at(buf, 0::usize), 35::u8);
      Floor::store::<u8>(Floor::address_at(buf, 1::usize), hex_char(v, 28::u64));
      Floor::store::<u8>(Floor::address_at(buf, 2::usize), hex_char(v, 24::u64));
      Floor::store::<u8>(Floor::address_at(buf, 3::usize), hex_char(v, 20::u64));
      Floor::store::<u8>(Floor::address_at(buf, 4::usize), hex_char(v, 16::u64));
      Floor::store::<u8>(Floor::address_at(buf, 5::usize), hex_char(v, 12::u64));
      Floor::store::<u8>(Floor::address_at(buf, 6::usize), hex_char(v, 8::u64));
      Floor::store::<u8>(Floor::address_at(buf, 7::usize), hex_char(v, 4::u64));
      Floor::store::<u8>(Floor::address_at(buf, 8::usize), hex_char(v, 0::u64));
      Bytes::as_str(buf, 9)
   }
}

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
// impl lands where the rate lives. Declared complete, body pending.

// Show<Money<c>> — PROPOSED format `-W.CC USD` / `-W.CC EUR` (decimal from the
// minor-unit rep + the ISO code as suffix; no grouping separators — the
// literal's `1,000` grouping is input sugar). One impl per tag, no blanket.
// The gap this note carried from 2026-07-23 — an app-side `Show::show(m)` on a
// TAG-parameterised type lowering Unsupported — is CLOSED, and the closure is
// held by `tests/capability/money_show_does_not_lower.cktest`, which runs the
// call and compares the rendered text. The note is retired here rather than
// left to go stale, which is what that cell exists to force.
impl Show<Money<USD>> {
   fn show(x: Money<USD>) -> String {
      let tag: String = " USD";
      // `String<64> ++ String<64>` is a `String<128>` under the `Concat` width
      // fold. Narrow back to the canonical `String<64>` return surface via the
      // newtype-ctor round-trip, exactly as `date_text` / `time_text` do above.
      let wide = money_text(x.value) ++ tag;
      String((| wide.value.position, wide.value.len |))
   }
}
impl Show<Money<EUR>> {
   fn show(x: Money<EUR>) -> String {
      let tag: String = " EUR";
      let wide = money_text(x.value) ++ tag;
      String((| wide.value.position, wide.value.len |))
   }
}

// ── Geo — a `(lat, lon)` pair of `f64`. `°` + N/S/E/W is the marker (plan_literals
//    §4). Ordered lexicographically (lat, then lon). ──
newtype Geo = (| lat: f64, lon: f64 |) composes Literal, Ord, Equals, Show

impl Literal<Geo> {
   const markers = [ Marker::Embedded("°") ]
   const pattern = `<lat: deg> '°' <latd: NS> ' ' <lon: deg> '°' <lond: EW>`   // 40.7128°N 74.0060°W
   // `Geo` wraps ONE named tuple, so the ctor takes one argument — the tuple —
   // not two positional fields (the same shape `String((| … |))` uses above).
   fn from_literal(g: (| lat: Float, latd: Char, lon: Float, lond: Char |)) -> Geo =
      Geo((| signed(g.lat, g.latd), signed(g.lon, g.lond) |))
}
impl Equals<Geo> {
   fn equals(a: Geo, b: Geo)     -> Bool = a.value.lat == b.value.lat and a.value.lon == b.value.lon
   fn not_equals(a: Geo, b: Geo) -> Bool = !(a == b)
}
// Ord<Geo> — LEXICOGRAPHIC: latitude first, longitude breaks ties (the pair
// reads `(lat, lon)` in declaration order — the same left-to-right law a tuple
// compare would use; documented choice, Types.ck:250 comment). Bottoms out in
// the `f64` `Ord` impls (IEEE compare semantics — a NaN component is unordered,
// exactly as bare `f64` is; no extra total-order invention).
impl Ord<Geo> {
   fn lt(a: Geo, b: Geo) -> Bool = (a.value.lat < b.value.lat) || ((a.value.lat == b.value.lat) && (a.value.lon < b.value.lon))
   fn le(a: Geo, b: Geo) -> Bool = (a.value.lat < b.value.lat) || ((a.value.lat == b.value.lat) && (a.value.lon <= b.value.lon))
   fn gt(a: Geo, b: Geo) -> Bool = (a.value.lat > b.value.lat) || ((a.value.lat == b.value.lat) && (a.value.lon > b.value.lon))
   fn ge(a: Geo, b: Geo) -> Bool = (a.value.lat > b.value.lat) || ((a.value.lat == b.value.lat) && (a.value.lon >= b.value.lon))
}
// impl Show<Geo> — `lat°N lon°W`, mirroring its literal. PARKED: the body needs
// float→text (dtoa), which is LAW-deferred to its own slice (plan_traits §7 —
// precision is a compile-time const supplied to the show operation); never faked.

// ── DataSize — a byte count, `u64`. The literal is binary-prefixed only:
//    `64KiB` `100MiB` `2GiB` `1TiB` fold to 2^10, 2^20, 2^30, 2^40 bytes. The
//    decimal `MB` (10^6) is NOT claimed, so `100MB` does not lex: the two read
//    alike and differ by 4.8% at `M`, and a budget off by 4.8% is a quiet lie
//    (Law 4). One marker, `iB`, and the prefix letter is a Char capture — no
//    optional group, so the claim is clear of the optional-capture park
//    (debt #71). A bare byte count is the ctor, `DataSize(4096)`. The fold
//    multiplies in `u64`, the type it answers: `16777215TiB` is a byte count
//    `DataSize` holds, and `16777216TiB` (2^64) is refused, E0758. ──
newtype DataSize = u64 composes Literal, Add, Ord, Equals

impl Literal<DataSize> {
   const markers = [ Marker::Suffix("iB") ]
   const pattern = `<n: digit+> <p: IEC>`                                  // 100MiB
   // 'K'=75 'M'=77 'G'=71; `IEC` admits exactly four letters, so the
   // wildcard arm is 'T'=84.
   fn from_literal(x: (| n: Int, p: Char |)) -> DataSize = DataSize((x.n)::u64 * (match x.p::Int {
      75 -> 1024,
      77 -> 1048576,
      71 -> 1073741824,
      _  -> 1099511627776,
   })::u64)
}
impl Add<DataSize, DataSize, DataSize> { fn add(a: DataSize, b: DataSize) -> DataSize = DataSize(a.value + b.value) }
impl Ord<DataSize> { fn lt(a: DataSize, b: DataSize) -> Bool = a.value < b.value   fn le(a: DataSize, b: DataSize) -> Bool = a.value <= b.value   fn gt(a: DataSize, b: DataSize) -> Bool = a.value > b.value   fn ge(a: DataSize, b: DataSize) -> Bool = a.value >= b.value }
impl Equals<DataSize> { fn equals(a: DataSize, b: DataSize) -> Bool = a.value == b.value   fn not_equals(a: DataSize, b: DataSize) -> Bool = a.value != b.value }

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

// Duration literals — `24s`/`2m13s`/`1h30m`/`500ms` — fold to nanoseconds; each
// group is optional (the `>?` captures). ISO-8601 for the civil types uses the
// `days_from_civil` civil→epoch fold.
impl Literal<TimeSpan> {
   const markers = [ Marker::Suffix("s"), Marker::Suffix("m"), Marker::Suffix("h"), Marker::Suffix("ms") ]
   const pattern = `<h: digit+ 'h'>? <m: digit+ 'm'>? <s: digit+ 's'>? <ms: digit+ 'ms'>?`
   fn from_literal(d: (| h: Option<Int>, m: Option<Int>, s: Option<Int>, ms: Option<Int> |)) -> TimeSpan =
      TimeSpan(
         ((((match d.h { Some(v) -> v, None -> 0 }) * 3600) + ((match d.m { Some(v) -> v, None -> 0 }) * 60)) + (match d.s { Some(v) -> v, None -> 0 })) * 1_000_000_000
            + ((match d.ms { Some(v) -> v, None -> 0 }) * 1_000_000))
}
impl Literal<Date> {
   const markers = [ Marker::Embedded("-") ]
   const pattern = `<y: digit{4}> '-' <mo: digit{2}> '-' <d: digit{2}>`      // 2026-07-10
   fn from_literal(x: (| y: Int, mo: Int, d: Int |)) -> Date = Date(days_from_civil(x.y, x.mo, x.d))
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

// Show for the temporal tier — canonical text mirroring each type's literal:
//   TimeSpan → duration groups (`2m13s`; PROPOSED details at `span_text`)
//   Date     → ISO `YYYY-MM-DD` (`date_text`, the civil_from_days inverse)
//   Time     → `HH:MM:SS` (PROPOSED: sub-second truncated, at `time_text`)
//   DateTime → `<date>T<time>Z` (UTC — the rep is UTC ns; the `Z` is honest)
//   DateSpan → `<days>d` (PROPOSED: DateSpan claims no literal; `d` mirrors the
//              day unit the type counts — `5d`, `-2d`, `0d`)
impl Show<TimeSpan> { fn show(x: TimeSpan) -> String = span_text(x.value) }
impl Show<Date>     { fn show(x: Date)     -> String = date_text(x.value) }
impl Show<Time>     { fn show(x: Time)     -> String = time_text(x.value) }
impl Show<DateTime> {
   fn show(x: DateTime) -> String {
      let days = fdiv(x.value, 86400000000000);
      let ns = x.value - (days * 86400000000000);
      let tsep: String = "T";
      let zsuf: String = "Z";
      // The 4-way concat folds to `String<256>`; the ISO instant it holds
      // ("2024-01-15T12:34:56Z") is 20 bytes. Narrow back to the canonical
      // `String<64>` surface via the newtype-ctor round-trip.
      let wide = ((date_text(days) ++ tsep) ++ time_text(ns)) ++ zsuf;
      String((| wide.value.position, wide.value.len |))
   }
}
impl Show<DateSpan> {
   fn show(x: DateSpan) -> String {
      let du: String = "d";
      let wide = Prelude::show_i64(x.value) ++ du;
      String((| wide.value.position, wide.value.len |))
   }
}

// ═══════════════════════════════════════════════════════════════════════════
//  TypeRef — a value that denotes a type
// ═══════════════════════════════════════════════════════════════════════════
//
// Owner ruling D6, 2026-08-13: `TypeRef` is admitted as a const-only value
// that denotes a type, inhabited at compile time only. It has no run-time
// representation, so it is declared opaque: nothing lowers one and no program
// constructs one. Its one reader today is the loader. `record Config` types
// the roster `instances: List<Tuple<TypeRef, Int>>`, whose rows name an actor
// by its path, `(| Worker::Worker, 2 |)` (`ck_load::program`), never by a
// string. DESIGNED, not delivered: `.` on a `TypeRef` reaching the named
// type's attribute record (`f.ty.size`), and the const evaluator inhabiting it.
newtype TypeRef
