# plan_values_02.md — the settled value-type rules

This supersedes `plan_values.md`. It is not a log. It is the set of rules the
code must obey, stated once, plainly. When the code disagrees with this file,
the **code is wrong** (§5 lists where).

The goal is unchanged: rich value types (`Int` and the scalar families, `Char`,
`Bool`, `bit`, `String`, and every POD `record`/`data` — `Color`, `Money`,
`Tuple`, `Date`, …) are **bounded, immutable PODs** that cross a `fn` boundary
and an actor boundary by **one generic law**. Zero new keywords. Zero new floor
leaves — scalar arithmetic/coercion is the primitive-op tier (`iadd`, `ireduce`,
`fadd`, …), never an intrinsic.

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
   operation as the turbofish `e::<T>` — one coercion, two surfaces. The slot
   form coerces into the variable's type; the turbofish coerces inline.

4. **Coercion is a defined machine operation, and only that.**
   - scalar → narrower scalar: `ireduce` (keep the low bits — it truncates).
   - scalar → wider scalar: `sextend` (signed source) / `uextend` (unsigned).
   - same repr: identity (no op).
   - container → same-constructor container with a fitting bound: element-wise.

   Where **no** machine operation exists — a `List` value into a `String` slot —
   there is nothing to lower, so it is a **type error**. That is not a range
   check; it is the absence of an operation.

5. **Coercion never guards, never raises, never range-errors. Trust the
   programmer.** `let x: u8 = 258` is `258 & 0xFF` = `2`. No warning, no error, no
   runtime check. The programmer asked for a `u8` slot; they get the low byte.
   This holds for literals *and* runtime values identically — `let x: u8 = n`
   where `n: Int` lowers to a runtime `ireduce`.

6. **No type is exempt.** `bit` truncates like everything else: `let i: bit = 5`
   is `5 & 1` = `1`. There is **no** `bit` domain check, no `E0740`, no
   per-type gate anywhere.

## 1a. Coercion happens only where the target is written — function arguments do not.

A coercion is performed at exactly the two sites where the programmer *writes* the
target type: a `let` annotation (§1.2–§1.3) and a turbofish `e::<T>`. Nowhere else.
In particular a **function call is not a coercion site** — an argument's type must
already equal the parameter's type, or the caller coerces it explicitly at the
call.

```ck
fn foo(i: u8) -> u8 { i }

fn main() -> u8 {
    let x = 12;      // x : Int          (unannotated default — its own self-type)
    foo(x);          // COMPILE ERROR    — Int is not u8; a call coerces nothing
    foo(x::<u8>);    // OK               — the turbofish coerces at the call site
    foo(12);         // COMPILE ERROR    — the literal is Int; no target written here either
    foo(12::<u8>);   // OK

    // just a note, the last call: foo(12::<u8>) is the return call, the result of foo needs to 
    // align with the return type because of the implicit return rule.
}
```

The parameter type is the callee's contract; meeting it is the caller's job. This
is §1 read in the negative — a value is never *implicitly* reshaped to fit a slot
it is handed to; the reshape is only ever the two written surfaces above.

## 2. An unannotated bound defaults to the `16^k` bucket.

An unannotated collection literal takes the bound
`bucket(measure) = smallest 16^k ≥ measure` (`16, 256, 4096, …`). The **measure**
is the exact extent: list element count, or `String` UTF-8 byte length.

This is an **alignment / execution optimization** — power-of-16 sizes are what
the compiler and layout are tuned for; a `List<Int, 3>` is a pathological size to
codegen. It is **not** semantic headroom.

An **annotated** bound is taken verbatim, gated by the exact measure:
`let xs: List<Int, 12> = [1,2,3]` coerces because `3 ≤ 12`, and `xs` is
`List<Int, 12>`. The bucket applies only to the unannotated default.

## 2a. Tuples are positional and heterogeneous; lists are uniform.

Same self-typing rule (§1.1), two shapes:

- A **tuple** `(| a, b, c |)` self-types **positionally**: each component
  self-types on its own, and the components may differ.
  `(| 1, "hello", true |)` is `Tuple<Int, String<16>, Bool>`.
- A **list** is **homogeneous**: every element must have the *same* type, or the
  literal is a type error. `[1, "hello", true]` is rejected.
- A tuple type is an ordinary element type, so a list of like-shaped tuples is
  uniform and legal — its bound follows §2.

## 3. Worked examples (these are the law, not illustrations)

