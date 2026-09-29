# Problem class: the compiler ACCEPTS programs it must refuse

**Cells: 9** · **Severity: this is the only class where the compiler lies.**

Every other class ends in a refusal — an error code, a lowering gap, a backend
complaint. Loud, honest, and safe. This class ends in **exit 0**. A program that
CkLang's own laws say is malformed compiles, runs, and produces a number, and in
two cells the number is *wrong*.

Law 4 says over-cover is as wrong as under-cover. These nine cells are the
over-cover side of the compiler, and they are the ones that can silently
miscompile `ckc.ck`.

## The mechanism

Six distinct holes. Four sit in the type stage and share one shape, a check
that is simply never run. Two do not, and the class name says "the compiler
accepts bad programs", which is a symptom rather than a stage. Both live
miscompiles are among the two, so the blast radius reaches past the front end:

1. **Type positions are not name-resolved at all.** A name in type position that
   resolves to nothing is not an error; it lifts to `Ty::Unknown` and everything
   downstream agrees with everything. (Since 2026-09-29 every DECLARED type
   position, used or not, is refused with E0301 by `ck_types::lift::type_heads`;
   a type inside a `fn` body is still not read.)
2. **`assignable` is never called on a `let`.** The annotation is decorative.
   (Since 2026-09-29 a value of another scalar class is refused, E0702, and
   so is a record of another record type; two other non-scalar types, a tuple
   into a scalar, are still not compared.)
3. **A type ARGUMENT does not discriminate assignability.** `Money<EUR>` and
   `Money<USD>` compare equal, defeating the entire reason the currency is a
   type parameter.
4. **`T::M` over a record does not project.** It lifts to `Unknown`, and worse,
   a like-named top-level nominal can capture it.
5. **The constant-fold path checks the index in one direction only.** E0756
   fires above the bound and nothing fires below it, so `xs[0 - 1]` folds to a
   number that names no slot. Not the type stage; the fold.
6. **`lower_record_ctor` plans a record frame from the LITERAL's field order.**
   `plan_lowered_fields` walks the initializers as written instead of the
   type's declared row, so `P { b: 41, a: 1 }` stores 41 at offset 0. Not the
   type stage either; this one is in lowering, and no amount of type checking
   reaches it.

Holes 5 and 6 are the two cells that return a wrong number. They are also the
two that no fix to holes 1 through 4 will touch.

## The cells

| cell | observed | what the program does |
|---|---|---|
| `let_annotation_names_an_undeclared_type` | `runs: 42` | binds at a type that does not exist |
| `fn_signature_names_an_undeclared_type` | `typecheck: E0301, E0301, E0301` | three signature positions, FIXED 2026-09-29 (was `runs: 42`) |
| `let_annotation_is_compared_to_its_initializer` | `typecheck: E0702` | `let b: Bool = 1`, FIXED 2026-09-29 (was `..._is_not_compared_...`, `runs: 42`) |
| `money_cross_currency_assignment_is_accepted` | `runs: 42` | EUR bound to a USD slot |
| `type_member_of_a_record_is_captured_by_a_like_named_nominal` | `runs: 42` | `Person::Age` silently becomes an UNRELATED type |
| `type_member_of_a_record_lifts_to_unknown` | `codegen: Unsupported` | the same projection, no like-named decoy |
| `list_index_below_zero` | `runs: 0` | **reads one word before the buffer** |
| `record_literal_field_order_is_lost_crossing_a_fn` | `runs: 1` | **returns the wrong field** |
| `tag_newtype_ctor_result_is_under_determined` | `codegen: Backend` | a value crosses a declared boundary unchecked |

The last three do not merely accept a bad program — they compute a **wrong
answer**. `record_literal_field_order_is_lost_crossing_a_fn` returns `1` where
the source says `41`. That is a miscompile, not a gap.

## Worked examples

### 1. Type positions are not resolved

```ck
mod Main

fn main() -> Int {
  let x: Nope = 1;      // `Nope` is declared nowhere in the program
  42
}
```

Exit 42. The very same name in EXPRESSION position gives E0301, "cannot find" —
so the diagnostic exists; the type position just never asks for it.

The same hole across all three signature positions:

