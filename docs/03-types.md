# 3. Values and types

CkLang has no objects. Values are **plexes** — Douglas T. Ross's word, and the
right one: a plex is a composite value whose shape is fully known, laid out
where the compiler put it, carrying no identity, no vtable, and no header.

There is no inheritance, no `this`, no dynamic dispatch, and no garbage
collector. A value is bytes with a declared shape.

---

## The scalar leaves

The irreducible machine types, declared in `Floor.ckh` as opaque leaf
`newtype`s whose attributes *are* the ISA facts:

```ck
newtype i8   { size:  8, signed: true,  float: false }
newtype u16  { size: 16, signed: false, float: false }
newtype f64  { size: 64, signed: false, float: true  }
newtype Bool { size:  8, signed: false, float: false }
newtype bit  { size:  1, signed: false, float: false }
newtype byte { size:  8, signed: false, float: false }
newtype Char { size: 32, signed: false, float: false }
```

The full set: `i8 i16 i32 i64`, `u8 u16 u32 u64`, `f8 f16 f32 f64`, plus `Bool`,
`bit`, `byte`, `Char`. There is no `int` whose width depends on the machine.

`Types.ck` puts familiar names on three of them, as **fully transparent**
aliases — `Int` *is* `i64`, the same type with the same identity everywhere:

```ck
type Int   = i64
type Float = f64
type Size  = u16     // the type-level bound on every collection
```

`usize` is `u64`, declared in `Floor.ckh`.

## Nothing widens by itself

*(DELIVERED.)* An integer literal does not become a `u8` because it appears
where a `u8` is wanted:

```
error[E0702]: argument has type `i64`, parameter declared with type `u8`
```

Widening and narrowing are **written**, with the postfix coercion `(expr)::Type`:

```ck
fn widen(b: byte) -> Int = (b)::Int

let tag: u8 = (7)::u8;
widen((35)::byte)
```

This is Law 4 in its smallest form. A conversion that happens invisibly is a
conversion nobody reviewed, and the whole class of "it was an `i32` on that
machine" defects lives there. Cross-*class* conversion — integer to float — has
no coercion at all: it goes through an explicit `Convert` trait call
([chapter 7](07-traits.md)).

*(DELIVERED — fixture `docs/examples/coercion_crosses_no_class`.)* So `::`
refuses a target of another class with E0702, the code the annotated `let`
below gives the same crossing, whether the value is a call result, a literal
or a local:

```ck
fn one() -> Int = 1

let f = (one())::f64;     // E0702: Int into f64 is a Convert, not a `::`
let g = 7::f64;           // E0702
let t = (true)::Int;      // E0702: truth is a class of its own
let b = (one())::u8;      // fine: one class; 1 fits, checked at run time
```

Until 2026-09-29 the first line compiled and `f` was an `Int` under a float's
name.

### A bound does not widen by itself either

*(DELIVERED — fixture `docs/examples/bounded_coercion_is_written`.)* A bound is
part of a type's identity, so `String<2>` is not `String<64>` and
`List<Int, 2>` is not `List<Int, 8>`. Same law, same spelling:

```ck
fn greet(s: String) -> Int = 7          // bare `String` IS `String<64>`
fn eight(xs: List<Int, 8>) -> Int = 35

let hi: String<2> = "hi";
let two: List<Int, 2> = [1, 2];
greet(hi::String);
eight(two::List<Int, 8>)
```

Without the coercions those calls are `E0702`. **This is the rule readers meet
first and expect least**, because a string literal self-types to its own
*content* width — `"hi"` is `String<2>`, `"hello"` is `String<8>` (the `2^k`
bucket) — while nearly every declared surface in the stdlib is the bare alias,
which is 64 wide. So the widening is needed almost everywhere, and it is needed
on values whose types the author never wrote down.

The widening costs nothing at runtime: a bounded value is the two-word
`(position, len)` descriptor whatever its bound, so the coercion changes the
type and emits no instruction.

*(DELIVERED — same fixture.)* **The parentheses are for grouping, not for the
coercion.** `expr::Type` is the surface, and it folds onto a name, a field, an
index and a call exactly as written — the fixture coerces all four.

*(DELIVERED — fixture `docs/examples/bounded_coercion_needs_grouping`.)* They
come back where grouping is what you meant: before a `.`, `(` or `[` that
continues the expression, and around an operator, whose last operand the
coercion would otherwise take alone (`(a ++ b)::String` in the next section).
A target's `<…>` is read as type arguments only when the token after its
closing `>` cannot **begin** an expression — the rule that keeps
`two(a < b, c > d)`, two comparisons in one argument list, from being read as a
generic list instead. So `two::List<Int, 8>.len()` does not parse, and
`(two::List<Int, 8>).len()` is what you write.