```ck
1                               // Int
'a'                             // Char
#121212                         // Color
[1, 2, 3]                       // List<Int, 16>   (measure 3 → bucket 16)
"hello"                         // String<16>      (5 bytes → bucket 16)
(| 1, "hello", true |)          // Tuple<Int, String<16>, Bool>   (positional, heterogeneous)

let t = (| 1, "hello", true |)
t is Tuple<Int, String<16>, Bool>          // true

[1, "hello", true]              // TYPE ERROR: list elements must be uniform
let xs2 = [ (| 1, "hello", true |), (| 1, "hello", true |) ]
xs2 is List<Tuple<Int, String<16>, Bool>, 16>   // true (uniform element; bound bucket(2)=16)

let x: u8   = 1                 // x : u8,   holds 0x01   (Int 1 coerced into a u8 slot)
let x: u8   = 258               // x : u8,   holds 2      (258 & 0xFF; no error)
let x: u8   = n                 // n:Int → runtime ireduce into the u8 slot
let y       = n::<u8>           // identical coercion, inline surface
let i: bit  = 5                 // i : bit,  holds 1      (5 & 1; no E0740)
let w: Int  = someU8            // widen: uextend into the Int slot

let xs       = [1, 2, 3]        // List<Int, 16>          (unannotated → bucket)
let xs: List<Int, 12> = [1,2,3] // List<Int, 12>          (3 ≤ 12, verbatim bound)
let s: String<24> = "hello"     // String<24>             (5 ≤ 24)
let bad: String<16> = [1,2,3]   // TYPE ERROR: List is not String — no coercion exists
```

## 4. Crossing boundaries — the one generic law (unchanged goal)

A bounded POD lowers to a **fixed, ordered sequence of scalar words** (its
record-layout). The ABI passes and returns that sequence (Cranelift multi-value);
a scalar is the one-word degenerate case. There is **no `match type_name`**
anywhere — selection is on the value's width/shape, never its name.

- A **pointer-free** POD serializes across an actor boundary by copying its
  fixed words (it is the ideal message payload).
- A **String-backed** POD carries a pointer, so it serializes by the codec path
  (transmit `len` + content bytes, never the raw pointer word) — the one
  deliberate exception.

Operators resolve through **declared traits** (`Add`/`Eq`/`Ord`/…) in CkLang
stdlib; the compiler invents no method and adds no leaf. `==` is structural over
the POD words.

## 4a. Lowering is direct — a value type *is* its Cranelift form.

No value type lowers through a **bridge**: there is no intrinsic, no runtime
helper, no per-type Rust function, no floor leaf. A value's machine form is a
Cranelift type (a scalar) or a fixed sequence of them (a POD). Lowering emits that
form and nothing else.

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
| `String` | two words — `(ptr: I64, len: I64)` |
| POD `record` / `Tuple` | the ordered sequence of its fields' forms — no box, no header, no tag |

**Signedness is on the type tag, not the word.** One `I8` word carries both `i8`
and `u8`; the sign selects the *instruction* (`sextend`/`uextend`, `sdiv`/`udiv`),
never a different representation.

## 4b. Operations lower directly — one operator, one machine instruction.

Every **root operation** on a value type is a **single Cranelift instruction** — no
bridge, no intrinsic, no floor leaf, no stdlib call. Signedness is read from the
type tag (§4a); it selects the instruction, never a representation. (This table is
the lowering map; the algebra each operator belongs to is §4c.)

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
| `&&` `\|\|` | `band` / `bor` | boolean, on `Bool` operands (short-circuit semantics is a separate question) |
| `!` | `icmp eq 0` | value NOT |
| `&` | `band` | |
| `\|` | `bor` | |
| `~` | `bnot` | bitwise NOT |
| `<<` | `ishl` | |
| `>>` | `sshr` / `ushr` | signedness from the tag |

**Not root operations — power and string concat.** Two value operations are *not*
single instructions, so they are **not** on this tier; they resolve through a
declared trait to CkLang stdlib, never a compiler bridge:

- **Power — `pow(base, exp)`**, a stdlib function (there is no `iexp`/`fexp`
  instruction). It obeys "no branching" by requiring a **compile-time-constant
  exponent** and unrolling to straight-line multiplication (`pow(x, 4)` →
  `x*x*x*x`, which constant-folds when the base is const too). A runtime exponent
  is a separate, explicit stdlib function that owns its loop. **`^` is reserved /
  unused** — power is never spelled `^`.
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

The split is total: a word means you are reasoning about *types*, a logical symbol
means *value truth*, a bit symbol means *bits* — `x is not Int`, `a && b`, and
`a & b` can never be misread for one another.

