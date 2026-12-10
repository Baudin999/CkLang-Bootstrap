# Diagnostics

Every refusal and every warning `ckc` reports carries a code, such as `E0702`. The code names the rule, so the same
mistake always gets the same code, and one diagnostic says one fact. This appendix lists every code the compiler can
report: first the ones a newcomer meets in the first hour, each with a program that triggers it, then the warnings,
then every code in one table.

A diagnostic is one line: the file, the line and the column, `error` or `warning`, the code and the fact.
`ckc check --verbose` adds the source line, a caret under the place and a line of help. The chapter
[The ckc tool](03-the-ckc-tool.md) shows both.

An error stops the build: the program does not run. A warning does not stop it. It names arithmetic the compiler could
not prove safe, which the binary checks at run time, or a branch the compiler proved never runs.

## The first errors you meet

Each program below is refused with the code in its heading. The `// refuses:` line in it pins the code, the line and
the column, and the book's build holds `ckc check` to exactly that refusal. Other chapters show more of them: `E0702`,
a value of the wrong type, in [The ckc tool](03-the-ckc-tool.md); `E0901`, a recursion without its bound, `E0413`, an
effect a row does not name, and `E0509`, an effect a row names in vain, in [Why CkLang](01-why.md); `E0313`, a name
another module's header does not declare, in [Writing an application](17-writing-an-application.md).

### E0852: a name nothing binds

The most common first error is a typo. A name must be bound by a `let`, a parameter, a function or a constant before it
is read.

```ck 19-diagnostics/typo/Main.ck
mod Main

// `count` is misspelled `cuont`, a name nothing binds.
// refuses: E0852: 7, 5
fn main() -> Int {
    let count: Int = 3;
    cuont
}
```

```output 19-diagnostics/typo check
typo/Main.ck:7:5: error[E0852]: `cuont` is not bound here
```

### E0701: a call with the wrong number of arguments

A call passes exactly the arguments its function declares. There are no default arguments.

```ck 19-diagnostics/arity/Main.ck
mod Main

fn area(width: Int, height: Int) -> Int = width * height

// `area` takes two arguments, and the call passes one.
// refuses: E0701: 7, 20
fn main() -> Int = area(6)
```

```output 19-diagnostics/arity check
arity/Main.ck:7:20: error[E0701]: expected 2 arguments, found 1
```

### E0788: a write of a local declared with `let`

A local is read only unless it is declared `let mut`.

```ck 19-diagnostics/immutable/Main.ck
mod Main

// `total` is declared by `let`, which binds it once; only a `let mut` may be written.
// refuses: E0788: 7, 9
fn main() -> Int {
    let total: Int = 0;
    mut total with 5;
    total
}
```

```output 19-diagnostics/immutable check
immutable/Main.ck:7:9: error[E0788]: `total` is not declared `mut`, so no write changes it
```

### E0784: a `let mut` nothing writes

By Law 4 a declaration says exactly what the code does, so a `let mut` that no write targets is refused as well.

```ck 19-diagnostics/never_changed/Main.ck
mod Main

// `total` is declared `let mut`, and nothing writes it: Law 4 refuses a declaration that says more than the code does.
// refuses: E0784: 6, 9
fn main() -> Int {
    let mut total: Int = 5;
    total
}
```

```output 19-diagnostics/never_changed check
never_changed/Main.ck:6:9: error[E0784]: `total` is marked mut but never changed
```

### E0787: a write of a parameter

A parameter is read only. Copy it into a `let mut` to change it.

```ck 19-diagnostics/parameter/Main.ck
mod Main

// A parameter is read only. A function that wants a changed value writes a local of its own.
// refuses: E0787: 6, 9
fn twice(n: Int) -> Int {
    mut n with n * 2;
    n
}

fn main() -> Int = twice(4)
```

```output 19-diagnostics/parameter check
parameter/Main.ck:6:9: error[E0787]: `n` is a parameter, so no write changes it; a parameter is read only unless it is `mut`
```

### E0719: a match that misses a case

A `match` names every case of the value it matches. Add the missing arm.

```ck 19-diagnostics/missing_case/Main.ck
mod Main

data Light {
  | Red
  | Amber
  | Green
}

// The match names Red and Green, and a Light may be Amber.
// refuses: E0719: 12, 5
fn wait(light: Light) -> Int {
    match light {
    | Red => 30
    | Green => 0
    }
}

fn main() -> Int = wait(Light::Red)
```

```output 19-diagnostics/missing_case check
missing_case/Main.ck:12:5: error[E0719]: this match on `Light` does not cover Amber
```

### E0719: an `if` without `else` that ends a block

The same code covers an `if` whose value is used. An `if` that ends a block is that block's value, so it needs its
`else`, even an empty one.

```ck 19-diagnostics/if_without_else/Main.ck
mod Main

// An `if` that ends a block is the block's value, so it has an `else`, even an empty one when the value is Unit.
// refuses: E0719: 12, 5
fn main() -> Int {
    let n: Int = 3;
    check(n);
    0
}

fn check(n: Int) effect Console -> Unit {
    if n > 2 {
        Console::line("big")
    }
}
```

```output 19-diagnostics/if_without_else check
if_without_else/Main.ck:12:5: error[E0719]: this `if` has no `else`, so it has no value when its condition is false
```

### E0156: a `;` after the value of a block

A block that answers a value ends with that value, an expression without `;`. The parser reports the token it did not
expect: E0156 is every token out of place.

```ck 19-diagnostics/statement_at_the_end/Main.ck
mod Main

// The body answers an Int, so it ends with the expression that is its value. The `;` after `n * 2` stands where the
// parser expects the `}` that closes the body.
// refuses: E0156: 8, 10
fn main() -> Int {
    let n: Int = 4;
    n * 2;
}
```

```output 19-diagnostics/statement_at_the_end check
statement_at_the_end/Main.ck:8:10: error[E0156]: expected `}`, found `;`
```

### E0863: a call whose value is dropped

A call written as a statement must answer `Unit`. Bind the value with `let`, or use it.

```ck 19-diagnostics/dropped_value/Main.ck
mod Main

fn square(n: Int) -> Int = n * n

// A call written as a statement drops what it answers. Only a call that answers Unit may stand alone.
// refuses: E0863: 8, 5
fn main() -> Int {
    square(3);
    0
}
```

```output 19-diagnostics/dropped_value check
dropped_value/Main.ck:8:5: error[E0863]: `square(3);` answers Int as i64, and a call stands as a statement only where it answers Unit
```

### E0950: a record literal that leaves out a field

A record literal writes every field. There are no default field values.

```ck 19-diagnostics/missing_field/Main.ck
mod Main

record Point { x: Int, y: Int }

// A record literal writes every field its record declares; this one leaves out `y`.
// refuses: E0950: 7, 20
fn main() -> Int = Point { x: 1 }.x
```

