# plan_values_02.md — the settled value-type rules

This supersedes the earlier value-type plan (archived). It is not a log. It is the set of rules the
code must obey, stated once, plainly. When the code disagrees with this file,
the **code is wrong** (§5 lists where).

The goal is unchanged: rich value types — `Int` and the scalar families, `Char`,
`Bool`, `bit`, and every POD `newtype`/`record`/`data` (`String`/`List`/`Map` are
`newtype`s; plus any `record` product or `data` sum) — are **bounded, immutable
PODs** that cross a `fn` boundary by **one generic law** (and later the actor
boundary by the same law — §5 defers `send`; this chapter ships the `fn` half).
Zero new keywords, zero new floor leaves: scalar arithmetic/coercion is the
primitive-op tier (`iadd`, `ireduce`, `fadd`, …), never an intrinsic.

## 1. A value self-types. A slot has an annotation. Assignment coerces.

These six rules are the whole model. There are no exceptions and no per-type
special cases.

1. **A literal self-types from its own text alone.** `1` is an `Int`. `'a'` is a
   `Char`. `#121212` is a `Color`. Nothing — no annotation, ever — retypes a
   literal. (This is synthesis-only: the type comes from the value, never from a
   surrounding annotation.)

2. **An annotation is the type of the variable (the slot), never of the
   initializer.** In `let x: u8 = 1`, the `: u8` describes `x`. It says nothing
   about `1`.

3. **`let x: T = e` coerces `e`'s value into the `T` slot.** This is the *same*
   operation as the coercion turbofish `e::T` — one coercion, two surfaces (§1b).
   The slot form coerces into the variable's type; the turbofish coerces inline.

4. **Coercion is a *total* machine operation, or it is a type error — this one
   test governs rules 5–6.**
   - scalar → narrower: `ireduce` (low bits — truncates).
   - scalar → wider: `sextend` / `uextend` (signed / unsigned source).
   - same repr: identity.
   - container → same-constructor, **same-element-type** container (bound differs
     only): elements carry over when the source **measure** (count / byte length, §2)
     is `≤` the target bound — for a literal, a *construct-at-the-target-bound*, not a
     runtime copy. Only the real measure gates, never the bucket (`[1,2,3]` into
     `List<Int, 12>` fits by `3 ≤ 12`). A different element type, or a runtime
     container→container copy, is out of scope here (§5).

   A scalar narrow is *always* total (`ireduce` never fails), so it never errors. A
   container narrow is total only when it fits; **over-measure has no operation** —
   element-dropping is undefined — so it is a **type error (`E0715`)**, the same
   category as a `List` into a `String` slot: absence of an operation, never a range
   check.

5. **A total operation never guards, never raises, never range-errors — trust the
   programmer.** `let x: u8 = 258` is `258 & 0xFF` = `2`: no warning, no check —
   they asked for the low byte. Literals and runtime values alike (`let x: u8 = n`
   lowers to a runtime `ireduce`). This is *not* "coercion never errors" — it is the
   total half of §1.4; the non-total cases there still error.

6. **No type has its own gate.** `bit` truncates like every scalar: `let i: bit = 5`
   is `5 & 1` = `1` — no domain check, no `E0740`. "No type is exempt" forbids a
   *per-type special case*, not errors themselves (a container still fails §1.4 over
   its measure). `bit` gets no gate `ireduce` doesn't already impose.

## 1a. Coercion happens only where the target is written — the `fn` boundary never does.

A coercion is performed at exactly the two sites where the programmer *writes* the
target type: a `let` annotation (§1.2–§1.3) and the coercion turbofish `e::T` (§1b). Nowhere else.
In particular the **`fn` boundary is not a coercion site — in neither direction.**
An argument's type must already equal the parameter's type, *and* a returned
value's type must already equal the return type, or the programmer coerces it
explicitly with a turbofish. The boundary is symmetric: strict in, strict out.

**Arguments do not coerce.** `foo` wants a `u8`; each call site below is read on
its own (`✗` = rejected, `✓` = accepted):

```ck
fn foo(i: u8) -> u8 { i }

let x = 12         // x : Int  — unannotated, self-typed from `12`

foo(x)             // ✗ x is Int, foo wants u8 — the call coerces nothing
foo(x::u8)         // ✓ the coercion turbofish coerces x to u8 at the call site

foo(12)            // ✗ 12 is Int, and no target type is written at the call
foo(12::u8)        // ✓ the coercion turbofish coerces the literal to u8 at the call site
```

**The return does not coerce either.** The implicit-return expression must already
*be* the return type — `-> u8` is a contract to meet, not a slot that reshapes:

```ck
fn wrong() -> u8 {
    let i = 16     // i : Int
    i              // ✗ i is Int, the boundary won't coerce it to the u8 return
}

fn right() -> u8 {
    let i = 16     // i : Int
    i::u8          // ✓ the coercion turbofish coerces i to u8 as it leaves
}
```

The parameter and return types are the function's contract — §1 read in the
negative: a value is never *implicitly* reshaped to fit a slot it is handed to or
out of; the reshape is only ever the two written surfaces above.

