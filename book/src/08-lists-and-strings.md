# Lists and strings

CkLang has one sequence, `List<T, size: n>`: `n` slots of type `T`. `n` is the list's capacity, and it is part of the
type, so it is known when the program compiles. A list never grows, and nothing is allocated at run time: a
`List<Int, 4>` is four `Int` slots wherever it lies. A string is a list of bytes.

The capacity is the list's part `size`. Where the type is set, as a `let`'s type or a function's answer, it may stand
alone, `List<Int, 4>`. A parameter's type is a pattern, so it names the part, `List<Int, size: 4>`; a capacity by
position there is refused, E1001. [Traits and generics](09-traits-and-generics.md) says what a pattern binds.

## Slots, filled or empty

Every slot of a list exists from the start, and each is filled or empty. A literal fills the first slots, `[4, 5]`,
and leaves the rest empty. `len()` is the number of slots, the capacity. `pos()` is the first empty slot, where the
next append writes. `mut xs[i] with v;` fills one slot:

```ck 08-lists-and-strings/slots/Main.ck#main
// xs has 8 slots and fills the first two, so its first empty slot is 2. ys fills slots 0, 1 and 3: its first empty
// slot is 2 as well. 8 + 2 + 4 + 2 is 16.
// returns: 16
fn main() -> Int {
    let xs: List<Int, 8> = [4, 5];
    let mut ys: List<Int, 4> = [1, 2];
    mut ys[3] with 9;
    xs.len() + xs.pos() + ys.len() + ys.pos()
}
```

`clear(i)` empties one slot where it lies, and `clear()` every slot. The list keeps its capacity:

```ck 08-lists-and-strings/slots/Main.ck#clear
// `clear(i)` empties one slot where it lies, and `clear()` every slot.
test fn clear_empties_slots_where_they_lie() -> Unit {
    let mut xs: List<Int, 4> = [1, 2, 3];
    xs.clear(0);
    Assert::that(xs.pos() == 0);
    Assert::that(xs.len() == 4);
    xs.clear();
    Assert::that(xs == []);
}
```

`[]` is the list with every slot empty.

## Reading a slot

A slot may be empty, so `xs[i]` answers an `Option` of the element: `Some` of its value when the slot is filled, and
`None` when it is empty. The caller matches both, as [Data and unions](07-data-and-unions.md) shows:

```ck 08-lists-and-strings/read/Main.ck#at
// A read of a slot answers an Option: Some of its value when the slot is filled, None when it is empty.
fn at(xs: List<Int, size: 4>, i: Int) -> Int =
    match xs[i] {
    | Some(v) => v
    | None => 100
    }
```

```ck 08-lists-and-strings/read/Main.ck#main
// Slot 1 holds 2, and slot 3 lies inside the capacity but was never written: 2 + 100 is 102.
// returns: 102
fn main() -> Int {
    let xs: List<Int, 4> = [1, 2];
    at(xs, 1) + at(xs, 3)
}
```

An index lies inside the capacity. A read the compiler can see past it is refused while compiling:

```ck 08-lists-and-strings/past-the-end/Main.ck
mod Main

// xs has the slots 0 and 1, and `at` is 2 whenever the read runs.
// refuses: E0756: 8, 14
fn main() -> Int {
    let xs: List<Int, 2> = [1, 2];
    let at: Int = 2;
    match xs[at] {
    | Some(v) => v
    | None => 0
    }
}
```

```output 08-lists-and-strings/past-the-end check
past-the-end/Main.ck:8:14: error[E0756]: index 2 is outside the declared size bound 2
```

An index the compiler cannot prove inside the capacity is checked when the program runs. Here the indexes come out of
a list's slots:

```ck 08-lists-and-strings/checked/Main.ck
mod Main

fn at(xs: List<Int, size: 4>, i: Int) -> Int =
    match xs[i] {
    | Some(v) => v
    | None => 100
    }

// The indexes come out of a list's slots, which the compiler does not follow, so it cannot prove them inside the 4
// slots of xs. Slot 1 holds 2, and slot 3 is empty: 2 + 100 is 102.
// returns: 102
fn main() -> Int {
    let xs: List<Int, 4> = [1, 2];
    let picks: List<Int, 2> = [1, 3];
    let mut total: Int = 0;
    for p in picks {
        mut total with total + at(xs, p);
    }
    total
}
```

`ckc flow` prints what the compiler proved about each read, and what it left to a check at run time:

```output 08-lists-and-strings/checked flow
main 16:5 the count of for p in picks fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 2 by a loop moves the count of for p in picks by 1 on each of at most 2 passes; the test for p in picks at 16:5
main 17:24 total + at(xs, p) fits -9223372036854775808 to 9223372036854775807  checked at run time
at 4:11 xs[i] inside 4  checked at run time
at requires xs[i] inside 4
main 17:32 at(xs, p) for at requires xs[i] inside 4  checked at run time
checked/Main.ck:17:24: warning[E0795]: `total + at(xs, p)` may overflow `i64`, and the program crashes at run time if it does
```

## Walking a list

`for x in xs` runs once per filled slot, in slot order, and skips the empty ones. `for (x, i) in xs` gives the slot of
each value too:

```ck 08-lists-and-strings/loops/Main.ck#sum
// `for` visits the filled slots in order and skips the empty ones.
fn sum(xs: List<Int, size: 6>) -> Int {
    let mut total: Int = 0;
    for x in xs {
        mut total with total + x;
    }
    total
}
```

```ck 08-lists-and-strings/loops/Main.ck#weighted
// `for (x, i)` gives each value with its slot.
fn weighted(xs: List<Int, size: 6>) -> Int {
    let mut total: Int = 0;
    for (x, i) in xs {
        mut total with total + x * i;
    }
    total
}
```

```ck 08-lists-and-strings/loops/Main.ck#main
// Slot 1 is emptied, so the loops see 1 in slot 0 and 3 in slot 2: the sum is 4 and the weighted sum 0 + 6.
// 4 * 10 + 6 is 46.
// returns: 46
fn main() -> Int {
    let mut xs: List<Int, 6> = [1, 2, 3];
    xs.clear(1);
    sum(xs) * 10 + weighted(xs)
}
```

## Appending

`xs.append(ys)` writes the filled items of `ys` into the free slots of `xs`, the first empty one first. `xs` keeps
its type and is written where it lies. When the items do not all fit, the append writes nothing and answers the
error `CollectionFull`, so its answer is `Unit or CollectionFull`.

A function that changes its caller's list takes it as a `mut` parameter: the caller lends its list, and every write
lands in the caller's list:

```ck 08-lists-and-strings/fill/Main.ck#push
// `append` writes the filled items of its argument into the free slots of the list, where the list lies. It answers
// Unit, or CollectionFull when the items do not all fit, and then writes nothing. `mut xs` lends the caller's list to
// this function, which writes it in place.
fn push(mut xs: List<Int, size: 4>, x: Int) -> Bool =
    match xs.append([x]) {
    | Unit => true
    | CollectionFull => false
    }
```

```ck 08-lists-and-strings/fill/Main.ck#main
// Two pushes fit the two free slots, and the third finds the list full: 4 items and 2 pushes that worked, 42.
// returns: 42
fn main() -> Int {
    let mut xs: List<Int, 4> = [1, 2];
    let mut worked: Int = 0;
    if push(xs, 3) { mut worked with worked + 1; }
    if push(xs, 4) { mut worked with worked + 1; }
    if push(xs, 5) { mut worked with worked + 1; }
    xs.pos() * 10 + worked
}
```

`CollectionFull` is a record of the stdlib, `CollectionFull { free: Int, needed: Int }`:

```ck 08-lists-and-strings/fill/Main.ck#full
// The error says how many slots were free and how many the items needed.
test fn an_append_past_the_free_slots_writes_nothing() -> Unit {
    let mut xs: List<Int, 4> = [1, 2, 3];
    let ys: List<Int, 2> = [7, 8];
    let mut free: Int = 0;
    mut {
        match xs.append(ys) {
        | Unit => {}
        | full: CollectionFull => free = full.free
        }
    }
    Assert::that(free == 1);
    Assert::that(xs == [1, 2, 3])
}
```

A `mut { }` block lets the arms inside it assign, as `free = full.free` does here.

The append's answer must be matched. A call that stands as a statement drops what it answers, and an error is not
dropped:

```ck 08-lists-and-strings/append-unmatched/Main.ck
mod Main

// The append's answer may be CollectionFull, and a statement would drop it.
// refuses: E0863: 7, 5
fn main() -> Int {
    let mut xs: List<Int, 4> = [1];
    xs.append([2]);
    xs.pos()
}
```

```output 08-lists-and-strings/append-unmatched check
append-unmatched/Main.ck:7:5: error[E0863]: `xs.append([2]);` answers Unit or CollectionFull, and a call stands as a statement only where it answers Unit
```