```output 19-diagnostics/missing_field check
missing_field/Main.ck:7:20: error[E0950]: this Point does not write its field `y`
```

### E0794: a list without its capacity

Every list type names its capacity, so every value has a size the compiler knows.

```ck 19-diagnostics/no_capacity/Main.ck
mod Main

// A list's type says how many slots it has. `List<Int>` says none, so the compiler cannot lay it out.
// refuses: E0794: 6, 13
fn main() -> Int {
    let xs: List<Int> = [1, 2, 3];
    0
}
```

```output 19-diagnostics/no_capacity check
no_capacity/Main.ck:6:13: error[E0794]: `List<Int as i64>` has no capacity, so it cannot be stored
```

### E0123: a `while` without its bound

A `while` names the most passes it may take, as `while<64>`. A `for` over a list or a number needs no bound: its length
is known.

```ck 19-diagnostics/unbounded_while/Main.ck
mod Main

// A `while` names the most passes it takes, as `while<64>`, so the compiler can count its steps.
// refuses: E0123: 7, 5
fn main() -> Int {
    let mut n: Int = 1;
    while n < 100 {
        mut n with n * 2;
    }
    n
}
```

```output 19-diagnostics/unbounded_while check
unbounded_while/Main.ck:7:5: error[E0123]: a `while` loop must declare its iteration bound: `while<N>` — there is no unbounded loop; indefinite work is a scheduled actor
```

### E0756: an index the compiler knows is past the end

When the compiler knows an index, it checks it against the capacity before the program runs.

```ck 19-diagnostics/past_the_end/Main.ck
mod Main

const xs: List<Int, 4> = [1, 2, 3, 4];

// Slot 4 of a list of four slots lies past its end, and the compiler knows the index.
// refuses: E0756: 8, 14
fn main() -> Int {
    match xs[4] {
    | Some(x) => x
    | None => 0
    }
}
```

```output 19-diagnostics/past_the_end check
past_the_end/Main.ck:8:14: error[E0756]: index 4 is outside the declared size bound 4
```

### E0771: an operation that always raises

When the compiler knows the operands of an operation that raises, such as a division by 0, it refuses the program.

```ck 19-diagnostics/division_by_zero/Main.ck
mod Main

// The divisor is known to be 0, so the division raises whenever it runs.
// refuses: E0771: 7, 5
fn main() -> Int {
    let zero: Int = 0;
    10 / zero
}
```

```output 19-diagnostics/division_by_zero check
division_by_zero/Main.ck:7:5: error[E0771]: `10 / zero` raises whenever it runs: `sdiv` refuses the operands 10 and 0, which are known at compile time
```

## Warnings

A warning names arithmetic the compiler's proofs cannot show is safe, or a branch they show never runs. The program
still builds, and each unproven operation keeps a check that crashes the run when it fails. Five codes are warnings:

- `E0795`: an answer that may overflow its integer type.
- `E0796`: a divisor that may be 0.
- `E0797`: a shift amount that may lie outside the width of its type.
- `E0790`: a float rounded to an integer that may not fit the integer type, or may be a NaN or an infinity.
- `E0802`: a branch of an `if` or an arm of a `match` that no value reaching it takes.

`average` divides by the count of a list's filled slots. That count is 0 for an empty list, and the sum may overflow:

```ck 19-diagnostics/average/Main.ck
mod Main

// The mean of the filled slots of a list.
fn average(xs: List<Int, size: 4>) -> Int {
    let mut sum: Int = 0;
    let mut count: Int = 0;
    for x in xs {
        mut sum with sum + x;
        mut count with count + 1;
    }
    sum / count
}

// 2 + 4 + 6 + 8 is 20, over 4 numbers: 5.
// returns: 5
fn main() -> Int = average([2, 4, 6, 8])
```

```output 19-diagnostics/average check
ckc: average is clean
average/Main.ck:8:22: warning[E0795]: `sum + x` may overflow `i64`, and the program crashes at run time if it does
average/Main.ck:11:11: warning[E0796]: the divisor `count` of `i64` may be 0, and the program crashes at run time if it is
```

The chapter [Proofs and bounds](15-proofs-and-bounds.md) shows how to give the compiler what it needs to prove such a
claim.

## Every code

Each row names a compiler test in `tests/cktest/` that triggers the code: the file of that name, with `.cktest` after
it, holds a program and the exact line and column where `ckc check` reports it. Read it when the meaning alone does
not tell you what went wrong. The table is sorted by code. The book's build holds this table and the table of the
tool's own codes to the codes the compiler declares, so no code is missing.