**The call-site verbosity is accepted, not a defect to fix.** Strict-in means every
narrowed argument carries a coercion turbofish (`foo(x::u8)`) — the deliberate price of
"strict in, strict out," and *load-bearing*: the obvious "ergonomic fix" of letting
a call coerce its arguments is exactly the pin channel this plan deletes (the struck
third coercion row). Do not reintroduce it.

## 1b. Two turbofishes, told apart by the first character.

`::` after a value carries **two distinct operators**, and the character right
after it says which:

- **`x::<…>` — specialization.** Fills the still-unresolved generic parameters of
  a head `x` *already has*. It starts with `<`, never names a type, and **does not
  change the value** — it only tells the compiler what the unknowns are. Legal only
  when `x` has a generic to resolve.
- **`x::Name<…>` — coercion.** Converts `x`'s value into the fully-named target
  `Name<…>` (bare `Name` for a scalar). It starts with a letter and names the
  *whole* type. This is the §1.4 coercion surface — the `e::T` of §1.3.
  **"Fully-named" means fully *bound*, and an alias carries its bound** (owner,
  2026-07-17): `"hi"::String` is legal exactly because `String` IS `String<64>`
  (the locked alias supplies the bound). A generic with no bare alias must spell
  its arguments — there is no default `List`, so an empty list coerces as
  `[]::List<Int, 2>`, never bare `::List`.

So `n::u8` coerces `n` into `u8` (letter → coercion). `n::<u8>` is **not** "coerce
to u8": it is specialization, and a plain `Int` has no generic to fill, so it is
simply ill-formed. The two are not interchangeable spellings of one turbofish; they
are different operations that share only the `::` lead-in.

**The letter rule holds only when the receiver is a value** (owner, 2026-07-17).
`::` followed by a letter has a third reading the dichotomy above does not name:
member access on a module or type head (`Floor::mmap`, `Maybe::None`). The two
grammars are `<value>::<type>` (coercion) and `<type|module>::<member>` (access);
they share the `::` spelling and are told apart **at resolution** by what the
head names — a local/param value → coercion, a module/type → access. The parser
stays dumb and uniform; no case convention is enforced. (A distinct operator may
split the spellings someday; today it is `::` for both, resolved by the head.)

The empty formers (§2a) are the one place both surfaces meet on a single value:
`[]` is `List.Empty<T>`, so `[]::<Int>` **specializes** `T` while `[]::List<Int, N>`
**coerces** the empty into a bound-`N` list — two operators, two results.

**A populated former that re-bounds is a coercion, not a specialization** (owner,
2026-07-17): `[1, 2, 3]` self-types as `List<Int, 3>`, and `List<Int, 3>` is not
`List<Int, 12>` — changing the bound reshapes the value, so it is spelled with the
letter form, `[1, 2, 3]::List<Int, 12>`, and is fit-gated one-way: a 3-list fits
into a 12-list; a 12-list never fits into a 3-list.

## 2. An unannotated bound defaults to the `2^k` bucket.

An unannotated collection literal takes the bound
`bucket(measure) = smallest power of two ≥ measure`, with a floor of **2**
(`bucket(0..=2) = 2`, never `1`; a 1-element literal does not become the degenerate
`List<Int, 1>`). The **measure** is the exact extent: list element count, or
`String` UTF-8 byte length.

This is an **alignment / execution optimization** — power-of-two sizes are the
natural layout/alignment target and cap wasted capacity at **under 2×** (the `2^k`
ladder, not `16^k`, which wasted up to 16×). A `List<Int, 3>` is a pathological
size to codegen; `bucket(3) = 4`. It is **not** semantic headroom.

An **annotated** bound is taken verbatim, gated by the exact measure:
`let xs: List<Int, 12> = [1,2,3]` coerces because `3 ≤ 12`, and `xs` is
`List<Int, 12>`. The bucket applies only to the unannotated default.

## 2a. Tuples are positional and heterogeneous; lists are uniform.

Same self-typing rule (§1.1), two shapes:

- A **tuple** `(| a, b, c |)` self-types **positionally**: each component
  self-types on its own, and the components may differ.
  `(| 1, "hello", true |)` is `Tuple<Int, String<8>, Bool>`.
- A **list** is **homogeneous**: every element must have the *same* type, or the
  literal is a type error. `[1, "hello", true]` is rejected.
- A tuple type is an ordinary element type, so a list of like-shaped tuples is
  uniform and legal — its bound follows §2.
- **Two type-position spellings — never confused (owner, 2026-07-11).**
  `Tuple<T1, …, Tn>` is the **unnamed tuple** — the positional product above.
  `(| name1: T1, …, namen: Tn |)` is the **named tuple**: its components are
  addressed by name, making it record-*like*, but it is **sealed** — a named
  tuple can never be used in a trait (not a trait subject, not an impl target);
  a shape that needs traits is a `record`. The two are distinct types even over
  equal component lists: `(| position: u8, size: usize |)` is **not**
  `Tuple<u8, usize>`.
  **Internally, the named tuple is its own type carrying its `(label, type)`
  pairs (owner, 2026-07-17)** — labels are not cosmetic and must survive to
  lowering, so `t.position` resolves by name, a nonexistent component is a real
  diagnostic (never a silent `Unknown`), and the seal is a type-kind check. The
  positional `Tuple<…>` stays purely positional; if labels are ever needed where
  none were written, they may be **generated** (`value1, value2, …`) rather than
  the label channel being dropped.