The other surface is the annotated `let`, which is a written target and
therefore coerces the same way — this is the form the standard library reaches
for, and it is why `let s: String = "hi"` needs no ceremony:

```ck
let s: String = "hi";     // widened into the slot; `s` is `String<64>`
greet(s)                  // and crosses the boundary by identity
```

*(DELIVERED — fixture `docs/examples/let_slot_crosses_no_class`.)* What the
slot does not do is change a value's class. Text, truth, integers and floats
are four classes, and a `let` annotation of one refuses a value of another with
the argument boundary's `E0702`:

```ck
let n: Int = "hi";        // E0702
let b: Bool = 1;          // E0702
let s: String = 7;        // E0702
let f: f64 = 1;           // E0702
let x: u8 = 7;            // fine: one class, and 7 fits
```

### Narrowing is refused, not truncated

*(DELIVERED — fixture `docs/examples/bounded_narrowing_refuses`.)* The gate is
one-way. Going the other direction has no operation at all:

```ck
let a: String = "ab";
let b: String = "cd";
(a ++ b)::String          // E0715
let slotted: String = a ++ b;   // E0715 — the same refusal, the other surface
```

`++` sums the operand bounds ([below](#string)), so `a ++ b` is a `String<128>`.
Its *content* is four bytes and would fit sixty-four easily — but the compiler
cannot read content, and the measure it holds is the bound. Dropping content to
fit is undefined, so there is no total operation and the refusal is exact rather
than a range check:

```
error[E0715]: the value measures 128 but its declared size bound is 64
              — over-measure has no operation (a bounded container never drops
                content)
```

Both surfaces refuse it, and that is the point of there being two spellings of
one operation: the annotated `let` states the target before the expression and
the turbofish after, but neither can read content, so neither may assert a bound
it did not compute. An annotation that narrowed in silence would be a number
nobody proved, which is Law 1 read backwards.

A program that *knows* the length fits says so explicitly, by re-presenting the
descriptor through the newtype constructor — the round-trip `Types.ck` uses in
`date_text`, `money_text` and `span_text`. That is an assertion by the author,
which is the right shape for a fact the compiler cannot check.

### A value the compiler knows must fit

*(DELIVERED — fixture `docs/examples/known_value_must_fit`.)* The same law
holds for a scalar whose value is written down. `258` is not a byte, and the
compiler knows it, so neither spelling of the coercion accepts it:

```ck
let slotted: u8 = 258;    // E0764
let written = 258::u8;    // E0764, the same refusal on the other surface
```

```
error[E0764]: the value 258 does not fit `u8`, which holds 0 to 255; a value
              known at compile time is refused, never truncated
```

Before owner ruling 2026-09-29 both lines compiled and held 2, the low byte.
That is a number nobody wrote. "Known" means what the `const` fold can settle:
an integer literal, a folded `const`, parentheses, `+ - * / %` over them, a
`::` of any of them, and a prefix `-`, so `(LIMIT + 6)::u8` with `LIMIT = 250`
is refused too, and so is `-1` into a byte:

```ck
let negated: u8 = -1;     // E0764, never 255
let pinned = -1::u8;      // E0764: this is -(1::u8), a byte whose value is -1
let lowest: i8 = -128;    // fits, and reads back -128
```

A `let` local is not in that set, whatever its initializer, and neither is a
call result, so this rule does not reach them. *(DELIVERED — cells
`a_run_time_narrowing_past_the_byte_raises`,
`a_run_time_narrowing_inside_the_byte_carries_the_value` and
`a_negative_word_into_an_unsigned_word_raises`.)* The running binary checks
them instead: a conversion carries a value its target holds, and a value it
does not hold raises `IntegerBound::Overflow`, so `(n)::u8` with `n` 300
raises where the machine would keep the low byte, 44, and `(n)::u64` with `n`
-1 raises where the same bits would read as 2^64 - 1.

*(DELIVERED — fixtures `docs/examples/known_arithmetic_must_fit` and
`docs/examples/known_arithmetic_fits_or_runs`.)* An operator over known values
is itself a known value, and it must fit the type it computes in, with no slot
in sight. The compiler takes the exact answer and refuses it when the
operator's own type does not hold it:

```ck
let word = 9223372036854775807 + 1;   // E0764: 2^63 is not an Int
let byte = 200::u8 + 100::u8;         // E0764: a u8 add, and 300 is no byte
let fits = 100::u8 + 100::u8;         // fine: 200, and it reads back 200
let cast = (LIMIT)::u8 + 10::u8;      // E0764 with LIMIT = 250: the `::` of a
                                      // known value is known, and 260 is no byte
```

Before this rule the first two compiled, and the machine add wrapped them to
-2^63 and 44. An operand the compiler does not know, a parameter or a call
result, is checked at run time instead: `fn add(a: u8, b: u8) -> u8 = a + b`
called with 200 and 100 raises `IntegerBound::Overflow`, exit 101 untrapped
([chapter 6](06-operators.md)).

### A list converts element by element, and only as a literal

*(DELIVERED — fixture `docs/examples/list_literal_coerces_by_element`.)* A
list literal coerces into another element type one element at a time, each
under the scalar law above. Every element of `[1, 2, 3, 4]` fits a byte, so
both spellings accept it and lay the buffer out one byte per element:

```ck
let written = [1, 2, 3, 4]::List<byte, 4>;
let slotted: List<byte, 4> = [1, 2, 3, 4];
(written[2])::Int         // 3
```

An element that does not fit is refused on its own span: `[258, 1]` in a
`List<byte, 2>` slot is E0764 on the `258`, and the fixture of the section
above carries that line too.

*(DELIVERED — fixture `docs/examples/list_value_does_not_coerce`.)* A list that
is not a literal has no such operation. Its buffer is already laid out at its
own element type, and reading an `Int` buffer at a `byte` stride answers a
wrong number, so both surfaces refuse it:

```ck
fn ints() -> List<Int, 4> { … }

let slotted: List<byte, 4> = ints();    // E0765
let written = ints()::List<byte, 4>;    // E0765
```

---

## Declaring types

*(DELIVERED — fixture `docs/examples/unknown_type_refuses_used_or_not`.)* Every
type a declaration writes names something, whether or not anything uses the
declaration. A type that names nothing is E0301, the code an unresolved name
gets in a body:

```ck
record R { x: Nonexistent }        // E0301, though nothing builds an R
fn f(a: Nonexistent) -> Int = 1    // E0301, called or not
data D { A, B(Nonexistent) }       // E0301
record P<T> { x: T }               // fine: `T` is P's own binder
```

Before 2026-09-29 all three refusals compiled. The type was read only when a
body reached it, and a name that resolved to nothing typed as a wildcard, so a
called `f(1)` ran. The check reads record fields, `data` payloads, `newtype`
and `type` bodies, `const` annotations and every signature.

*(DESIGNED — fixture `docs/examples/unknown_type_in_a_body_is_not_read_yet`.)*
A type written inside a `fn` body is not read by that check yet: `let a:
Nonexistent = 1;` passes. The stdlib's `Bootstrap.ck` pins
`Spawn::spawn::<Main::Main>` in its body, and in the stdlib-only closure there
is no `Main`, so a body check needs that pin settled first.

### `type` — an alias, and only an alias

```ck
type Small = u8
```

Transparent. `Small` and `u8` are one type, in every position, forever. It buys
readability and nothing else — which is the point.

### `newtype` — a new identity

```ck
newtype Meters = Int
```

`Meters` is *not* `Int`. It has the same representation and a different
identity, so a function taking `Meters` will not accept an `Int`. This is where
unit errors go to die.

A `newtype` has three body forms, all live in the standard library:

```ck
newtype Meters = Int                      // the aliasing form
newtype i8 { size: 8, signed: true, … }   // the leaf form — attributes are ISA facts
newtype Set<T, size: Size> composes Collection<T, size>, Equals, Show
                                          // composes-only
```

### `record` — a named product

```ck
record Boxed { at: Int, tag: Small }
```

Constructed with the type name and every field:

```ck
let b: Boxed = Boxed { at: 40, tag: (7)::u8 };
```

Read with `.`:

```ck
b.tag
```

*(DELIVERED — fixture `docs/examples/record_types_do_not_convert`.)* A record
value knows its type, and no record converts into another, whatever their
fields. Two records with the same fields are two types. Every surface refuses
the pair with E0702, the argument boundary's code:

```ck
record RecordA { x: Int }
record RecordB { x: Int }

let a: RecordA = make_b();          // E0702, `make_b` answers RecordB
let l: RecordA = RecordB { x: 5 };  // E0702
let c = (make_b())::RecordA;        // E0702
take_a(RecordB { x: 5 });           // E0702
let same: RecordA = make_a();       // fine: the value's own type
```

Before 2026-09-29 the `let` slot and `::` accepted the first three lines and
the program read `a.x` off a `RecordB`.

A record's fields may carry defaults (`record R { a: Int = 1 }`). A record may
declare up to 64 fields — a declared language limit, seeded from the corpus and
ratcheted, not a magic number.

**A record's field cannot take its capacity from another field.** That is an
ordinary consequence of Law 1 and it has consequences elsewhere: it is why a
build manifest's record can hold measurements but never a measured list
([chapter 17](17-calculator.md)).

### `data` — a union of cases

```ck
data Tree {
   Leaf,
   Node(Int),
}
```

Cases may carry positional payloads. Construct and match by qualified case name:

```ck
Tree::Node(42)
```

```ck
match t {
   Tree::Leaf    -> 0,
   Tree::Node(v) -> v,
}
```

The layout is a tagged union, and `ckc sizes` shows the arithmetic:

```
data Tree                     16 B
  the cases share one region: max(cases) + tag
  Leaf: Tree::Leaf            8 B
  Node: Tree::Node            16 B
```

### The named tuple

A record-like product with optional labels, spelled `(| … |)`:

```ck
type Pair = (| Int, Int |)
newtype String<size: Size> = (| position: usize, len: usize |)
```

It is **sealed** — it can never be used in a trait — which is what keeps it a
representation rather than an interface. Labels are optional; both
`(| Int, Int |)` and `(| position: usize, len: usize |)` are lawful.

### `const`

```ck
const K: Int = 4;
const name: String = "cklang";
```

The trailing `;` is mandatory; without it the declaration is `E0086`.

---

## Collections carry their bound in the type

There is no `List<Int>`. Every collection carries its maximum size at the type
level:

```ck
List<T, size>        a bounded homogeneous sequence
Map<K, V, size>      a bounded key → value map
Set<T, size>         a bounded set
String<size>         a bounded byte string
```

```ck
let xs: List<Int, 4> = [1, 2, 3, 4];
xs[1]
```

*(DELIVERED — list literals and indexing compile and run. A **size-polymorphic**
`fn` — one taking `List<Int, n>` for a parameter `n` — type-checks but reaches
`codegen: Unsupported`; see [chapter 16](16-gaps.md).)*

The bound spine is two traits, and they are ordinary declarations in
`Types.ck` — not compiler knowledge:

```ck
trait Sized<T, size: Size> {
   fn size_of(c: T) -> Size
}

trait Collection<T, size: Size> composes Sized<T, size> {
   fn len(c: T) -> usize            // the live count, always ≤ size
}
```

### Capacity is not length

`size` is the type-level **capacity**; `len` is the live count, and `len ≤ size`
always. A `List<Int, 64>` holding three items is still 64 wide in memory — that
is Law 1 — and knows it holds three.

The representation is spelled, in the language, in `Types.ck`:

```ck
newtype List<T, size: Size> = (| position: usize, len: usize |)
   composes Collection<T, size>, Equals, Ord, Show, Concat
```

Two words: where the content is, and how much of it is live. `String` carries
the identical pair, and that is not a coincidence to be documented — it is one
declaration read by one resolver, twice.

`len` is a **trait method**, not a module function, so it is called through the
trait *(DELIVERED — fixture `docs/examples/list_len`, mirroring capability cell
`list_fn_len`, `runs: 42`)*:

```ck
let xs: List<Int, 8> = [1, 2, 3];
match Collection::len(xs) == 3::usize {
  true  -> 42,
  false -> 7
}
```

`List::len(xs)` is `E0301`, "cannot find `len` in module `List`" — there is no
module function by that name, and that is Law 2 rather than an omission: `len`
belongs to `Collection`, and a second spelling in a module would be a second
meaning.

**An index lives below `len`, not below `size`** (owner ruling, 2026-09-29).
*(DELIVERED — fixtures `docs/examples/list_writes_append_or_overwrite`,
`runs: 42`, and `docs/examples/list_read_past_length_refuses`, `runs: 101`.)*

- A read `xs[i]` is lawful only for `i < len`.
- A write `xs[i] with mut v` is lawful only for `i <= len`. Below `len` it
  overwrites. At `len` it appends, and `len` becomes `len + 1`.
- A write above `len` is refused, because it would leave a hole of slots
  nobody wrote below `i`.
- A write at `len` on a full list, where `len == size`, is refused, because
  the append has no slot to land in. So `len ≤ size` holds after every write
  *(DELIVERED — fixture `docs/examples/list_append_past_the_capacity_refuses`,
  `runs: 101`, mirroring capability cell
  `list_append_past_the_capacity_in_a_loop_raises`)*.

```ck
let mut xs: List<Int, 4> = [40];   // len 1
xs[1] with mut 1;                  // append: 1 == len, len becomes 2
xs[1] with mut 2;                  // overwrite: 1 < len
let sum = xs[0] + xs[1];           // 42: both slots were written
sum + xs[2]                        // refused: 2 == len, nobody wrote slot 2
```

A slot nobody wrote holds no value. Reading one could only answer with
whatever bytes sit there, and a 0 read out of it is indistinguishable from a 0
someone stored, so it would hide the bug that caused it (Law 4). The compiler
does not know `len`, so both refusals happen at run time: the refused read
raises `IndexBound::ReadPastLength`, the refused write
`IndexBound::WritePastLength`, both declared in `tests/corpus/stdlib/Bounds.ck`
beside `while<N>`'s `IterationBound`. They are ordinary raises: a `trap` catches
them *(DELIVERED — capability cells
`list_index_past_the_written_length_is_trappable` and
`list_element_store_past_the_written_length_is_trappable`)*, and untrapped the
program exits 101. The index is compared unsigned, so a negative index the
compiler does not know is past the length too *(DELIVERED — capability cell
`list_index_below_zero_at_run_time`)*.

The capacity check runs at compile time whenever the compiler knows the index,
and a write whose index it does not know meets the `i < size` test above at run
time. An index whose value the compiler knows, a literal, a `const`, or
arithmetic over them, is `E0756` when it is below zero or at or past `size`:
both sides name a slot outside the reservation, so both carry one code
*(DELIVERED — fixture
`docs/examples/list_index_outside_the_bound_refuses`, and capability cells
`list_index_past_the_bound_refuses`, `list_index_below_zero` and
`list_index_past_the_bound_through_a_const_refuses`)*.

> **A note on which standard library you are reading.** This works against **this
> repo's oracle** (`tests/corpus/stdlib`), which carries the `Collection` impls.
> The *self-hosted* standard library in the sibling repo does not yet — see
> [chapter 14](14-floor.md#two-standard-libraries).

### `String`

`String` is structurally **non-empty**; the empty case is its own type,
`EmptyString`. Bare `String` is a locked same-name alias for `String<64>`,
resolved by arity: `String` finds the default, `String<N>` finds the
parameterized newtype.

`++` concatenates, and **the result bound is the sum of the operand bounds** —
`String<2> ++ String<3>` has type `String<5>`. The bound is arithmetic on types,
computed at compile time. `+` is purely numeric and never means concatenation;
one symbol, one job.

Two strings compare with `==` and `!=` when they carry **the same bound**:
`Equals<String<n>>` is homogeneous, so one `n` fills both operand slots and a
mismatched pair is `E0749` rather than a silent widening. Equality is length
first, then bytes. *(DELIVERED — cells `string_equals_and_not_equals_over_computed_values`,
`equals_repeated_value_param_conflict`.)*

### The character surface

A `Char` is a 32-bit unsigned codepoint (`Floor.ckh`), not a byte. It orders and
compares through the unsigned ladder, so `'a' < 'é' < '€'` is a statement about
codepoints and nothing about how many bytes each one encodes to. `c::Int` and
`n::Char` convert, explicitly and only through the turbofish. `Show::show` on a
`Char` is the UTF-8 encoder: one codepoint in, its own one to four bytes out.
*(DELIVERED — cells `char_ord_and_equals_operators`, `char_int_round_trip`,
`char_show_is_utf8_at_every_width`.)*

Lexing needs the surface in both directions, and CkLang has one of them:

```ck
fn label(cs: List<Char, 8>) -> String {
   match String::from_chars(cs) {
      e: EmptyString -> { let t: String = "(empty)"; t }
      s: String      -> s
   }
}
```

**`String::from_chars` rebuilds a string from characters.** The bound is written
out: eight codepoints are at most 32 UTF-8 bytes, half of what bare `String`
declares, so a result cannot outrun the type returning it. The empty list has no `String` to return — `String` is
non-empty — which is why the return is a union and the caller answers both
members. *(DELIVERED — `docs/examples/string_from_chars/`, and cells
`string_char_surface`, `string_from_chars_at_the_declared_maximum`.)*

**The other direction is missing.** `p.chars()` is `E0728`, "no method `chars`
on type `String<64>`". A CkLang program can build a string out of characters and
cannot take one apart, which is why the route parser in `tests/corpus_parked/`
is parked. *(DESIGNED — `docs/examples/chars_has_no_method/`, and cell
`string_chars_view_has_no_method`.)*

**A string's length is `Collection::len(s)`**, its live byte count
*(DELIVERED — fixture `docs/examples/string_len_through_collection`, cell
`collection_len_on_a_string_runs_without_composing_collection`)*.

**Reading a string by byte is missing**, in both of its spellings: `s[i]`
reaches codegen and stops there, `Collection::at` stops a stage earlier. What
runs today is the floor-level read every stdlib unit actually uses,
`Bytes::at(Bytes::of_str(s), i)`. *(DESIGNED — cells
`string_index_read_does_not_lower`, `collection_at_on_a_string_does_not_lower`.)*

---

## Unions of types

A type *is* an `or`-union; a single atom is the degenerate one-member case:

```ck
Error or NoCause
```

You see this in `trait Error`, whose `cause` field is "the in-scope handled
error, else `NoCause`" — an ordinary union, not a nullable pointer.

`or` is the one word-operator that produces a type. `and` is constraint-only,
and appears in `where` clauses:

```ck
fn iadd<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64

fn ireduce<From, To>(x: From) -> To
   where From is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64
     and To   is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64
```

## `Option`, and what is deliberately absent

```ck
data Option<T> {
   None,
   Some(T),
}
```

`Option` is the ordinary "maybe a value" and **never an error envelope**. There
is no `Result`, no `Either`, no `Err<T>` wrapper anywhere in the language.

Errors are *data*, returned in an `or`-union or raised. That is
[chapter 8](08-errors.md).

## Generic parameters, and sizes

Type parameters go in `<…>`. A type declaration may also take a compile-time
**value**, its size:

```ck
newtype String<size: Size> = …
```

A `fn` takes no size parameter in `<…>`: `fn sum<n: Size>(…)` is `E0768`
*(DELIVERED — fixture `docs/examples/size_binder_on_a_fn_refuses`)*. A bound in
its signature comes from a parameter: an earlier parameter's `.size`, or a
parameter whose type is `Size` ([chapter 5](05-control.md)):

```ck
fn sum(xs: List<Int>, count: Int) -> Int { … }
fn dot(a: List<Int>, b: List<Int, a.size>) -> Int
fn zeros(count: Size) -> List<Int, count>
```

*(DELIVERED — fixtures `docs/examples/bare_list_param_takes_a_sized_list`,
`size_of_an_earlier_param_bounds_a_later_one` and
`size_param_bounds_the_return_type`.)* An impl head binds its size names, and a
type in the head may add them: `impl Concat<List<Int, sa>, List<Int, sb>,
List<Int, sa + sb>>` in `Prelude.ck` gives `xs ++ ys` its bound *(DELIVERED —
capability cell `list_fn_concat`)*. Arithmetic over a parameter's bound in a
`fn` signature, `List<Int, a.size + 1>`, is `E0742` *(DESIGNED — fixture
`size_arithmetic_over_a_param_does_not_fold`)*.

The **turbofish** `::<…>` is the universal explicit pin, in postfix position:

```ck
Floor::iadd::<i8>(a, b)
Actor::start::<Counter::Counter>()
```

An argument pins a type parameter too, one direction: each parameter's type is
matched against its argument's, so `id(42)` is `id::<Int>(42)`, and
`Option::Some(42)` is an `Option<Int>` *(DELIVERED — fixture
`docs/examples/argument_pins_a_type_parameter`)*. Nothing is read from where
the result goes, so a parameter only the result names needs the turbofish,
`none::<Int>()`; without one it is `E0706` *(DELIVERED — fixture
`result_only_parameter_needs_the_turbofish`)*.

## Sizes are visible

Every type declaration is priced by `ckc sizes`, and nothing is padded to a
convenient boundary unless the machine requires it:

```
type Small                    1 B
newtype Meters                8 B
  = i64                       8 B
record Boxed                  9 B
  at: i64                     8 B
  tag: u8                     1 B
data Tree                     16 B
  the cases share one region: max(cases) + tag
```

`record Boxed` is **9 bytes**, not 16. A declaration the compiler cannot price
is reported *as* unbounded and never given a number.

---

**Next:** [Bindings and mutation](04-bindings.md)