`append`, `clear` and a slot's write change the list, so the list is a `let mut` or a `mut` parameter:

```ck 08-lists-and-strings/append-plain/Main.ck
mod Main

// xs is a plain `let`, and append writes its list.
// refuses: E0788: 7, 11
fn main() -> Int {
    let xs: List<Int, 4> = [1];
    match xs.append([2]) {
    | Unit => {}
    | CollectionFull => {}
    }
    xs.pos()
}
```

```output 08-lists-and-strings/append-plain check
append-plain/Main.ck:7:11: error[E0788]: `xs` is not declared `mut`, so no write changes it
```

## Comprehensions

A comprehension builds a list from another, one element per element, in lambda syntax: `[for n in xs => n * 2]`. It
writes each element straight into its destination, the `let` it initialises or the list a function returns, so no
list is built in between:

```ck 08-lists-and-strings/doubled/Main.ck#doubled
// One element per element of xs, written straight into the list the caller receives.
fn doubled(xs: List<Int, size: 4>) -> List<Int, 4> = [for n in xs => n * 2]
```

An `if` after the source keeps only the elements it holds for:

```ck 08-lists-and-strings/doubled/Main.ck#big
// `if` keeps the elements it holds for. The capacity stays 5; the list fills as many slots as it kept.
fn big(xs: List<Int, size: 5>) -> List<Int, 5> = [for n in xs if n > 2 => n]
```

The braces around the body are optional, and a body of more than one statement takes them:

```ck 08-lists-and-strings/doubled/Main.ck#main
// [1, 2, 3] doubled is [2, 4, 6], and [1, 5, 2, 7, 3] keeps 5, 7 and 3. A body of more than one line takes braces.
// 3 kept, so 3 * 100 + 2 + 4 + 6 + 2 * 1 + 2 * 2 + 2 * 3 is 324.
// returns: 324
fn main() -> Int {
    let xs: List<Int, 4> = [1, 2, 3];
    let ys: List<Int, 5> = [1, 5, 2, 7, 3];
    let kept: List<Int, 5> = big(ys);
    let wide: List<Int, 8> = [for n in xs => {
        let twice: Int = n * 2;
        twice
    }];
    let mut total: Int = kept.pos() * 100;
    for n in doubled(xs) {
        mut total with total + n;
    }
    for n in wide {
        mut total with total + n;
    }
    total
}
```

The destination's capacity is the source's or more, since every element may be kept:

```ck 08-lists-and-strings/too-small/Main.ck
mod Main

// A comprehension may write one element per slot of xs, 4, and small holds 2.
// refuses: E0715: 7, 31
fn main() -> Int {
    let xs: List<Int, 4> = [1, 2];
    let small: List<Int, 2> = [for n in xs => n];
    small.pos()
}
```

```output 08-lists-and-strings/too-small check
too-small/Main.ck:7:31: error[E0715]: the value measures 4 but its declared size bound is 2
```

## Joining and cutting

`a ++ b` makes a new list whose capacity is the sum of both, and changes neither. It moves no item: slot `i` of the
answer is slot `i` of `a`, filled or empty, and slot `n + j` is slot `j` of `b`:

```ck 08-lists-and-strings/concat/Main.ck#join
// `++` makes a list of both sizes: a String<3> and a String<4> make a String<7>. Slot i of the answer is slot i of the
// first, and slot 3 + j is slot j of the second. It changes neither.
fn join(first: String<size: 3>, second: String<size: 4>) -> String<7> = first ++ second
```

```ck 08-lists-and-strings/concat/Main.ck#main
// "abc" fills the three slots of the first and "defg" the four of the second: the answer fills all 7.
// returns: 7
fn main() -> Int = join("abc", "defg").pos()
```

An empty slot of the first list stays a hole in the answer:

```ck 08-lists-and-strings/concat/Main.ck#holes
// "ab" leaves slot 2 of its String<3> empty, so the joined string has a hole at 2: it is not "abdefg", and it shows as it.
test fn concat_keeps_every_slot_where_it_was() -> Unit {
    let joined: String<7> = join("ab", "defg");
    Assert::that(joined.pos() == 2);
    Assert::that(joined != "abdefg");
    Assert::that(joined.show() == "abdefg")
}
```

`show()` writes a string's filled bytes in slot order, the holes skipped.

`cut<n>()` keeps the first `n` slots, each where it was, and drops the rest. Its answer has `n` slots:

```ck 08-lists-and-strings/cut/Main.ck#main
// `cut<n>()` keeps the first n slots, each where it was, and drops the rest: "hello" cut to 3 is "hel", a String<3>.
// [1, 2, 3] in 8 slots cut to 2 is [1, 2] in 2. 3 + 2 is 5.
// returns: 5
fn main() -> Int {
    let s: String<3> = "hello".cut<3>();
    let xs: List<Int, 8> = [1, 2, 3];
    let ys: List<Int, 2> = xs.cut<2>();
    s.pos() + ys.pos()
}
```

```ck 08-lists-and-strings/cut/Main.ck#test
test fn a_cut_keeps_what_it_keeps_in_place() -> Unit {
    let s: String<3> = "hello".cut<3>();
    Assert::that(s == "hel")
}
```

A cut loses the slots past `n`, so it is a step with a name. [Traits and generics](09-traits-and-generics.md) shows
`::<T>`, the conversion that never loses a slot.

## Strings

`String<N>` is `List<byte, N>`: a string is a list of bytes, not a type of its own. A bare `String` is a `String<64>`.
A string literal fills the first slots with its bytes, as a list literal does:

```ck 08-lists-and-strings/strings/Main.ck#count
// A string is a list of bytes, so `for` walks its bytes.
fn count(text: String, target: byte) -> Int {
    let mut found: Int = 0;
    for b in text {
        if b == target {
            mut found with found + 1;
        }
    }
    found
}
```

```ck 08-lists-and-strings/strings/Main.ck#main
// "hello" fills 5 of the 8 slots of a String<8>, and a bare String has 64 slots. "the quick brown fox" holds two o's,
// and `'o'::<byte>` is the byte of the character o.
// 8 + 5 + 64 + 2 is 79.
// returns: 79
fn main() -> Int {
    let word: String<8> = "hello";
    let text: String = "the quick brown fox";
    word.len() + word.pos() + text.len() + count(text, 'o'::<byte>)
}
```

`'o'` is a `Char`, a Unicode character, and `'o'::<byte>` converts it to its byte.

A string compares, reads a slot, joins with `++` and cuts as any list does:

```ck 08-lists-and-strings/strings/Main.ck#equal
// Two strings are equal when they fill the same slots with the same bytes.
test fn strings_compare_their_filled_slots() -> Unit {
    let abc: String = "abc";
    Assert::that(abc == "abc");
    Assert::that(abc != "abd");
    Assert::that(abc != "abcd")
}
```

```ck 08-lists-and-strings/strings/Main.ck#bytes
// A read of a string's slot answers an Option of its byte, as any list's does.
test fn a_string_reads_a_byte_per_slot() -> Unit {
    let word: String<8> = "hello";
    let first: byte = match word[0] {
    | Some(b) => b
    | None => 0
    };
    Assert::that(first == 'h'::<byte>)
}
```

A literal longer than the string's capacity is refused:

```ck 08-lists-and-strings/too-long/Main.ck
mod Main

// "hello world" is 11 bytes, and a String<5> holds 5.
// refuses: E0715: 6, 28
fn main() -> Int {
    let short: String<5> = "hello world";
    short.pos()
}
```

```output 08-lists-and-strings/too-long check
too-long/Main.ck:6:28: error[E0715]: the value measures 11 but its declared size bound is 5
```

## Printing text

`Console::line` writes a `String` and then a line break. A literal goes straight in. A string of another capacity goes
in through `::<String>`, which widens it to 64 slots:

```ck 08-lists-and-strings/print/Main.ck#main
// Console::line takes a String, a String<64>. A literal goes straight in. The joined String<11> goes in through
// `::<String>`, which widens it to 64 slots and loses nothing.
// prints: hello
// prints: hello world
// returns: 0
fn main() effect Console -> Int {
    Console::line("hello");
    let first: String<5> = "hello";
    let second: String<6> = " world";
    Console::line((first ++ second)::<String>);
    0
}
```

```sh
ckc run print
```

```output 08-lists-and-strings/print run
hello
hello world
```

A number prints through its `show()`, which answers its digits as a `String`:

```ck 08-lists-and-strings/numbers/Main.ck#main
// `show()` writes an Int's decimal digits, the most significant first, after a `-` when it is negative. 0 is the one
// digit 0.
// prints: 42
// prints: -7
// prints: 0
// returns: 0
fn main() effect Console -> Int {
    let answer: Int = 42;
    let below: Int = 0 - 7;
    let none: Int = 0;
    Console::line(answer.show());
    Console::line(below.show());
    Console::line(none.show());
    0
}
```

```output 08-lists-and-strings/numbers run
42
-7
0
```