- In **expression position** `(| e1, …, en |)` is always the **tuple literal**,
  and it types against either spelling of the slot:
  `let f: Tuple<u8, u8, u8> = (| 2, 3, 4 |)`.
- The **empty former `[]`** is not a value — it is shorthand for `List.Empty<T>`,
  the empty list with its element type `T` left open. With no element to infer `T`
  from (§1.1) and no slot to supply it, bare `[]` is **`E0713` — unresolved `T`**,
  not "a literal that won't self-type." A **slot** resolves `T`, by either surface
  of §1b: `[]::<Int>` **specializes** `T` (yielding `List.Empty<Int>`, a bound-`0`
  value); `[]::List<Int, N>` **coerces** the empty into a bound-`N` list; and a
  `let xs: List<Int, N> = []` annotation resolves `T` (and the bound) from the slot.
  None of these reopen the deleted pin channel — each is §1b resolving a genuine
  open generic.
- The **empty string `""`** is the parallel former, but shorthand for
  `String.EmptyString`, which has **no** generic parameter. So `""` is already a
  complete value: `let s = ""` is legal (`s : EmptyString`), with no slot and no
  `E0713`. It admits only the coercion surface (`""::String<N>`), never a `::<…>`
  specialization — there is nothing open to specialize. The asymmetry with `[]` is
  *derived* (`List.Empty<T>` has an open `T`, `String.EmptyString` has none), not a
  per-type carve-out — and it keeps the `String` / `EmptyString` split of
  `docs/types.md` exactly as written.

## 3. Worked examples (these are the law, not illustrations)

```ck
1                               // Int
'a'                             // Char
#121212                         // Color
[1, 2, 3]                       // List<Int, 4>    (measure 3 → bucket 4)
"hello"                         // String<8>       (5 bytes → bucket 8)
(| 1, "hello", true |)          // Tuple<Int, String<8>, Bool>    (positional, heterogeneous)

let t = (| 1, "hello", true |)
t is Tuple<Int, String<8>, Bool>           // true

[1, "hello", true]              // TYPE ERROR: list elements must be uniform
let xs2 = [ (| 1, "hello", true |), (| 1, "hello", true |) ]
xs2 is List<Tuple<Int, String<8>, Bool>, 2>     // true (uniform element; bound bucket(2)=2)

let x: u8   = 1                 // x : u8,   holds 0x01   (Int 1 coerced into a u8 slot)
let x: u8   = 258               // x : u8,   holds 2      (258 & 0xFF; no error)
let x: u8   = n                 // n:Int → runtime ireduce into the u8 slot
let y       = n::u8             // identical coercion, inline surface
let i: bit  = 5                 // i : bit,  holds 1      (5 & 1; no E0740)
let w: Int  = someU8            // widen: uextend into the Int slot

let xs       = [1, 2, 3]        // List<Int, 4>           (unannotated → bucket)
let xs: List<Int, 12> = [1,2,3] // List<Int, 12>          (3 ≤ 12, verbatim bound)
let s: String<24> = "hello"     // String<24>             (5 ≤ 24)
let bad: String<16> = [1,2,3]   // TYPE ERROR: List is not String — no coercion exists

let e0       = []               // E0713: [] = List.Empty<T>, T unresolved, no slot
let e1       = []::<Int>        // List.Empty<Int>        (T specialized; bound 0)
let e2       = []::List<Int, 4> // List<Int, 4>           (empty coerced to bound-4)
let s0       = ""               // EmptyString            (String.EmptyString; legal, no slot)
```

## 4. Crossing boundaries — the one generic law (unchanged goal)

A bounded POD lowers to a **fixed, ordered sequence of scalar words** (its
record-layout). The ABI passes and returns that sequence (Cranelift multi-value);
a scalar is the one-word degenerate case. There is **no `match type_name`**
anywhere — selection is on the value's width/shape, never its name.

There are **no pointers** anywhere in CkLang — no heap, no GC, no addresses. An
actor claims one **fenced** memory region; every value, `String` included, is a
**(position, length)** into that region, the position an **offset** relative to
the region base, never an address. A `let` names a position and a length.

**Shape carries which of a value's words are positions** (offsets whose
referenced bytes live elsewhere in the region) versus inline scalars — so a
`String`'s `(position, len)` is a *distinct shape* from a `Tuple<Int, Int>`'s
`(int, int)` even though both are two `I64` words. Selection is always on that
shape, never on the type name.

Crossing the actor boundary is therefore **one copy rule, no exception**: the
payload is built by copying the bytes named by each field's `(position, length)`
— a `String`'s content bytes travel inline in the buffer — and because every
position is *relative* to the region base, the receiver adopts the buffer at its
own base and every position rebases for free. A flat scalar POD and a `String`
obey the **same** rule; there is **no codec-vs-copy split** and no address word to
omit. The shape (recovered from the `receive` tag) gives the extent to copy. The
message payload is the ideal — and only — form.

Operators resolve through **declared traits** (`Add`/`Equals`/`Ord`/…) in CkLang
stdlib; the compiler invents no method and adds no leaf. `==` is structural over
the POD words.