*(The `==`/`!=`/`<`/`>` machine map and the bitwise instruction map fold into §4b
once §4b's inventory is settled.)*

## 5. Where the code must change to obey this file

The code currently diverges. Fixing it *is* the work; do not fix it by adding a
case — every item below is closed by making the code match §1–§2, generically.

- **`ck_types::check_block::initializer_pins_to`** retypes the literal to the
  annotation. Delete it. The literal keeps its self-type (§1.1); the binding
  coerces the value into the slot (§1.3).
- **`ck_types::check_bit_literal_domain` + `E0740`** reject out-of-domain `bit`.
  Delete both. `bit` truncates (§1.6).
- **`[1,2,3]` synthesizes `List<Int, 3>`** (exact count). It must be the `16^k`
  bucket (§2).
- **`String` has no size parameter.** Add `String<N>` so the bucket law and the
  fit-coercion apply to text exactly as to lists (§2).
- **Actor-boundary crossing does not lower** (`send` is unsupported). Deferred to
  the runtime `send` work — recorded, not worked around.

There is **one** coercion, **one** default-bound rule, **one** boundary ABI. If a
fix introduces a second path for a specific type, it is wrong.

---

# Implementation plan — align the code to §1–§4

**Working policy for this chapter.** We delete wrong code unceremoniously. No
backwards compatibility. **Reducing code beats keeping tests green** — a test that
encodes the old (wrong) model is itself wrong and is deleted, not preserved. The
beauty of the compiler outranks any existing implementation. Every step below is
a determined consequence of §1–§4; where the implementation surfaces a genuine
fork the rules leave open, it goes to the owner at that step — nothing in this
plan is such a fork.

## The single fact everything hangs on

The checker→lowering contract is: the checker records each literal node's `Ty`
into `TypeckResults.types: HashMap<ExprId, Ty>` (`ck_types/src/check.rs:60`), and
lowering re-derives the machine width **solely** from that recorded `Ty`
(`lit_int_ty` at `ck_lower/src/lower/binop_lower.rs:331`, `lit_float_ty` at
`:316`). The width of a value is wherever its `Ty` says.

The **wrong mechanism** is the *pin channel*: for `let x: T = e` and for a
turbofish `e::<T>`, the checker **retypes the literal itself to `T`** — so the
node for `1` is recorded as `u8`. That is exactly what §1.1 forbids (a literal
self-types; nothing retypes it). Everything below replaces the pin channel with a
**coercion node**: the literal keeps its intrinsic `Ty`, and a single coercion
carries its value into the target slot.

## The one architectural move — pin channel → one coercion node

Today, three mechanisms do what §1 says is one operation:

1. **literal turbofish** `21::<u8>` — width folded into `ConstVal::Int{ty}` via
   `lit_int_ty`; no coercion node (`ck_lower/src/lower.rs:297`).
2. **local turbofish** `a::<u8>` — a real `ScalarConvert` node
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
| turbofish `e::<T>` | operand's recorded/intrinsic `Ty` | the turbofish node's `Ty` |
| `let x: T = e` | initializer's recorded `Ty` | the binder local's `Ty` (`types.locals`) |
| *(later)* fn arg / return | argument's `Ty` | the param / return `Ty` |

A literal lowers at its **intrinsic** width (`Int`/`F64`); if the target differs
it is wrapped in the same coercion — Cranelift constant-folds it, so `21::<u8>` is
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

## Step 4 — unannotated bound = the `16^k` bucket (§2)

- `ck_types/src/value_turbofish.rs:106`: the `None => elem_tys.len() as u64` arm
  becomes `None => bucket(elem_tys.len() as u64)`. A turbofish/annotated bound is
  still taken verbatim and gated by the *exact* measure (the `Some(bound)` arm at
  `:100` is unchanged — fit uses the real count, never the bucket).
- Add `bucket(measure) = smallest 16^k ≥ measure` as one small function (no such
  logic exists anywhere today). `Ty::Value`/`ConstValue::Int` already carry an
  arbitrary `u64`, so nothing downstream changes.

## Step 5 — `String<N>` (the larger change, sequenced last)

String has **no** bound representable today: it is the nullary `Ty::String` /
`Ty::EmptyString` (`ck_types/src/ty.rs:26`,`:28`), not a `Primitive`, not a
nominal. The bucket law (§2) and the fit-coercion (§1) require a size.

`String` is re-represented as `Ty::Nominal { "String", [Ty::Value size] }`,
exactly mirroring `List` — one bound machinery for both, and `String<N>` reuses
`list_literal_nominal` / `ConstValue::Int`. The bespoke `Ty::String` variant is
**deleted**; String is not a bespoke type (CLAUDE.md lock — it lowers by the same
generic value-type law as every POD). The blast radius is the price of that law:
`check_lit.rs:34` (String synthesis), `assignable.rs`, `render.rs`, and the
`ck_lower` layout/arena string sizing all move onto the nominal shape.

`Ty::EmptyString` (the `""` singleton) and the two-word `(ptr,len)` handle in
lowering are work items under that representation — folded into the same nominal
law, not a String-special carve-out.

## Ordering & test policy

Steps **3 and 4 are independent** and land first (pure deletion / one-line
bucket). Steps **1 and 2 are the same change and land together** — deleting the
pin channel (Step 1) without the coercion node (Step 2) leaves annotated `let`s
storing an `I64` into a narrow slot, so they are one commit. Step 5 (`String<N>`)
is last — the largest blast radius, and it depends on nothing in Steps 1–4.

As tests break: a test that asserts the **old model** (a literal typed as its
annotation; `E0740`; `List<Int, 3>` from `[1,2,3]`) is **deleted or rewritten to
the settled model** — never kept alive. Corpus `*_run.rs` gates that prove real
runtime behavior (a `u8` crosses a `fn`, truncation is genuine) are **updated** to
the new surface and must still pass end-to-end.
