# 5. Control flow

There are exactly two branching primitives — `if` and `match` — and every loop
carries a declared bound. Nothing here is a convention; each is a refusal you
can trigger.

---

## Functions

```ck
fn is_digit(b: byte) -> Bool = (b >= 48) && (b <= 57)

fn quotient(a: Int, b: Int) -> Int effect Panic {
   match divides(a, b) {
      true  -> a / b
      false -> Panic::raise(Refusal::Inexact, "…")
   }
}

fn listen(p: i64) -> Unit {}
```

Four body shapes, one declaration form:

| shape | example |
|---|---|
| a block | `fn f() -> Int { … }` |
| `= expr` | `fn f() -> Bool = a && b` |
| the floor seam | `fn iadd<T>(a: T, b: T) -> T = intrinsic.iadd(a, b)` |
| none at all | `fn at(r: Region, i: Int) -> u8` — a signature, in a `.ckh` |

A function declares up to 16 parameters. The full header, in order, is:

```
fn  rec<N>?  name  <generics>?  ( params )  -> ret?  effect …?  where …?  body?
```

The `effect …` slot is the **effect row**, and it is not optional decoration: a
body that calls an operation of `Panic`, `Assert` or any other effect must name
it, or the compiler refuses with `E0413`. See
[chapter 10](10-effects.md#effect-rows).

---

## `if`

An expression, always:

```ck
let x = if 1 < 2 { 40 } else { 5 };
```

```ck
fn main() -> Int {
   if (true && false) || !false { 42 } else { 7 }
}
```

Both arms are blocks — there is no `if a then b else c` ternary form. Chained
`else if` is a bounded repetition (up to 16 links), not recursion:

```ck
if is_space(b) {
   at with mut at + 1;
} else if (b == 47) && (src[at + 1] == 47) {
   at with mut end_of_line(src, at, live);
} else if is_digit(b) {
   …
} else {
   …
}
```

---

## `match`

```ck
fn value_of(node: Node) -> Int =
   match node.shape {
      Shape::Lit -> node.value,
      Shape::Add -> values[node.left] + values[node.right],
      Shape::Div -> quotient(values[node.left], values[node.right]),
   }
```

Arms are separated by `,`, and a trailing comma is permitted. An arm's body is
an expression or a block. Up to 64 arms.

**Guards** use `when` *(DELIVERED)*:

```ck
fn grade(n: Int) -> Int =
   match n {
      0 -> 1,
      k when k > 10 -> 2,
      _ -> 3,
   }
```

Match over a `data` union binds payloads positionally:

```ck
match t {
   Tree::Leaf    -> 0,
   Tree::Node(v) -> v,
}
```

> **DELIVERED, and two ways to write it wrong.** Matching over an **`or`-union
> of types** — the language's own recoverable-error idiom — lowers and runs
> (cells `union_return_match_binds_a_record_member`, `string_char_surface`, and
> the fixture `docs/examples/string_from_chars/`). Two spellings are
> load-bearing and **neither is checked**:
>
> - **Every arm spells its binder.** `e: EmptyString ->` tests a type; a bare
>   capitalised `EmptyString ->` is a catch-all *binder* that swallows every
>   member, silently, with no diagnostic at any stage (cell
>   `a_bare_capitalized_match_arm_is_a_catch_all_binder`, which returns 7 where
>   its source says 42).
> - **The producing `fn` returns through a `match` or an `if`.** A union-typed
>   `fn` whose body is a bare `= expr` writes the member's words with no tag, so
>   every arm compare at the caller misses and control falls into the trap
>   instruction (cell `a_union_return_from_a_bare_tail_carries_no_tag`, exit
>   132 = 128 + SIGILL).
>
> Until those two are checked, this idiom is delivered the way a sharp tool is:
> it works, and holding it wrong does not announce itself.

---

## Loops carry their bound

### `while<N>`

*(DELIVERED.)* There is no unbounded loop construct. The declared bound is the
feature:

```ck
let mut n: Int = 0;
while<16> n < 10 {
   n with mut n + 1;
}
```

Omit the bound and the compiler tells you why it will not accept it:

```
error[E0123]: a `while` loop must declare its iteration bound: `while<N>` —
there is no unbounded loop; indefinite work is a scheduled actor
```

Read that second clause carefully. It is not "add a number to make me happy."
Indefinite work is not a loop in this language; it is an actor with a mailbox
([chapter 9](09-actors.md)). The bound is a claim about a computation that ends.

**The bound is enforced at run time by a raise, not by silently stopping.**
`Bounds::exceeded` raises `IterationBound::Exceeded` through the ordinary raise
machinery: trappable like anything else, and untrapped it crashes the actor with
a boundary report ([chapter 8](08-errors.md)).

**Where good bounds come from.** Not from a literal you picked. From the plex.
A lexer cannot take more steps than its source has bytes, so the source's
capacity is the bound, and the loop reads it off the source:

```ck
fn lex(src: List<byte>, live: Int, into: List<Token>) -> Int {
  let mut at: Int = 0;
  while<src.size> at < live {
     …
  }
  at
}
```

The signature says what arrives at run time: a list of bytes. The capacity is a
fact about the argument's type, so the caller states it once, in
`List<byte, 111>`, and nobody writes it a second time.

`src.size` is not a word of the value. `List<T, size: Size>` composes
`Sized<T, size>`, and a lowercase trait parameter is both a slot in the type and
a field on every value of it (the Q4 lock, `tests/corpus/types/Bounded.ck`). No
word of a `List` holds its bound, so reading `src.size` never touches memory. It
is the `size` argument of `src`'s type, known at compile time. `src.len()` is
its run-time twin, the live count.

Three rulings make that loop compile. Rulings 2 and 3 are delivered; ruling 1
is not, so the loop above still does not compile.

> **DESIGNED.** 1. **`while<…>` accepts `p.size` for a parameter `p`.** Today
> the bound takes a literal or a path, and a projection is `E0125`
> (`size_bound_does_not_parse`). The bound is settled before types are
> checked, so it cannot yet read a number that lives in a parameter's type.

**DELIVERED.** 2. **A bound-free parameter accepts every bound.** `List<byte>`
as a parameter is the runtime shape, `(| position, len |)`, and the caller's
argument type supplies the bound (`bare_list_param_takes_a_sized_list`, cell
`a_bound_free_param_that_reads_no_bound_takes_every_bound`):

```ck
fn first(xs: List<Int>) -> Int = xs[0]

let a: List<Int, 4> = [42, 0, 0, 0];
first(a)                          // 42
```

Only a parameter may leave the bound off, because only a parameter has a
caller to supply it. A bound-free `let` has no such caller and stays refused
(Law 1): `ckc check` answers `E0760`, no provable footprint
(`bound_free_let_refuses`), and passing one to a fn that reads its bound is
`monomorphize: BoundFreeArgument` (cell `a_bound_free_let_cannot_supply_a_bound`).
A bound-free parameter's frame slot is its runtime shape, 16 bytes; the
elements stay in the caller's plex.

**DELIVERED.** 3. **`p.size` folds.** On a sized list, `xs.size` is the type's
number, emitted as a literal (`size_field_folds_on_a_sized_list`, cell
`list_size_field`). On a bound-free parameter it is the caller's number
(`size_field_of_a_bound_free_param`):

```ck
fn count(xs: List<byte>) -> Int = (xs.size)::Int

let a: List<byte, 8> = [1, 2, 3];
let b: List<byte, 32> = [];
count(a) + count(b)               // 40
```

A bound-free `fn` whose body reads `size` off a parameter is a template. The
compiler stamps one copy per distinct argument type, and in each copy `p.size`
is a literal (Law 1, cell `a_bound_free_param_reads_its_callers_bound`). A
`fn` that passes such a parameter on to a template is stamped the same way
(cell `a_bound_template_passes_its_parameter_on`). A bound-free `fn` that
reads nothing stays one copy for every bound, as `List.ck` promises its
methods. `.size` reads off a parameter only: on a bound-free `let` it is still
`E0718` (cell `a_bound_free_let_has_no_size_to_read`).

`.size` has the parameter's declared type, `Size`, which is `u16`
([chapter 3](03-types.md)), so an `Int` result widens it with `(xs.size)::Int`.

`Sized` still declares `fn size_of(c: T) -> Size`. Q4 already calls it
redundant with the field, and whether it stays is open (`Bounded.ck`).

**A type may name an earlier parameter.** `size` names one plex's bound. When
two positions must share a bound, the second reads it off the first:

```ck
fn reverse(xs: List<Int>) -> List<Int, xs.size>
fn dot(a: List<Int>, b: List<Int, a.size>) -> Int
```

`reverse` returns a list with exactly the bound it was given. `dot` refuses, at
compile time, a `b` whose bound is not `a`'s.

A bound is a capacity, not a length. `let xs: List<Int, 8> = [1, 2, 3];` has
bound 8 and `len` 3 (fixture `list_len`), so two lists can share a bound and
hold different counts. The type cannot say "equal lengths", and `dot` checks
that where it runs:

```ck
data Mismatch composes Error { Lengths }

fn dot(a: List<Int>, b: List<Int, a.size>) -> Int effect Panic {
  if a.len() != b.len() {
    Panic::raise(Mismatch::Lengths, "dot needs two vectors of one length");
  }
  …
}
```

**A bound may be an argument.** When no parameter carries the bound, the caller
passes it, as a parameter of type `Size`:

```ck
fn read(path: String<64>, bytes: Size) -> List<byte, bytes>
```

```ck
let myfile = File::read(path, Project::measured.myfile);

let mut myfile: List<byte, Project::measured.myfile> = [];
myfile with mut File::read(path, myfile.size);
```

The call says how many bytes it reads, and nothing is inferred from where the
result goes. A `Size` argument must fold to a constant: a literal, a `const`,
or a `.size`. A run-time `Int` there is refused, because it would be a capacity
learned at run time (Law 1). The compiler stamps one copy of `read` per value,
as ruling 3 stamps one copy per argument type.

So every bound in a signature comes from a parameter: from its `.size`, or from
the parameter itself when its type is `Size`. There are no size binders on a
`fn`. A type declaration keeps its size parameter, because
`newtype List<T, size: Size>` is where `.size` comes from.

**DELIVERED.** Both forms compile and run.

- A type names an earlier parameter's `.size`
  (`size_of_an_earlier_param_bounds_a_later_one`, cell
  `an_earlier_parameters_size_bounds_a_later_parameter`). A `b` whose bound
  is not `a`'s is `E0702` at the call
  (`size_of_an_earlier_param_refuses_another_bound`, cell
  `a_bound_other_than_an_earlier_parameters_size_refuses`).
- A `Size` parameter bounds a later parameter
  (`size_param_bounds_a_later_param`, cell
  `a_size_parameter_bounds_a_later_parameter`) and the return type
  (`size_param_bounds_the_return_type`, cell
  `a_size_parameter_bounds_the_return_type`). The call's result is typed at
  the bound the call names, so `let xs = zeros((8)::Size);` needs no
  annotation.
- A run-time value as that argument is `E0767`
  (`size_argument_known_at_run_time_refuses`, cell
  `a_run_time_size_argument_refuses`). The argument is written `(8)::Size`,
  not `8`: nothing widens by itself ([chapter 3](03-types.md)).
- A type that names a later parameter, or the parameter it types, is `E0766`
  (cell `a_type_naming_a_later_parameter_refuses`).
- Inside a stamp the `Size` parameter is its number, so a template may pass it
  on to another (cell `a_size_template_passes_its_parameter_on`). A `fn` whose
  signature bounds no type by it gets one copy, and there a type naming it is
  `E0767` (cell `a_size_parameter_the_signature_bounds_nothing_by_refuses`).
- `ckc sizes` prices each stamp on its own row, `fn zeros [stamp: 8]`, so a
  program that calls a template has a bounded footprint and `ckc check`
  answers clean.
- A field of a `const` record whose initializer folds is a number the compiler
  has, so a local `const measured: Sizes` read as `measured.n` is a `Size`
  argument (`size_argument_from_a_const_record_field_folds`, cell
  `a_local_const_record_field_is_a_size_argument`) and a bound. So is
  `Project::measured.myfile`, the manifest's field
  ([chapter 12](12-init.md), cell `project_const_field_is_a_size_argument`).

> **DESIGNED:** arithmetic over a parameter's bound (`List<Int, a.size + 1>`)
> parses and is `E0742` (`size_arithmetic_over_a_param_does_not_fold`). A
> method's signature, in an `impl` or a `trait`, cannot read a bound off its
> parameters: the method-call path does not stamp per call, so the type keeps
> its `E0742`
> (`size_param_in_a_method_signature_refuses`). The bootstrap's older binder
> spelling, `fn total<n: Size>(xs: List<Int, n>)`, still checks and stops at
> `codegen: Unsupported` (cell `const_generic_fn_call`), and a binder read in
> the body is `E0301` (`while_bound_names_a_size_binder`). It was not
> extended.

### `for`

```ck
for i in 0..count {
   values[i] with mut value_of(nodes[i], env, values);
}
```

`for` binds a pattern over an iterable and needs no bound of its own — the
iterable carries it.

> **DESIGNED — and this one is worth stating plainly.** `for` **does not lower
> today**, over a range or over a list. `ckc sizes` reports it as unbounded:
>
> ```
> fn total                      72 B + unbounded
>   call.0.<body>: ForIterable — the body did not lower, so its allocations are unknown
> ```
>
> and any function reaching it fails `E0760`. Probes `08-for-over-list` and this
> chapter's own range case both stand open. **Write `while<N>` today.**

### `rec<N>`

Recursion is legal; unbounded recursion is not. A recursive function declares
the frames it reserves:

```ck
fn rec<8> down(n: Int) -> Int = if n == 0 { 0 } else { down(n - 1) }
```

```
fn down                       81 B
  frame (this activation)     9 B
  stack (deepest call chain)  81 B
  rec<8>: a bounded cycle reserves frame x (N+1)
```

`rec<N>` is `while<N>` for the call graph, and the same law. Exceeding it is a
`StackOverflow` raise, not a segmentation fault — the reservation is real
memory, computed before the program starts.

---

## `defer`, `return`, `trap`

```ck
defer Tick::stop(h);
return 1;
trap (e: Refusal) { … }
```

`defer` runs at scope exit, including on a raise. `return` takes an optional
value. `trap` binds a raised error **by type** and is covered in
[chapter 8](08-errors.md).

---

## The statement forms, in full

The grammar's statement alternation is closed, and this is all of it:

```
let   defer   return   trap   while   for   if   match   expr ;
```

A block holds up to 256 statements plus an optional tail expression. An empty
block (`{}`) and a tail-only block (`{ 3 }`) both derive — you see the first in
`Operators.ck`'s own `&&` body and in every `fn spawn() -> Unit {}`.

---

**Next:** [Operators](06-operators.md)