## 4a. Lowering is direct — a value type *is* its Cranelift form.

No value type lowers through a **bridge**: there is no intrinsic, no runtime
helper, no per-type Rust function, no floor leaf. A value's machine form is a
Cranelift type (a scalar) or a fixed sequence of them (a POD). Lowering emits that
form and nothing else.

Every value type lowers by ONE rule — **by shape alone, never by name.** A
**scalar leaf** is an opaque `newtype` declared in `Floor.ck` carrying a
`{ size, signed, float }` machine-attribute block (slice_primitives.md); codegen
derives its Cranelift form by a generic function of those fields — `(float, size) →`
the rows below — so `i8`, `byte`, and a user's `newtype Celsius = f64` all reach the
machine the same way, with no per-name arm. A **`newtype`/`record`/`data`** over a
representation emits the ordered sequence of its fields' forms. `String`, `List`,
`Map` are `newtype`s (`docs/types.md:12`,`:155`), so the table is *illustration of
the law, not a closed list*. There is **no `Primitive` scalar tag** the checker
special-cases: a leaf is an ordinary `Ty::Nominal` with a `TypeId`, and its machine
facts live in its declaration, not in Rust (slice 2 collapses the old `Ty::Primitive`
variant into `Nominal`; the `Ty::String`/`Ty::EmptyString` collapse rides with this
value slice, which owns `String<N>`).