```ck
mod Main

record R { f: Nope }          // record field
fn takes(x: Nope) -> Int = 1  // parameter
fn gives() -> Nope = 1        // return

fn main() -> Int { 42 }
```

Exit 42. A signature is the contract between caller and callee; here the
contract names a type nobody can look up, and no one complains.

### 2. The annotation is decorative

```ck
mod Main

fn main() -> Int {
  let b: Bool = 5;      // `assignable` is never called
  42
}
```

Exit 42. Manifest typing means the type is visible in the syntax. Here it is
visible and ignored.

### 3. A type ARGUMENT does not discriminate

```ck
mod Main

fn eur() -> Money<EUR> = Money::<EUR>(150)

fn main() -> Int {
  let c: Money<USD> = eur();    // EUR into a USD slot
  42
}
```

Exit 42. `Money<currency: Currency>` carries the currency IN THE TYPE precisely
so this cannot happen — that is the whole reason the tag is a type parameter
rather than a field. `String<5>` vs `String<8>` is the same law and it holds
there; the nominal type ARGUMENT is the case that leaks.

### 4. `T::M` over a record — the silent capture

```ck
mod Main

record Age { years: Int }
record Person { Age: Int, Tag: Bool }

fn bump(a: Person::Age) -> Int = a.years + 1
fn main() -> Int = bump(Age { years: 41 })
```

Exit 42. `Person::Age` should be `Int` — the declared type of `Person`'s field
`Age`. Instead it resolves to the top-level `record Age`, an entirely unrelated
type that merely shares a name. The program is accepted, `.years` is read off
it, and nothing about "member OF a type" survived.

Remove the decoy and the same projection just goes `Unknown`:

```ck
mod Main

record Person { Age: Int, Tag: Bool }

fn bump(a: Person::Age) -> Int = a + 1
fn main() -> Int = bump(41)
```

which reaches `codegen: Unsupported` — the honest half of the same defect.

### 5. The two miscompiles

```ck
mod Main

fn main() -> Int {
  let xs: List<Int, 4> = [42, 0, 0, 0];
  xs[0 - 1]                   // reads one word BEFORE the reservation
}
```

Exit 0, stably. `xs[4]` over a `List<Int, 4>` is E0756; `xs[0 - 1]` folds to a
number the compiler holds, names no slot, and is a memory read. The index law is
exact above and lax below — the Law 4 asymmetry, written out. The self-hosted
compiler already refuses both directions (err 15, driver code 78).

```ck
mod Main

record P { a: Int, b: Int }

fn pick(p: P) -> Int {
  p.b
}

fn main() -> Int {
  let q = P { b: 41, a: 1 };   // fields spelled OUT of declaration order
  pick(q)
}
```

Exit **1**, where the source says 41. The literal is laid out in SOURCE order,
the callee reads the DECLARED row, and nobody reconciles them. No refusal fires.

## What one fix clears

There is no single fix; there are four, and they should land in severity order,
not convenience order.

1. **`record_literal_field_order_is_lost_crossing_a_fn`** — a live miscompile
   in the most ordinary construct in the language. Fix first, alone, today.
   A record literal must be permuted into declared-field order at construction.
2. **`list_index_below_zero`** — extend E0756 to the lower direction. One
   comparison in the constant-fold path; the selfhost already does it.
3. **Name-resolve type positions.** One change (route type-position names
   through the same resolver expression positions use, emitting E0301) clears
   two cells outright and stops `Unknown` from being manufactured, which is
   what makes holes 2 and 4 invisible.
4. **Call `assignable` on `let`, and make a type ARGUMENT part of identity.**
   Clears `let_annotation_is_not_compared_to_its_initializer` (done
   2026-09-29 for a class mismatch; renamed `..._is_compared_...`),
   `money_cross_currency_assignment_is_accepted`, and
   `tag_newtype_ctor_result_is_under_determined` — the last of which is the
   same under-determination reaching the backend instead of the runtime.
5. **Implement `T::M` over a record** as the declared type of field `M`, and
   make the projection close over the record — never reaching outside it for a
   like-named nominal. Two cells.

Expect the ratchet to move sharply here: fixing 3 and 4 will likely turn cells
in OTHER classes red-to-refused (programs that used to run will start being
refused). That is the gate working. Any cell whose `runs:` outcome changes to a
diagnostic is a cell that was recording a lie.