| Code | What it means | The compiler test that shows it |
|---|---|---|
| E0011 | A number token with a stray `_`, a digit its base lacks or no digit after `0x` or `0b`. | `integer_literal_double_separator_refuses` |
| E0123 | A `while` without its `<N>` bound. | `while_without_a_bound_refuses` |
| E0146 | A comparison or equality operator chained with another of its precedence. | `comparisons_never_chain` |
| E0152 | A write spelled `x with mut v`, which is `mut x with v`. | `write_in_the_old_word_order_refuses` |
| E0153 | `target = value` outside an imperative region, `mut { … }`. | `assign_outside_a_region_refuses` |
| E0154 | `mut if`, which no form of mutation is: a region is `mut { … }`, `mut p { … }` or `mut for`. | `mut_if_refuses` |
| E0155 | `composes` written after a type's declaration, as `newtype Meters = Int composes Show`. A type gets each trait through an `impl`, and a newtype also through `derive`. | `composes_on_a_type_refuses` |
| E0156 | A token the parser did not expect at its place, as `expected an item, found `)``. | `a_token_where_another_is_expected_refuses` |
| E0157 | A type test that binds a variant's values, as `o is Some(v)`. | `is_test_binding_values_refuses` |
| E0158 | `not` opening an expression, where it negates only a type test after `is`. | `is_not_on_a_value_refuses` |
| E0159 | An effect a row names, written with type arguments. | `effect_row_entry_path_takes_no_type_arguments_refuses` |
| E0160 | An operator of one fixity and glyph declared a second time. | `operator_declared_twice_refuses` |
| E0161 | An operator declaration with no `precedence`. | `operator_without_a_precedence_refuses` |
| E0162 | A precedence above the most the compiler holds. | `operator_precedence_past_int128_refuses` |
| E0163 | A record of no field, written without braces, with type parameters. | `a_record_of_no_field_with_type_parameters_refuses` |
| E0301 | A type that names nothing. | `is_unknown_variant_refuses` |
| E0302 | A call's path that starts at no module and no effect, or names no module in a namespace. | `namespace_a_path_that_stops_at_a_namespace_refuses` |
| E0303 | A path to a variant through a type that is not a data type. | `data_variant_through_a_record_refuses` |
| E0304 | A name declared twice in one table: a type, a variant of a data type, or a field. | `data_variant_declared_twice_refuses` |
| E0305 | A name one parameter list declares twice, a function's or a lambda's, or one pattern binds twice. | `fn_parameter_declared_twice_refuses` |
| E0311 | A bare name that names both a variant its slot expects and a name bound in scope. | `data_bare_variant_beside_a_local_refuses` |
| E0312 | A name that already means something in the program, a type, a function, a constant, a parameter or a local, declared again. | `shadow_a_let_or_a_parameter_over_a_module_const_refuses` |
| E0313 | A name, bare or through its module's path, that another module writes for a function, a constant, a type, a variant, a trait or an effect that no header of its module declares, so it is the module's own. | `header_a_function_kept_out_of_the_header_is_private` |
| E0314 | A function a header declares by its signature that no `.ck` file of its module gives a body. | `header_a_signature_no_body_answers_refuses` |
| E0315 | A function whose body declares other parameter or result types, another effect row or another recursion bound than the signature its header declares, or that guards a type parameter otherwise. | `header_a_signature_its_body_differs_from_refuses` |
| E0316 | What a header cannot hold, being its module's public surface alone: a function with a body, a test or an impl, which a `.ck` file of the module holds. | `header_a_body_a_test_or_an_impl_in_a_header_refuses` |
| E0317 | A header that names, in a signature, a field, an alias, a size, a constant's value or a trait's method, a type, a constant, a trait or an effect no header declares, so the public surface would lean on what is private. | `header_names_only_what_a_header_declares_refuses` |
| E0318 | A type the language needs, `Int`, `Bool`, `Char` or `Unit`, that the stdlib declares, but not as the kind the language reads: `Bool` as a data type, `Int` as no integer type, `Unit` as no leaf of no bits. | `stdlib_bool_of_another_kind_refuses` |
| E0319 | A module whose file stands beside a folder of its name, as a root `Game.ck` beside the folder `Game`. | `namespace_a_module_beside_its_folder_refuses` |
| E0413 | A call that incurs an effect its caller's row does not name. | `effect_row_missing_refuses` |
| E0503 | An effect no module provides. | `effect_with_no_provider_refuses` |
| E0504 | Several providers, and no config choice. | `effect_two_providers_without_config_refuses` |
| E0506 | `provides`, or a row, naming no effect. | `provides_names_no_effect_refuses` |
| E0509 | A row naming an effect its body never incurs. | `effect_row_over_covering_refuses` |
| E0510 | A `mock` in a module that provides no effect. | `mock_in_a_module_that_provides_nothing_refuses` |
| E0511 | A function of a mock whose signature is not its operation's. | `mock_function_unlike_its_operation_refuses` |
| E0513 | A mock that answers some operation of its module's effect with no function. | `mock_without_an_operation_refuses` |
| E0514 | `M::mock.f` where the mock of M has no field f, or `M::mock.f(…)` where it has no function f. | `mock_field_a_test_reads_that_does_not_exist_refuses`, `mock_function_a_test_calls_that_does_not_exist_refuses` |
| E0515 | `M::mock.f` where no module M holds a mock. | `mock_of_a_module_without_one_refuses` |
| E0516 | A write of a mock's state outside its functions. | `mock_state_written_from_outside_the_mock_refuses` |
| E0517 | `M::mock.f` in a function that is no test. | `mock_state_read_outside_a_test_refuses` |
| E0518 | `M::mock.f(…)`, a call of a function of a mock, in a function that is no test. | `mock_function_called_by_the_code_under_test_refuses`, `mock_function_called_by_its_provider_refuses` |
| E0525 | A provider's function that names an effect before its name, as `fn Lamp::on`, that the module does not provide or that declares no operation of the function's name, or an operation of an effect, a trait or an impl written so. | `provider_names_an_effect_it_does_not_provide_refuses`, `provider_names_an_operation_its_effect_does_not_declare_refuses` |
| E0526 | A provider of one effect that names the effect before an operation's name. | `provider_of_one_effect_names_it_refuses` |
| E0527 | A provider of several effects that answers an operation by its name alone. | `provider_of_several_effects_answers_by_name_alone_refuses` |
| E0701 | A call that passes another number of arguments than its callee declares. | `call_arity_is_exact` |
| E0702 | A value of one type where a conversion into another is refused. | `match_arm_types_must_match` |
| E0706 | A type argument nothing gives, as of a generic data type's variant, or of a function at a call whose values pin it nowhere: one the function declares, which the call does not write after the name, as `w` of `cells: List<Int, size: w * h>`, or one its parameters bind that no value gives, as `T` of `T or NoPath` where a `NoPath` is passed. | `data_generic_none_needs_its_type_refuses`, `a_call_that_pins_nothing_a_pattern_binds_refuses` |
| E0708 | A generic data type or an impl's trait written with another number of type arguments than it declares, or a call that writes more types after its function's name than the function takes. | `data_generic_type_arity_refuses` |
| E0709 | A second impl for a key another impl already holds. | `coherence` |
| E0715 | A value that measures more than its declared size bound, as a `String<size: 32>` coerced into a `String<size: 5>`, or more in some instance, as two elements into a `List<Int, size: n>`. | `comprehension_destination_too_small_refuses` |
| E0719 | A value no case covers, as of an `if` whose value is used and that has no `else`, or of a `match` that misses a case. | `if_value_needs_an_else` |
| E0721 | A match arm the arms before it leave no value to match. | `match_duplicate_arm_refuses` |
| E0728 | An operator applied to operands no impl of its trait takes, as `+` on a newtype that neither derives nor declares an `Add`. | `char_has_no_arithmetic` |
| E0729 | `x.m()` where impls of two traits give the type of `x` a method `m`. | `trait_method_ambiguous_refuses` |
| E0753 | A `composes` clause naming a trait no stdlib unit declares. | `trait_composes_no_trait_refuses` |
| E0754 | An `if` condition that is not a Bool. | `if_condition_is_a_bool` |
| E0756 | An index the compiler knows, below zero or at or past the capacity, of the list or of an instance of it. | `index_known_outside_the_list_refuses` |
| E0764 | A value the compiler knows that its target type does not hold, or a call whose body, run on the values it passes, raises whenever it runs. | `a_known_decimal_widened_past_its_i64_refuses` |
| E0771 | A leaf that raises on operands the compiler knows. | `known_division_by_zero_refuses` |
| E0772 | A write, in the body of a `for`, of the list it walks, a slot of it or a place holding it, other than through the element of a `mut for` that walks it. | `for_writing_a_slot_of_its_list_refuses` |
| E0773 | An arm that binds names writes a name its subject reads. | `match_arm_writes_the_whole_subject_refuses` |
| E0774 | A field read of a data value that may still be more than one variant. | `data_field_of_two_variants_refuses` |
| E0775 | A field read of a data value no test narrows, a `let mut` or no name. | `data_field_of_a_let_mut_refuses` |
| E0776 | A field read of a data value whose every variant the tests around rule out. | `data_field_after_every_variant_refuses` |
| E0778 | A size given for a type parameter, or a type for a size. | `impl_trait_argument_size_where_a_type_is_wanted_refuses` |
| E0780 | The value of a write of one slot writes that slot's list whole. | `list_slot_write_value_appends_to_its_list_refuses` |
| E0781 | A write inside a region `mut p { … }` of a name other than p. | `region_of_one_name_writes_another_refuses` |
| E0782 | A write's field list, `mut x with { a: v }`, of a place that holds no record. | `update_of_a_value_that_is_no_record_refuses` |
| E0783 | A write's field list naming a field the record does not declare. | `update_of_a_field_its_record_lacks_refuses` |
| E0784 | A `let mut` that no write ever targets, a `mut for` whose body never writes its element, a region `mut { … }` whose body writes nothing, or a region `mut p { … }` whose body never writes p. | `let_mut_never_changed_refuses` |
| E0785 | A write of a `for`'s variable that no `mut for` names where it lies. | `write_of_a_plain_for_variable_refuses` |
| E0786 | A `mut for` that walks a value no write can write, such as a literal or a range. | `mut_for_over_no_place_refuses` |
| E0787 | A write of a function's parameter, which is read only. | `write_of_a_parameter_refuses` |
| E0788 | A write of a local not declared `let mut`. | `write_of_a_let_without_mut_refuses` |
| E0789 | A write inside a lambda of a local it captures, which it reads and never writes. | `lambda_writes_a_captured_local_refuses` |
| E0790 | A float rounded to an integer, as `x.truncate()` rounds it, that the proofs cannot show rounds to a value of the integer type, which the program checks at run time: a NaN and an infinity round to none. | `a_float_rounded_to_an_int_warns_and_raises_past_it` |
| E0791 | An `if` or a `match` passed to a parameter of type `Fn`, which takes one lambda or one function, chosen where it is written. | `fn_chosen_at_run_time_refuses` |
| E0792 | A size argument, as a list's capacity, that its parameter's type, as `Size`, does not hold. | `list_capacity_past_the_largest_size_refuses` |
| E0793 | An arm on a closed type, a Bool, that names none of its cases, as `_` or a binding of the whole value, where the arms name each case. | `match_on_a_bool_names_both_values_never_a_catch_all` |
| E0794 | A list written without its capacity where a value of it is stored, as `List<Int>`. | `coercion_into_a_list_of_no_capacity_refuses` |
| E0795 | An answer the proofs cannot show fits its integer type, which the program checks at run time. | `arithmetic_that_may_overflow_warns` |
| E0796 | A divisor the proofs cannot show is not 0, which the program checks at run time. | `arithmetic_divisor_that_may_be_zero_warns` |
| E0797 | A shift's amount the proofs cannot show lies inside the width, which the program checks at run time. | `arithmetic_shift_that_may_pass_its_width_warns` |
| E0798 | A type made of itself, directly or through other types, which has no finite value: a record or a data type that holds itself, a newtype over itself, or an alias that names itself. | `newtype_over_itself_refuses` |
| E0799 | A `main` whose result type is not `Int`, the exit code it returns. | `main_returning_no_int_refuses` |
| E0800 | A type that is no side of a union where one is wanted: a value where the union is expected, or the type an arm or an `is` test names of a union. | `union_value_of_no_side_refuses` |
| E0801 | A `::<T>` from a type some value of which T does not hold exactly, as `Int` into `f64`, `i32` or `f64` into `f32`, or a float into any integer, which a named conversion spells. | `an_int_coerced_to_f64_is_refused_as_lossy` |
| E0802 | A written branch of an `if` or arm of a `match` that no value reaching it takes, as the proofs show, so it never runs. | `a_branch_the_proofs_show_never_runs_warns` |
| E0804 | A union that names one side twice, an alias or a union inside it among them, or an instance that makes a union over a type parameter name one type on two sides. | `union_side_named_twice_refuses` |
| E0806 | `''`, a char literal with nothing between its quotes. | `char_literal_with_no_character_refuses` |
| E0807 | `'ab'`, a char literal that holds more than one Unicode scalar value. | `char_literal_with_two_characters_refuses` |
| E0808 | A string or char literal whose closing quote is missing before the line ends. | `char_literal_never_closes_refuses` |
| E0809 | A string or char literal with an escape such as `\q` that names no character. | `char_literal_unknown_escape_refuses` |
| E0810 | A `::<Char>` from any other type. Write the `Char` as a char literal, such as `'a'`. | `a_coercion_into_char_is_refused` |
| E0811 | A character no glyph and no literal starts, as `@`. | `a_character_that_starts_no_token_refuses` |
| E0812 | A `for` over a value that is neither a sized list nor a positive integer known at compile time. | `for_over_a_char_refuses` |
| E0813 | A name one list of type parameters declares twice, a function's, a type's or a trait's. | `generic_fn_type_parameter_twice_refuses` |
| E0814 | A record literal that writes, or a pattern that binds, a field its record or variant does not declare, or a read of a field no record or variant declares. | `record_literal_unknown_field_refuses_once` |
| E0820 | A newtype over a representation that declares a type parameter, as `T` of `newtype Box<T> = T`, where it takes value parameters alone so far. | `a_newtype_over_a_representation_takes_no_type_parameter` |
| E0821 | A value parameter, which stands for a number, written as a type. | `a_value_parameter_where_a_type_is_wanted_refuses` |
| E0822 | A value parameter of one type, as `p: Size`, written where a number of another type is taken. | `a_value_parameter_of_two_types_refuses` |
| E0823 | A fractional literal that writes more digits after its point than the places of the `Decimal` it takes, which would lose the last of them. | `a_decimal_literal_past_its_places_refuses` |
| E0824 | A `::<T>` between a newtype and its representation written outside the package that declares the newtype, as a program's `d::<i64>` of a Decimal. | `a_stdlib_newtype_coerces_only_inside_the_stdlib` |
| E0825 | A size expression a parameter's type takes that a call would have to solve from its argument, as the `n * 2` an alias `Twice<n: n>` gives, of a value parameter no call names: an impl's, its trait's or one a parameter's type binds. A pattern solves no equation; a function's own value parameter a call leaves unnamed is refused at the call, with E0706. | `a_size_that_would_have_to_be_solved_refuses` |
| E0826 | A size expression whose instance reduces to a number past what the value parameter's type holds, as places past what `Size` holds. | `a_sum_past_its_type_refuses` |
| E0827 | An arm on a closed type, a data type, that names no variant, as `_` or a binding of the whole value, where the arms name each variant. | `match_on_a_data_type_names_its_variants_never_a_catch_all` |
| E0840 | An integer or a Char `::<T>` narrows to a smaller integer type that the proofs cannot show fits it, which no coercion holds. | `a_narrowing_the_proofs_cannot_place_is_refused` |
| E0843 | An alias that declares a type parameter, as `T` of `type Pair<T> = List<T, size: 2>`, which is not delivered: an alias takes value parameters alone so far. | `an_alias_of_a_type_parameter_refuses` |
| E0846 | A method no impl gives the receiver's type, as `rows[0].clear()` where the read of the slot answers an Option, or none gives at the arity the call has, as `xs.clear(1, 2)`, or a method the trait a path names, or no trait, declares. | `list_clear_given_by_an_impl_reads_the_slot` |
| E0850 | A guard that names a data type, a record, a newtype or a list, as `where T is Option` or `where T is List`, where a guard names traits and a function over such a type writes it out, as `fn count(xs: List<U, size: n>)`. | `a_guard_names_traits_never_a_data_type_or_a_list` |
| E0851 | A guard of floor types that lists a type that is no floor type and none of what E0850 refuses, as the union `Int or Bool` in `where T is i32 or (Int or Bool)`. | `a_guard_lists_floor_types_never_a_union` |
| E0852 | A name a function reads that no `let`, parameter, function or constant of its module binds. | `an_unbound_name_refuses` |
| E0853 | A constant whose value reads itself, directly or through other constants, so it has no value. | `a_constant_that_reads_itself_refuses` |
| E0854 | A path `Module::name` read as a value where the module declares no constant `name`. | `a_module_path_that_names_no_constant_refuses` |
| E0855 | A constant that is a list or a record whose value holds a part that is no literal and no other constant, which has no bytes to keep in static data. | `a_constant_list_built_by_an_operator_refuses` |
| E0856 | A write whose root is a constant, which lies in read-only static data or has no place to write. | `a_write_to_a_constant_refuses` |
| E0857 | A size of a type or a `while` or `rec` bound that names a constant that is no integer known when the program is built, or a bound that is no literal and no constant. A size of a type that names no type and no constant is E0301, since it may be a misspelled type. | `a_size_that_names_no_integer_constant_refuses` |
| E0858 | A `::<T>` of a union whose side converts into two sides of the larger union, which has no one place to put it. | `union_side_that_fits_two_sides_refuses` |
| E0860 | A named arithmetic function, as `T::checked(e)`, of a type T that is no integer type. | `checked_of_no_integer_type_refuses` |
| E0861 | A `test fn` with a parameter or a type parameter, or whose result is not `Unit`. | `a_test_that_takes_a_parameter_refuses` |
| E0862 | A call of a `test fn`, or its name passed as a function; no call reaches a test. | `a_call_of_a_test_refuses` |
| E0863 | A call written as a statement, `f(x);` or `xs.clear(2);`, that answers anything but Unit, which would drop its value, unless it is the write of the name its region limits its writes to. | `a_call_statement_of_a_value_refuses` |
| E0865 | A subtraction a size takes, as `64 - n`, where what it takes away is more than what it takes it from, at the instance that makes it or where it is written. | `a_size_that_falls_below_zero_refuses` |
| E0866 | A size a type takes written with `/`: sizes have no division. | `a_size_that_divides_refuses` |
| E0870 | A type argument given by its position after one named by its part, as `Buffer<head: 8, 4>`, which says no part it goes to. | `a_type_argument_by_position_after_a_named_one_refuses` |
| E0871 | A type argument named by a part its type does not declare, as `String<length: 3>`. | `a_part_the_type_does_not_declare_refuses` |
| E0872 | A type argument named by a part another argument already gives, by its name or by its position, or an impl that fixes a field of its trait twice. | `a_part_given_twice_refuses` |
| E0874 | A part written bare that two traits of its type declare as a field, as `x` of `FooBar<x: n>` where `Foo` and `Bar` both declare `x`. | `a_field_two_traits_of_a_type_declare_refuses` |
| E0875 | An impl that fixes no value for a field its trait declares. | `an_impl_that_leaves_out_a_field_refuses` |
| E0876 | A call that passes a value whose type's impl fixes a field of its trait at another value than the parameter's type names, as `Foo<bar: 4>` given a type whose `bar` is 3. | `a_trait_field_a_parameter_constrains_refuses` |
| E0877 | A trait where a value's type stands other than a parameter's, as `let x: Foo`, which would need a table of its methods, and a parameter's type that names a trait of more than one type parameter. | `a_trait_as_the_type_of_a_let_refuses` |
| E0878 | A part that names a field of a trait in the head of an impl, as `impl Bar<Point<bar: 3>>`: the head is read before any impl is held, so a field set there is not delivered yet. | `a_trait_field_in_an_impl_head_refuses` |
| E0879 | An impl whose head names no trait: a name that is no trait, or a type that is no named type, as `impl Fn(Int) -> Int { }`. | `an_impl_that_names_no_trait_refuses` |
| E0880 | A parameter's type that names a trait and gives it an argument by its position, as `Foo<Point, bar: b>`, whose meaning is not decided. | `a_trait_parameter_takes_no_positional_argument_refuses` |
| E0881 | A parameter's type that reads a field of a trait of a type that holds no type parameter and has no impl of the trait, as `Box<Bool, bar: b>` where only `Box<Int>` implements it, and a type that sets one, as a result's `Box<Bool, bar: 4>`. | `a_trait_field_of_a_type_with_no_impl_refuses` |
| E0882 | A type that sets a field of a trait its impl fixes at a value of its own to another value, as `Point<bar: 4>` where `impl Foo<Point> { bar: 3 }`, written so or made by an instance, as `shorten<Point, 2>` makes `C<size: n>` of a Point. | `a_trait_field_its_impl_fixes_refuses` |
| E0883 | A method call on a value that names type arguments, as `x.pick<2>()`, where the traits that declare a method of that name declare other type parameters, of another name, kind or place, so the arguments mean nothing until the receiver's type picks one. | `a_call_naming_type_arguments_wrongly_refuses` |
| E0884 | An impl of the stdlib's `Widen` whose head names no one part that widens by a type parameter of its own, as `Widen<Gauge<s>>`, or whose `widen` declares no value parameter of that part's kind, or answers more than T with that part set to it. | `an_impl_of_widen_names_the_part_that_widens_refuses` |
| E0885 | A bound of a `where`, `q - p <= 18`, that names anything but a value parameter or a number, compares by any glyph but `<`, `<=`, `>`, `>=`, `==` and `!=`, or stands on a trait, an impl or an arm, so the size arithmetic cannot decide it for an instance. | `a_bound_compares_value_parameters_alone_refuses` |
| E0886 | An instance of a function whose value parameters do not hold a bound its `where` states, or the `where` of the trait method it answers, refused where the call or the conversion that makes it is written. | `decimal_into_fewer_places_or_past_its_units_refuses` |
| E0901 | A function on a call cycle, through itself alone or through others, without `rec<N>`, whose deepest call chain nothing bounds. | `recursion_direct_refuses` |
| E0902 | `rec<N>` on a function that lies on no call cycle. | `recursion_bound_on_a_function_that_does_not_recurse_refuses` |
| E0903 | A call in a constant's value, which no function's region holds. | `const_call_refuses` |
| E0904 | A `while` or `rec` bound, written or named, that is no positive `Int`, so the loop could never take a pass, or the function never run a level. | `a_while_bound_that_is_no_positive_int_refuses` |
| E0906 | A call that runs a function at types that hold the types an instance of it above it on the same call chain runs at, as `wrap<i64>` calls `wrap<Option<i64>>`: the compiler cannot know that a chain whose types grow ends. | `recursion_at_other_types_refuses` |
| E0907 | A stack past the most bytes x86-64 Linux can ever map for a process. | `recursion_stack_past_the_target_refuses` |
| E0908 | A value or a frame whose bytes an x86-64 address cannot reach from its base. | `layout_past_the_reach_of_an_address_refuses` |
| E0911 | An actor the config file's `actors: [ … ]` does not name, which the Supervisor would never start. | `actor_the_config_does_not_list_refuses` |
| E0913 | `Supervisor::send<A>(m)` where the actor A declares no `receive` for the type of m. | `actor_sent_a_message_it_has_no_receive_for_refuses` |
| E0914 | An actor the config file's `actors: [ … ]` names twice; an actor runs once. | `actor_listed_twice_refuses` |
| E0915 | A function of an actor other than `start`, `receive` and the verb `get`. | `actor_function_other_than_start_and_receive_refuses` |
| E0916 | A `receive` that does not write its message's type and its slots as `receive<M, N>`. | `actor_receive_without_its_message_type_refuses` |
| E0917 | `Floor::repeat` passed a lambda, where it calls a function named by its name round after round. | `floor_repeat_takes_a_function_by_its_name_refuses` |
| E0918 | A trait called by the types its path names, `Area<Point>::area(p)`, at types it has no impl at, written or pinned by a specialisation. | `trait_called_at_a_type_with_no_impl_refuses` |
| E0919 | An actor's `start` that writes `<…>`, which takes no message. | `actor_start_with_a_message_type_refuses` |
| E0920 | An actor that declares its `start` twice, two receives of one message type, or its verb `get` twice. An actor has one `start`, one `receive` for each type of message it takes, and one `get`. | `actor_declares_start_twice_refuses` |
| E0921 | A receive whose one parameter is not written as the message type it names, as `receive<Tick, 1>(tock: Tock)`. | `actor_receive_takes_another_type_than_its_message_refuses` |
| E0922 | An `await` outside the body of an actor's receive, whose slot alone holds a frame that waits. | `await_outside_a_receive_refuses` |
| E0923 | An `await` of anything but a send to an actor, a call that resolves to the Supervisor's `send<A>(m)`, whose answer alone fills the slot it waits on. | `await_of_no_send_refuses` |
| E0924 | An `await` of a send whose receive answers Unit, which is fire and forget, so no call awaits it. | `await_of_a_receive_that_answers_unit_refuses` |
| E0925 | A send that is not awaited to a receive that answers a value, which only an await takes. | `send_to_a_receive_that_answers_refuses` |
| E0926 | An effect the config file's `effects: [ … ]` names twice, choosing its provider twice. | `effect_config_lists_an_effect_twice_refuses` |
| E0927 | A part of a config file's value that is no data: no record, list, variant by its name or literal. | `config_holds_data_alone_refuses` |
| E0928 | A `mut match` whose subject is no slot `xs[i]` of a list a write may write, such as a name or a slot of the list a call answers. | `mut_match_on_no_slot_refuses` |
| E0929 | An arm of a `mut match` that neither binds the filled slot whole, `Some(slot)`, nor takes the empty one, `None`, or that tests a type with `where`. | `mut_match_arm_of_no_slot_refuses` |
| E0930 | An impl of the stdlib's `Literal` whose head names neither a newtype nor a record, or leaves open more than its body sets, or whose `from` declares a type parameter of its own, takes its body as neither an integer nor a `Decimal`, or answers neither its type nor a union of it and its errors. | `an_impl_of_literal_that_is_no_door_refuses` |
| E0931 | An integer literal where a newtype of another package is expected, which names no door for it to go through. | `a_doorless_newtype_takes_a_literal_only_by_coercion_inside` |
| E0932 | A literal whose door, run while compiling, answers one of its errors, raises, or cannot run. | `a_literal_its_door_refuses_is_refused_at_the_literal` |
| E0933 | A form the compiler does not take yet, refused where it is written: a type on the left of `is`, a guard that mixes `and` with `or`, a blanket impl, a trait that composes another, a qualified effect in a row, an operator written in a program. Write the program without it. | `is_type_on_the_left_refuses` |
| E0934 | A call through a name that is no function. | `a_call_of_a_constant_refuses` |
| E0935 | A block that must answer a value, a function's body or an arm's, and ends with a statement. | `match_braceless_write_answers_no_value_refuses` |
| E0936 | A block whose value is unused, a loop body or a branch, that ends with an expression. | `a_for_body_ends_with_no_expression_refuses` |
| E0937 | An arm's `where` that tests more than one type parameter. | `an_arm_where_tests_one_parameter_refuses` |
| E0938 | A provider module that declares no function for an operation of the effect it provides. | `hir_prints_every_kind_of_item` |
| E0939 | An impl that writes a method its trait does not declare. | `trait_impl_writes_a_method_its_trait_lacks_refuses` |
| E0940 | An impl that writes a method its trait declares not once, but never or several times. | `trait_impl_missing_a_method_refuses` |
| E0941 | An impl's method whose types are not its trait's, with the impl's type arguments in place of the trait's parameters. | `trait_impl_signature_must_match` |
| E0942 | A lambda, a function or a parameter of type `Fn(…) -> …` stored in a `let`, which is passed straight into a call and never stored. | `lambda_stored_in_a_let_refuses` |
| E0943 | An operator of the stdlib whose body does not call the method of the trait it names. | `operator_body_calls_no_trait_method_refuses` |
| E0944 | A `mut … with` whose target is no name, field or list slot. | `mut_with_writes_into_a_place_refuses` |
| E0945 | A trait method written with a body, where a trait declares signatures alone. | `trait_method_with_a_body_refuses` |
| E0946 | An impl that takes a `where`. | `trait_generic_impl_guarded_refuses` |
| E0947 | A function of a program written without a body, which only a header or a Floor leaf declares. | `fn_without_a_body_refuses` |
| E0948 | A variant written `Both<A, B>` with several type parameters, whose fields are written out. | `variant_of_two_type_parameters_writes_its_fields_refuses` |
| E0949 | A variant built or matched by parentheses that is not written `Some<T>`, the form of one value. | `an_alias_shows_its_root_in_a_refusal_and_alone_in_a_help` |
| E0950 | A record literal that leaves out a field its record declares. | `record_literal_missing_field_refuses` |
| E0951 | An attribute of a Floor leaf that is no integer or Bool literal, or a leaf missing one it needs. | `hir_leaf_attribute_is_a_literal` |
| E0952 | A call `Trait::method()` of no arguments, which takes its impl from the first. | `trait_call_without_an_argument_refuses` |
| E0953 | A read of `_`, which binds a value no code reads. | `match_underscore_is_never_read` |
| E0954 | A type test negated by an operator, where `not` after `is` negates it. | `bool_not_of_a_type_test_refuses` |
| E0955 | A path to a type used as a coercion, or a coercion `::<T>` of a path whose type arguments belong on its name. | `path_to_a_type_is_no_coercion` |
| E0956 | A method called on a guarded type parameter whose trait declares it without the trait's type parameter first. | `trait_guard_method_without_t_first_refuses` |
| E0957 | An operator, a field or a method read on a type parameter whose guard gives none of it. | `generic_fn_method_on_bare_type_refuses` |
| E0958 | A guard that joins floor types with `and`, where `or` lists the types a parameter may take. | `generic_guard_and_joins_traits_alone_refuses` |
| E0959 | A guard that lists a type or a trait twice. | `generic_guard_member_listed_twice_refuses` |
| E0960 | A type parameter guarded twice by one `where`. | `generic_guard_twice_refuses` |
| E0961 | A record literal that writes, or a pattern that binds, one field twice. | `record_literal_field_named_twice_refuses` |
| E0962 | An operator's `trait:` that names a trait no stdlib unit declares. | `operator_names_no_trait_refuses` |
| E0963 | A path `Effect::name` that names no operation of the effect. | `effect_declares_no_operation_refuses` |
| E0964 | A path `Module::name` that names no function of the module. | `module_path_names_nothing` |
| E0965 | A provider's function whose types are not its operation's. | `effect_provider_signature_must_match` |
| E0984 | A call that passes a place to a mut parameter and reads it through another argument, or passes it to a mut parameter twice. | `mut_parameter_place_read_by_another_argument_refuses` |
| E0985 | A place passed to a mut parameter whose path names a list slot, `xs[i]`, which may be empty; a `mut match` binds a filled one. | `mut_parameter_slot_passed_refuses` |
| E0986 | A mut parameter of type `Fn` or `Unit`, which no place a call lends holds. | `mut_parameter_of_fn_or_unit_refuses` |
| E0987 | A function with a mut parameter passed by its name as a `Fn` value, whose type has no mut parameter, so a call of it would lend no place. | `mut_parameter_function_passed_as_fn_refuses` |
| E0988 | A step of a pipe whose parameter names none of the sides coming down, so it would never run. | `pipe_step_taking_no_side_refuses` |
| E0989 | A step of a pipe whose parameter names a side that does not come down the chain, so the parameter is wider than what reaches it. | `pipe_step_naming_a_side_not_coming_in_refuses` |
| E0990 | A step of a pipe that is a generic function, whose parameter names no side to take. | `pipe_step_generic_refuses` |
| E0991 | A step of a pipe, a function or a lambda, that takes no parameter or more than one: a step takes the one value coming down. | `pipe_step_of_zero_or_several_parameters_refuses` |
| E0992 | A lambda step whose parameter writes no type, which is what picks the side it takes. | `pipe_lambda_step_without_a_type_refuses` |
| E0993 | A step of a pipe written as a call, `\|> scale(2)`: the pipe has no partial application. | `pipe_step_written_as_a_call_refuses` |
| E0994 | A field of state whose value calls anything but a method of a stdlib impl whose body is one literal value, which has no bytes to keep in static data. | `a_state_field_that_calls_more_than_a_literal_refuses` |
| E0995 | The first step of a pipe whose mut parameter takes several sides of a union with more sides. The chain's first value holds the whole union, not a value of the smaller one, so there is no place for the step to write to. | `pipe_mut_step_taking_several_sides_of_more_refuses` |
| E0998 | A marked literal, as `12#` or `€12`, whose markers no claim of the stdlib's `Literal` owns. | `a_marked_literal_no_claim_owns_refuses` |
| E0999 | A claim of the stdlib's `Literal` on a marker an earlier claim already owns: a marker has one owner. | `a_marker_claimed_twice_refuses` |
| E1000 | A claim of the stdlib's `Literal` on a marker the lexer never reads glued to a literal's body, as `"x+"`, whose `+` is an operator's glyph. | `a_claim_on_a_marker_no_literal_is_written_with_refuses` |
| E1001 | A value parameter given by its position where the type is not set, as `List<T, 3>` of a parameter's type, or of a type that takes two, as `Buffer<8, 4>`: a value parameter is named by its part, `List<T, size: 3>`, and stands alone only where a type is set and takes one. | `a_value_parameter_by_position_in_a_parameter_type_refuses` |
| E1002 | A name a function's `<...>` declares that a parameter's type binds, as `T` of `fn id<T>(t: T)`: the parameter binds it, and the `<...>` holds only what no parameter pins. | `a_function_that_declares_a_value_its_parameters_bind_refuses` |
| E1003 | A name new inside an operation that a parameter's type or an impl's head gives a part, as `n` of `List<T, size: n + 1>`: a pattern binds a name only where it stands alone, and solves no equation. | `a_name_new_inside_a_size_operation_refuses` |
| E1004 | A type parameter given by its name, as `T` of `List<T: Int, size: 3>`: a type parameter is given by its position, and only a value parameter is named. | `a_type_parameter_by_name_refuses` |
| E1005 | A guard of a name no parameter's type and no impl's head names, as `U` of `fn f(x: T) where U is i32`: a pattern defines a name, and a guard only guards it. | `a_guard_of_a_name_no_parameter_binds_refuses` |
| E1006 | A generic function passed by its name whose type parameter nothing it is passed for pins, as `A` of `fn make(x: Int) -> A` passed where a parameter takes `Fn(Int) -> U`. | `a_generic_function_passed_with_nothing_to_pin_refuses` |
| E1007 | A `*` inside a `derive(...)` list, as `derive( * )` or `derive(*, Add)`: every trait is `derive(*)`, one token written whole. | `a_star_inside_a_derive_list_refuses` |
| E1008 | A `derive` after a machine leaf, `newtype i8 { ... }`, a stored newtype, `newtype List<T, size: Size>`, or an alias, `type Age = u8`: none is a newtype over a representation to inherit from. | `derive_on_a_machine_leaf_refuses` |
| E1009 | A name in a `derive(...)` list that is no trait. | `a_derive_of_a_name_that_is_no_trait_refuses` |
| E1010 | A trait in a `derive(...)` list the newtype's representation has no impl of, its own or one it derives. | `deriving_a_trait_the_representation_lacks_refuses` |
| E1011 | A trait a newtype both derives and declares an impl of, or a `derive(*)` beside an impl of a trait the representation has: one source answers each trait. | `an_own_impl_beside_a_derive_of_its_trait_refuses` |
| E1012 | A trait a `derive(...)` list names twice. | `a_trait_named_twice_in_a_derive_refuses` |
| E1013 | A `::<T>` between two instances of a newtype that derives no `Widen`, where its representation widens through a `widen`. | `a_newtype_that_derives_no_widen_does_not_widen_refuses` |
| E1014 | A marked literal whose body writes a fraction, as `12.5%`, where its claim's `from` takes an integer. | `a_fractional_body_where_its_claim_takes_an_integer_refuses` |
| E1015 | A name declared as a word a prefix claim owns glued to digits, as `EUR2` while `EUR` is claimed: a claimed word is a marker, never part of a name. | `a_name_that_is_a_claimed_word_and_digits_refuses` |
| E1016 | A marked literal whose body is written in hex or binary, as `$0x1F` or `0b101%`: a marked literal's body is decimal digits. | `a_marked_literal_with_a_hex_or_binary_body_refuses` |
| E1017 | A web actor's verb that writes `<…>`, as `get<Request, 4>`: a verb is bare, and takes its requests in one slot. | `web_verb_with_a_slot_count_refuses` |
| E1018 | A web actor's verb whose parameters are not one `Request`, the request it answers. | `web_verb_taking_no_request_refuses` |
| E1019 | A web actor's verb that answers a value other than Unit, where it answers its request with a response it sends. | `web_verb_answering_a_value_refuses` |
| E1020 | An actor that answers `get` but holds no field `path`, so no request is routed to it. | `web_verb_of_an_actor_with_no_path_refuses` |
| E1021 | A web actor's `path` of a type other than `String`, which a request's path is compared with. | `web_path_that_is_no_string_refuses` |
| E1024 | A call of a Floor leaf of the kernel that passes more values than the crt's `ck_syscall` takes in registers after the syscall's number. | `a_leaf_of_the_kernel_of_six_values_refuses` |
| E1025 | Attributes after the name of a function or a distinct type that is no item of the kernel: a function with a body, or a function or a distinct type outside Floor. | `attributes_of_no_kernel_leaf_refuse` |
| E1026 | An item of the kernel whose attributes are not its one: a leaf's `syscall`, an integer literal that fits a syscall's number, or a distinct type's `terminated: true`. | `a_kernel_attribute_written_wrong_refuses`, `a_kernel_leaf_past_any_syscall_number_refuses` |
| E1027 | A Floor leaf of the kernel whose answer is no union of a value in a word or Unit, and a record of one Int field, the kernel's error number. | `a_kernel_leaf_answering_no_result_or_errno_refuses` |
| E1028 | A parameter of a Floor leaf of the kernel the kernel cannot be passed: a list of other than bytes or records, a second mut parameter, a mut value in a word, or a path that is no list of bytes or is mut. | `a_kernel_leaf_taking_what_the_kernel_cannot_refuses` |