| value type | Cranelift form |
|---|---|
| `Int`, `i64`, `u64` | `I64` |
| `i32`, `u32` | `I32` |
| `i16`, `u16` | `I16` |
| `i8`, `u8` | `I8` |
| `Bool`, `bit` | `I8` |
| `Char` | `I32` |
| `f64` | `F64` |
| `f32`, `f8`, `f16` | `F32`  (f8/f16 share the f32 repr) |
| `String` | two words — `(position: I64, len: I64)` (offset into the actor's region, not an address) |
| POD `record` / `Tuple` | the ordered sequence of its fields' forms — no box, no header, no tag |

**Signedness is the leaf's `signed` field, not the word.** One `I8` word carries
both `i8` and `u8` (and `byte`); the leaf's declared `signed` selects the
*instruction* (`sextend`/`uextend`, `sdiv`/`udiv`), never a different representation.

## 4b. Operations lower through the trait to one machine instruction.

Every **root operation** resolves through its **declared operator-trait** to a
single `Floor.*` leaf that emits **one Cranelift instruction** — the trait/coherence
path (§4; `plan_operators.md`), never a compiler `BinOp`-match arm. The operation is
still *one* instruction and there is still no bridge and no runtime helper; what is
deleted is the **direct-codegen shortcut**, not the leaf. The leaf `intrinsic.iadd`
in the impl body *is* how "one operator → one instruction" is now expressed (owner
decision, 2026-07-10: the scalar ISA is a named `Floor.ck` leaf, `plan_intrinsics`;
arithmetic is `Add::add → Floor.iadd → intrinsic.iadd`, not direct emission).
Signedness is **which impl was written** (§4a) — it selects the leaf, never a
representation. (This table maps each operator to the leaf its impl calls; the
algebra each belongs to is §4c.)

| operator | lowers to | notes |
|---|---|---|
| `+` | `iadd` / `fadd` | |
| `-` (binary) | `isub` / `fsub` | |
| `-` (unary) | `ineg` / `fneg` | |
| `*` | `imul` / `fmul` | |
| `/` | `sdiv` / `udiv` / `fdiv` | int signedness from the tag |
| `%` | `srem` / `urem` | **integer only — there is no float `%`** |
| `<` `>` `<=` `>=` | `icmp` (`slt`/`ult`/…) / `fcmp` | |
| `==` `!=` | `icmp eq`/`ne` / `fcmp` | |
| `!` | `icmp eq 0` | value NOT |
| `&` | `band` | |
| `\|` | `bor` | |
| `^` | `bxor` | bitwise xor (now declared, precedence 3) |
| `~` | `bnot` | bitwise NOT |
| `<<` | `ishl` | |
| `>>` | `sshr` / `ushr` | signedness from the tag |

**Not root operations — short-circuit logic, power, string concat.** Three value
operations are *not* single instructions, so they are **not** on this tier and add
**no floor leaf** — two resolve through a declared trait to CkLang stdlib and one
lowers to the branch tier, never a compiler bridge:

- **Short-circuit `&&` / `||`** lower to the **branch tier**, not a bitwise op:
  `a && b` is `if a then b else false`, `a || b` is `if a then true else b` — the
  RHS is evaluated only when needed (as B6a shipped it). `band`/`bor` evaluate
  *both* operands, so they are precisely *not* the lowering — that is the whole
  point of short-circuit. (`!` stays a root op above: `icmp eq 0` is genuinely one
  instruction, no branch.)
- **Power — `pow(base, exp)`**, a stdlib function (there is no `iexp`/`fexp`
  instruction). It obeys "no branching" by requiring a **compile-time-constant
  exponent** and unrolling to straight-line multiplication (`pow(x, 4)` →
  `x*x*x*x`, which constant-folds when the base is const too). A runtime exponent
  is a separate, explicit stdlib function that owns its loop. **`^` is bitwise xor**
  (a declared operator, precedence 3 — a root op on the §4b table); power has **no
  operator symbol at all** and is never spelled `^`.
- **String concat — `++`** (`a ++ b`). Concatenation allocates a new `String` and
  copies, so it is not one instruction; `++` resolves through a declared trait to a
  one-shot stdlib concat over the arena. `+` stays **purely numeric** — it never
  means concat, so the two can never be confused. And `++` is **not** `..`: the
  double-dot is the range / spread sigil (`0..10`, `a..=b`, `[x, ..rest]`,
  `{ name, .. }`) — one sigil, one job — never concatenation.

## 4c. Three algebras, lexically disjoint.

Which algebra you are in is legible from the token alone:

- **Type algebra — WORDS.** `is`, `and`, `or`, `not` operate over **types**
  (membership and its boolean combinators): `x is Int and y is String`.
- **Value algebra — SYMBOLS.** `==`, `!=`, `||`, `&&` operate over **values**
  (equality and boolean logic on `Bool`): `a == b`, `p && q`.
- **Bitwise — SYMBOLS.** `|`, `&`, `<<`, `>>` operate over the **bits** of the
  integer / `bit` families: `flags & mask`, `n << 4`.

The split is **total in the token classes, not the enumerations**: the three lists
above name representative operators, not every one — the exhaustive per-operator
inventory is §4b. "Total" means the *classes* never collide: a word means you are
reasoning about *types*, a logical symbol means *value truth*, a bit symbol means
*bits* — `x is not Int`, `a && b`, and `a & b` can never be misread for one
another, and every operator lands in exactly one class.

## 4d. World-types are `newtype`s in `Types.ck` — not keywords, not Rust.

The rich real-world value types — `Color`, `Money`, `Length`, `Geo`, `Date`, … —
are the **point** of the value-type law, not decoration on it. An AI-first language
for real-world applications must carry money, coordinates, dates, and units as
first-class, machine-checked types the compiler can prove aren't confused — never
re-invented per app. They are declared as ordinary `newtype`s, and the three
declaration keywords — **`newtype`, `type`, `trait`** — are the first-class citizens
that express them. The compiler holds **no** `Color`/`Money` table: it learns these
types by compiling their source, exactly as it learns `List` and `String`.

- **They live in `Types.ck`.** `Types.ck` is one of the always-present built-in
  stdlib units (`docs/modules.md` "Stdlib") — compiled, cached, and linked into every
  build without being imported, its declarations in scope unqualified, alongside
  `Floor.ck` / `Alloc.ck` / `Types.ck` / `Prelude.ck` / `Operators.ck`. It is real
  CkLang lowered through the ordinary pipeline, **not** a Rust module. Registering the
  value-world-types there is what closes the "until the stdlib registers the built-in
  `List`" gap (`docs/syntax.md`) for them: a `#…`/`$…`
  literal types to `Unknown` until `Types.ck` declares `Color`/`Money`, then to the
  concrete newtype.
- **They are not keywords** (owner decision, this plan). `Color`/`Money`/`Geo` are
  ordinary identifiers resolved through the name path against `Types.ck`, not
  reserved words in `ck_lex/keywords.rs`. Reserving them would break any program that
  names a binding `color` and would contradict the "nothing is special" lock — a
  world-type is a `newtype` like the one a user writes.
- **Distinctness is a type-level tag** (the locked named-lowercase-parameter
  mechanism, `docs/traits.md` `newtype Role<tag: …>`). `newtype Money<currency:
  Currency>` and `newtype Length<unit: Unit>` make `Money<USD>` ≠ `Money<EUR>` and
  `Length<Inch>` ≠ `Length<Mm>` *at the type level*. So `fn charge(m: Money<USD>)`
  handed a `Money<EUR>` is a **compile error** — by §1a (the `fn` boundary coerces
  nothing), and later the actor boundary the same way. The real-world-bug class —
  mixed currencies, mixed units — becomes a type error the compiler and the meta
  stream both see.
- **Conversion is first-class but explicit**, never implicit. `Money<USD>` →
  `Money<EUR>` or `Length<Mm>` → `Length<Inch>` is *not* a coercion (no machine op;
  it is arithmetic on a rate/factor), so it does not ride the `::T` coercion path. It
  resolves through a declared trait to `Types.ck` — the §4b "not root operations"
  tier, beside `++` and `pow`. The explicitness *is* the safety: an implicit unit
  conversion at a boundary would reintroduce the "strict in, strict out" law (§1a)
  this plan just locked.
- **The literal pipeline is end-to-end.** A world-type literal is a first-class value
  that traverses every stage: **lex** — the sigil-bearing literal (`#12121200`,
  `$12.15`, `EUR45,12`, a geo literal) is one token; **parse** — a literal expression
  node; **type-check** — it self-types (§1.1) to its `Types.ck` newtype (`#…` →
  `Color`, `$…` → `Money<USD>`) from the literal text alone; **lower** — to the
  newtype's representation by the value-type law (§4a): `Color` → a packed `I32`/`I64`,
  `Money<c>` → `I64` minor units, `Geo` → the two-word `(f64, f64)` sequence. No
  bridge, no intrinsic, no per-literal arm.

**The literal mechanism is settled in [`plan_literals.md`](plan_literals.md).** A
`newtype` claims its literal by composing a **`Literal` trait** (`markers` +
a bounded-regular `pattern` with named captures + a const-evaluable `from_literal`),
declared in `Types.ck` — the binding is CkLang data, never a Rust `sigil → type`
table; the lexer is a generic, content-free bounded-regular engine. The one
remaining open fork is the exact pattern DSL (that doc's §3) — a small grammar to
ratify, no longer undesigned surface.

## 5. Where the code must change to obey this file

The code currently diverges. Fixing it *is* the work; do not fix it by adding a
case — every item below is closed by making the code match §1–§2, generically.

- **`ck_types::check_block::initializer_pins_to`** retypes the literal to the
  annotation. Delete it. The literal keeps its self-type (§1.1); the binding
  coerces the value into the slot (§1.3).
- **`ck_types::check_bit_literal_domain` + `E0740`** reject out-of-domain `bit`.
  Delete both. `bit` truncates (§1.6).
- **`[1,2,3]` synthesizes `List<Int, 3>`** (exact count). It must be the `2^k`
  bucket (§2).
- **`String` has no size parameter.** Add `String<N>` so the bucket law and the
  fit-coercion apply to text exactly as to lists (§2).
- **`E0715` (list literal over its annotated bound) stays.** It is not a §1.5 range
  guard — it is the absence-of-a-total-operation error of §1.4 (over-measure has no
  coercion), the same category as `List`-into-`String`. Step 4's `Some(bound)` arm is
  unchanged precisely because this error is correct; only the diagnostic's framing (a
  *missing operation*, not a *range check*) is what §1.4 pins.
- **The ≤1-instruction coercion law (owner ruling, 2026-07-19 — supersedes the
  earlier blanket deferral).** The one coercion node performs reshapes of **at most
  one instruction**, decided by shape, never by name:
  - a **scalar convert** (`ireduce`, `fcvt_from_sint`, …) is one instruction — built;
  - an **identity retype** — a coercion between two types whose lowered word layout
    is identical (`ValueRepr` equality; e.g. the `String<6> → String<64>` widening:
    the same `(position, len)` pair, the bound is type-level only) — is **zero**
    instructions and lowers as a no-op. Fit-gating (§1.4, one-way widening) is
    checked before lowering; the lowering itself changes nothing.
  - anything needing **more than one instruction** (an inline-capacity container
    re-bound — a copy loop over a dynamic length) is **permanently not compiler
    machinery**: when a program needs it, it is written as ordinary stdlib CkLang
    over `Alloc`. Re-classed from "deferred compiler work" to "future library
    code" — the intrinsic test (`plan_intrinsics`) applied to coercions.
- **Actor-boundary crossing does not lower** (`send` is unsupported). Deferred to
  the runtime `send` work — recorded, not worked around.

There is **one** coercion, **one** default-bound rule, **one** boundary ABI. If a
fix introduces a second path for a specific type, it is wrong.

---

# Implementation plan — align the code to §1–§4

*All source paths below are relative to `src/rust/crates/` — e.g.
`ck_types/src/check_block.rs` is `src/rust/crates/ck_types/src/check_block.rs`.*

**Working policy for this chapter.** We delete wrong code unceremoniously. No
backwards compatibility. **Reducing code beats keeping tests green** — a test that
encodes the old (wrong) model is itself wrong and is deleted, not preserved. The
beauty of the compiler outranks any existing implementation. Every step below is
a determined consequence of §1–§4; where the implementation surfaces a genuine
fork the rules leave open, it goes to the owner at that step — nothing in this
plan is such a fork.

## Reduction budget — this refactor only subtracts

The **core refactor (Steps 1–4) is a net deletion by construction**; Step 5 adds
deliberate surface (`String<N>`'s representation) — but it adds **no branches**.
The two expectations below apply at different scopes; the orchestrator holds each
step to the one that governs it. (The old Step 6 — the `Types.ck` world-types and
their literal front-end — is relocated to plan.md slice 8.)

1. **Lines go down, not up — Steps 1–4 only.** That collapse *deletes* named code —
   `initializer_pins_to`, the `synth_let_stmt` pin branch, `check_bit_literal_domain`
   + `e0740`, `lit_int_ty`, `lit_float_ty`, `Primitive::accepts_int_literal` — and
   *adds* only **two** small things: the single `coerce(…)` entry (which
   **generalizes an existing** function — not new surface) and `bucket(…)`. If a
   Step 1–4 diff is net-positive in lines, it skipped a deletion — find it before
   merging. Step 5 is exempt from this line: it is net-additive on purpose
   (`String<N>`'s nominal migration), and expectation 2 is what gates it instead.

2. **Branches go down, never up — and never diverge (all six steps).** The number of
   distinct code paths that carry "a value into a written target" must go **3 → 1**,
   and stay 1.
   No step may introduce **(a)** a `match`/`if` arm keyed on a **type name**,
   **(b)** an arm keyed on the **surface** (turbofish vs `let` vs literal vs local),
   or **(c)** a per-type **fast path** that sidesteps the one `coerce`. Each of
   those is *divergence* — the exact failure this refactor exists to delete. If
   closing a gap seems to need a new branch, the branch is wrong: the generic
   `coerce` / `bucket` / value-type law already covers it (§5 — "one coercion, one
   default-bound rule, one boundary ABI"). More operators, fewer arms.

Done-state is **not** "tests pass." Steps 1–4: tests pass **and** the touched crates
hold fewer lines — a green build that *grew* the compiler there has failed. Every
step: tests pass **and no new type-name/surface branch was added** — surface may
grow, the decision tree may not. (Mechanize that invariant — a forbidden
`match`-on-stdlib-type-name check — in `ck_driver/tests/architecture/main.rs` if you
want it enforced, not just reviewed.)

## The single fact everything hangs on

The checker→lowering contract is: the checker records each literal node's `Ty`
into `TypeckResults.types: HashMap<ExprId, Ty>` (`ck_types/src/check.rs:60`), and
lowering re-derives the machine width **solely** from that recorded `Ty`
(`lit_int_ty` at `ck_lower/src/lower/binop_lower.rs:331`, `lit_float_ty` at
`:316`). The width of a value is wherever its `Ty` says.

The **wrong mechanism** is the *pin channel*: for `let x: T = e` and for a
coercion turbofish `e::T`, the checker **retypes the literal itself to `T`** — so the
node for `1` is recorded as `u8`. That is exactly what §1.1 forbids (a literal
self-types; nothing retypes it). Everything below replaces the pin channel with a
**coercion node**: the literal keeps its intrinsic `Ty`, and a single coercion
carries its value into the target slot.

## The one architectural move — pin channel → one coercion node

Today, three mechanisms do what §1 says is one operation:

1. **literal turbofish** `21::u8` — width folded into `ConstVal::Int{ty}` via
   `lit_int_ty`; no coercion node (`ck_lower/src/lower.rs:297`).
2. **local turbofish** `a::u8` — a real `ScalarConvert` node
   (`convert_lower.rs:39`/`:64`), hard-wired to a `Resolution::Local` operand.
3. **`let x: T = e`** — *neither*; `lower_let_binder` emits no coercion
   (`record_lower.rs:326`) and leans entirely on the checker's pin.

Target state: **one** value-level entry `coerce(lowered: ExprId, from: ScalarTy,
to: ScalarTy)` that wraps an already-lowered `ExprId` in a `ScalarConvert` (or
folds it away when `from == to`). The op-selection half already exists and is
generic — `apply_scalar_convert` (`ck_codegen/src/binding.rs:242`:
`ireduce`/`sextend`/`uextend`/identity). Every surface calls the one entry, each
supplying the target from where its type lives:

| surface | source `from` | target `to` |
|---|---|---|
| coercion turbofish `e::T` | operand's recorded/intrinsic `Ty` | the turbofish node's `Ty` |
| `let x: T = e` | initializer's recorded `Ty` | the binder local's `Ty` (`types.locals`) |

There is **no third row.** The `fn` boundary is *not* a coercion surface (§1a) —
neither an argument nor a returned value is implicitly reshaped; both are met by an
explicit turbofish, which is already the first row. A future "coerce the arg into
the param" path would reintroduce the pin channel this move exists to delete.

A literal lowers at its **intrinsic** width (`Int`/`F64`); if the target differs
it is wrapped in the same coercion — Cranelift constant-folds it, so `21::u8` is
still a single `iconst.i8 21`, no path and no perf cost. Because a narrow width is
never baked into a const, **`lit_int_ty`, `lit_float_ty`, and
`Primitive::accepts_int_literal` (the `is_integer() || Bit` hack) are deleted.**
Literal and local, turbofish and slot, all take the one `ScalarConvert`. Any
per-case "fast path" that skips it is a second path for a specific type, which §5
forbids.

## Step 1 — delete the pin channel (`ck_types`)

- `ck_types/src/check_block.rs`: delete `initializer_pins_to` (def `:338`, sole
  call `:243`) and the whole special branch in `synth_let_stmt` (`:242–260`) that
  records the annotation onto the initializer. What remains is the ordinary path:
  synth the initializer at its own type, binder type = `annotation.unwrap_or(value_ty)`
  (`:264`) — the slot keeps the annotation, the literal keeps its self-type.
- `ck_types/src/value_turbofish.rs`: `synth_numeric_literal` (`:260`) must stop
  *pinning the literal to the target*; the turbofish **expression's** result type
  is the target, the inner literal stays `Int`/`F64`.
  Reshape `numeric_pin_matches` (`:321`) accordingly (an int literal coerces to
  the integer-repr scalars incl. `Char`/`bit`; a float literal to the float
  family; cross-class int↔float stays rejected — there is no `ireduce` between
  them). `synth_local_ref` (`:190`) already assigns the pin as the node type —
  keep, it is the coercion result.

## Step 2 — one coercion node in lowering (`ck_lower` / `ck_codegen`)

- Generalize `scalar_conversion_tags`/`lower_scalar_convert` (`convert_lower.rs:39`,
  `:64`) from a `Resolution::Local`-only path into a value-level
  `coerce(lowered_value, from, to)` that wraps an arbitrary already-lowered
  `ExprId`. Callers: `lower_ref_expr` (`payload_lower.rs:73`) and `lower_let_binder`
  (`record_lower.rs:347`).
- `lower_let_binder`: read the binder's target `Ty` from `self.types.locals`
  (available today, currently unused here) and coerce the lowered initializer into
  it. This is the half-line that makes `let x: u8 = 258` actually truncate.
- Delete `lit_int_ty`/`lit_float_ty` (`binop_lower.rs:316`, `:331`); `lower_lit`
  (`lower.rs:297`) emits the intrinsic-width const only. `apply_scalar_convert`
  (`binding.rs:242`) is unchanged — it already serves every case.

## Step 3 — `bit` truncates: delete the domain gate

Pure deletion, no replacement (§1.6):
- `ck_types/src/check_block.rs`: delete `check_bit_literal_domain` (`:368`) and its
  call (`:250`).
- `ck_types/src/check_lit.rs`: delete the call (`:65`).
- `ck_types/src/diag/values.rs`: delete `e0740` (`:12–29`); keep `e0741` (it is the
  B6 logical-operator diag, unrelated). Drop `e0740` from the re-export
  (`diag.rs:797`).
- Delete the now-stale `E0740` comments (`layout.rs:140`,
  `ck_driver/tests/runtime_registry.rs:313`, `primitive.rs:47`/`:184`). No golden
  test asserts E0740 (none exists), so nothing else to remove.

## Step 4 — unannotated bound = the `2^k` bucket (§2)

- `ck_types/src/value_turbofish.rs:106`: the `None => elem_tys.len() as u64` arm
  becomes `None => bucket(elem_tys.len() as u64)`. A turbofish/annotated bound is
  still taken verbatim and gated by the *exact* measure (the `Some(bound)` arm at
  `:100` is unchanged — fit uses the real count, never the bucket).
- Add `bucket(measure) = smallest power of two ≥ measure` (floor `2`, so
  `bucket(0..=2) = 2` — never `1`; a 1-element literal does not become the
  degenerate `List<Int, 1>`) as one small function (no such logic exists anywhere
  today). `Ty::Value`/`ConstValue::Int` already carry an arbitrary
  `u64`, so nothing downstream changes.

## Step 5 — `String<N>` (the larger change, sequenced last)

String has **no** bound representable today: it is the nullary `Ty::String` /
`Ty::EmptyString` (`ck_types/src/ty.rs:26`,`:28`), not a `Primitive`, not a
nominal. The bucket law (§2) and the fit-coercion (§1) require a size.

`String` is not a compiler entity to be *built*: it is declared
`newtype String<size: Size>` (`docs/types.md:12`; the locked named-lowercase-
parameter mechanism, `:137` — the full law is `plan_parameters.md`) — the *same*
type-level `size` slot that gives `List<T, size>` its bound and its `xs.size` field. The end state is that stdlib
`newtype` resolved like any other, and in `Ty` terms `String` becomes
`Ty::Nominal { "String", [Ty::Value size] }` — exactly the shape the generic
nominal path already uses for `List`, so one bound machinery serves both and
`String<N>` reuses `list_literal_nominal` / `ConstValue::Int`. The bespoke
`Ty::String` variant is **deleted**; String is not a bespoke type (CLAUDE.md lock —
it lowers by the same generic value-type law as every POD `newtype`). The blast
radius is the price of that law: `check_lit.rs:34` (String synthesis),
`assignable.rs`, `render.rs`, and the `ck_lower` layout/arena string sizing all move
onto the nominal shape.

`Ty::EmptyString` (the `""` singleton) and the two-word `(position,len)` handle in
lowering are work items under that representation — folded into the same nominal
law, not a String-special carve-out.

## Step 6 — relocated to the prelude slice (plan.md slice 8)

**The `Types.ck` world-types + the literal pipeline are no longer part of this
slice.** They depend on the trait tier, the operator tier, and the pattern DSL —
all of which land at or after the prelude slice — so this slice cannot complete
them, and its definition-of-done stops at **Step 5**. The value-type *law* they
obey stays here (§4d); the *implementation* moves to **plan.md slice 8 (prelude —
the world value-types)**, which reuses this slice's `String<N>`
newtype-with-a-bound path (`Ty::Nominal` + the `size` type-level param).

## Ordering & test policy

Steps **3 and 4 are independent** and land first (pure deletion / one-line
bucket). Steps **1 and 2 are the same change and land together** — deleting the
pin channel (Step 1) without the coercion node (Step 2) leaves annotated `let`s
storing an `I64` into a narrow slot, so they are one commit. Step 5 (`String<N>`)
depends on nothing in Steps 1–4 and is the **last step of this slice**. (The old
Step 6 — `Types.ck` + world-type literals — is relocated to plan.md slice 8, which
reuses this slice's `String<N>` newtype-with-bound path.)

As tests break: a test that asserts the **old model** (a literal typed as its
annotation; `E0740`; `List<Int, 3>` from `[1,2,3]`) is **deleted or rewritten to
the settled model** — never kept alive. Corpus `*_run.rs` gates that prove real
runtime behavior (a `u8` crosses a `fn`, truncation is genuine) are **updated** to
the new surface and must still pass end-to-end.