## The tool's own codes

These codes come from `ckc` itself, not from a program's source: a wrong command line, a missing file, a tool that
failed. No compiler test triggers them, since a compiler test holds its project in memory and links nothing.
`E0966` is a defect in the compiler: report it with the program that triggered it.


| Code | What it means |
|---|---|
| E0966 | A state the compiler should never reach: any exception a phase throws that is no refusal. No cktest reaches it, since a defect fails every test run; its message names the exception and its help is the stack trace. |
| E0967 | A wrong command line: an unknown verb, a missing or unknown option, or a path that is neither a directory nor a `.cktest` file. Only the CLI reports it, before any compile. |
| E0968 | The `--stdlib` path is not a directory. No cktest reaches it, since a test reads its stdlib in memory. |
| E0969 | A stdlib with no unit of `mod Operators` or of `mod Types`, which every compile needs. No cktest reaches it: a `/stdlib/` page replaces a unit and never removes one. |
| E0970 | A project path that is not a directory. No cktest reaches it, since a test holds its project in memory. |
| E0971 | A project directory with no `project.ck`. No cktest reaches it, since a test always writes one. |
| E0972 | A project with no `fn main` in `mod Main`, which a build or a run starts from. No cktest pins it: a refusal line needs a place in a source file. |
| E0973 | The crt that ships beside ckc is not there. No cktest reaches it: the compiler tests never link. |
| E0974 | The assembler or the linker could not be started, as when it is not installed. No cktest reaches it. |
| E0975 | The assembler or the linker ran and exited with a failure, which its own message explains. No cktest reaches it. |
| E0976 | A file or a directory that could not be read, as an IO error says. No cktest reaches it. |
| E0977 | A compiler test whose program holds more than one `test fn`, where the lines of a test speak of one run. No cktest reaches it, since it fails the test itself. |
| E0978 | `ckc memory` asked for a record or a local no layout holds, or for a place that names no record, data type or function the program lays out. |
| E0979 | `ckc roundtrip` on a file whose tree does not print back to its exact bytes. No cktest reaches it: the gate runs the verb over the stdlib, which round-trips. |
| E0980 | `ckc test` given paths that hold no project and no `.cktest` file. No cktest reaches it, since the gate always gives a test directory. |
| E1022 | `ckc serve`, or a compiler test's `# http`, on a project whose config writes no `port` for the host to listen on. No cktest pins it: a refusal line needs a place in a source file. |
| E1023 | The host of `ckc serve`, or of a compiler test's `# http`, could not listen on its port or start the program. No cktest reaches it. |
| E0981 | `ckc assembly` asked for a function the binary main starts holds no code for: it is inlined into its callers, no run from main reaches it, or the project does not declare it. No cktest reaches it: the verb is run by hand. |
