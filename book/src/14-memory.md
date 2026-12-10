# Memory

A value in CkLang is a plex: one block of memory whose size and layout the compiler knows before the program runs.
A record, a list, a data value and a frame are all plexes. There is no heap, no allocation, no garbage collector and
no size the run decides. This chapter shows how the compiler lays out each kind of value, how to read the layout with
`ckc memory`, and where the walls are.

## Every size is in the source

A list carries its capacity in its type: `List<Int, 2>` has two slots, always. It never grows. An append that does
not fit writes nothing and answers `CollectionFull`, a value the program must handle:

```ck 14-memory/no-growth/Main.ck
mod Main

// A list of 2 slots holds 40 and has 1 slot free. Appending 2 and 3 needs 2 slots, so the append writes nothing and
// answers CollectionFull: the list still holds 40 alone, in its first slot.
// returns: 42
fn main() -> Int {
    let mut levels: List<Int, 2> = [40];
    let mut full: Bool = false;
    mut {
        match levels.append([2, 3]) {
        | Unit => {}
        | CollectionFull => full = true
        }
    }
    if full && levels.pos() == 1 { 42 } else { 0 }
}
```

`levels.pos()` is the first empty slot, where the next append writes. The capacity is the most the list can hold, and
the program decides what to do when the data is more than that.

Because every capacity is a number in the source, every size is a number too, and so is every offset, every stride
and the whole stack. Law 1 says so: "every size, offset, capacity and location is a number the compiler computes from
source."

## Records and padding

A record lays out its fields in the order the source writes them. Each field sits at the next offset its alignment
allows: a `Bool` takes 1 byte at any offset, an `i32` 4 bytes at a multiple of 4, an `Int` 8 bytes at a multiple of
8. The bytes skipped to reach an alignment are padding. The record's own alignment is its most aligned field's, and
its size is rounded up to it, so a list of records keeps every field aligned.

```ck 14-memory/padding/Main.ck
mod Main

// Whether a reading is valid, when it was taken, and whether it was a spike.
record Loose { valid: Bool, at: Int, spike: Bool }

// The same three fields, the widest first.
record Tight { at: Int, valid: Bool, spike: Bool }

const loose: Loose = Loose { valid: true, at: 40, spike: false };
const tight: Tight = Tight { at: 2, valid: true, spike: false };

// 40 + 2 is 42.
// returns: 42
fn main() -> Int = loose.at + tight.at
```

`ckc memory` prints the layout of every record, data type, local and function frame of the program, then the stack.
Name plexes after the project to print only those:

```output 14-memory/padding memory Loose Tight
Loose     24 bytes, align 8

  @0   valid  Bool          1
  @1   ·      padding       7
  @8   at     Int as i64    8
  @16  spike  Bool          1
  @17  ·      padding       7

Tight     16 bytes, align 8

  @0   at     Int as i64    8
  @8   valid  Bool          1
  @9   spike  Bool          1
  @10  ·      padding       6
```

Each table is one plex: its name, its size in bytes and its alignment, then a row for each slot, with its offset after
`@`, its name, its type and its size. The bytes no field takes are rows of their own, marked `padding`. Read `Loose`:
`valid` at 0, then 7 bytes of padding so that `at` lands on 8, then `spike` at 16, then 7 bytes of tail padding to round
17 up to 24. A slot that holds other slots, such as a record inside a record, a list or a data type, has them indented
under it. `Tight` holds the same fields in 16 bytes, because its two Bools sit side by side after the Int. The compiler
never reorders fields: the order you write is the order in memory, and you choose it.

Padding costs bytes, never correctness. For everyday programs the order that reads best is the right one; reorder
only when the bytes matter.

## Data types and strings

A data value lays out as its tag, then its variant. The tag is a `u8` here, and every variant starts at one offset
after it, the alignment of the most aligned variant:

```ck 14-memory/shapes/Main.ck
mod Main

// What a probe measured: nothing yet, a level of one byte, or a position of two i32.
data Measure {
  | Nothing
  | Level { value: u8 }
  | Position { x: i32, y: i32 }
}

// The name of a probe, at most 8 bytes, and what it measured.
record Label { name: String<size: 8>, measure: Measure }

// The probe's position is 40 and 2: 42.
// returns: 42
fn main() -> Int {
    let probe: Label = Label { name: "p1", measure: Position { x: 40, y: 2 } };
    match probe.measure {
    | Nothing => 0
    | Level { value } => value::<Int>
    | Position { x, y } => x::<Int> + y::<Int>
    }
}
```

```output 14-memory/shapes memory Measure Measure::Position Label
Measure   12 bytes, align 4

  @0  tag                u8         1
  @1  ·                  padding    3
  @4  Measure::Nothing   variant    0
  @4  Measure::Level     variant    1
  @4    value            u8         1
  @4  Measure::Position  variant    8
  @4    x                i32        4
  @8    y                i32        4

Measure::Position  8 bytes, align 4

  @0  x  i32    4
  @4  y  i32    4

Label     24 bytes, align 4

  @0   name                 String<size: 8> as List<byte, size: 8>     9
  @0     bits               occupancy                                  1
  @1     bytes              byte                                       8
  @9   ·                    padding                                    3
  @12  measure              Measure                                   12
  @12    tag                u8                                         1
  @13    ·                  padding                                    3
  @16    Measure::Nothing   variant                                    0
  @16    Measure::Level     variant                                    1
  @16      value            u8                                         1
  @16    Measure::Position  variant                                    8
  @16      x                i32                                        4
  @20      y                i32                                        4
```

Each variant is a record of its own, named by its data type and its own name, and its fields are indented under it.
`Position` holds two `i32`, so it is aligned to 4, and every variant starts at 4. A `Measure` takes the tag, the padding
to 4 and its largest variant, 8 bytes: 12 in all, whichever variant it holds.

A string is a list of bytes, laid out as every list is: `name`, a `String<8>`, takes 1 byte of bits for its 8 slots,
then its 8 bytes.

## Lists

A list is two parts: its occupancy bits, one bit per slot that says whether the slot is filled, and its items, one
after another at a fixed stride. The stride is the size of one item.

```ck 14-memory/lists/Main.ck
mod Main

// A sample: a level and a flag, 4 bytes and 1 byte.
record Sample { level: i32, high: Bool }

// The last three samples a probe took.
record Window { samples: List<Sample, size: 3>, levels: List<i16, size: 4> }

const window: Window = Window {
    samples: [Sample { level: 40, high: false }, Sample { level: 2, high: true }],
    levels: [7]
};

// Two samples are filled and one level: 2 * 20 + 2 * 1 is 42.
// returns: 42
fn main() -> Int = (window.samples.pos() * 20) + (window.levels.pos() * 2)
```

`ckc memory` takes several names at once:

```output 14-memory/lists memory Window Sample
Window    40 bytes, align 4

  @0   samples  List<Sample, size: 3>    28
  @0     bits   occupancy                 1
  @1     ·      padding                   3
  @4     items  Sample x 3               24
  @28  levels   List<i16, size: 4>       10
  @28    bits   occupancy                 1
  @29    ·      padding                   1
  @30    items  i16 x 4                   8
  @38  ·        padding                   2

Sample    8 bytes, align 4

  @0  level  i32        4
  @4  high   Bool       1
  @5  ·      padding    3
```

A `Sample` is 8 bytes: 5 of data and 3 of tail padding. In a `Window`, `samples.bits` takes 1 byte at 0, which holds
the 3 bits of the 3 slots. The 3 bytes after it are padding, because the items start at 4, the alignment of a `Sample`,
and take 3 slots of 8 bytes, 24 in all. `levels` follows at 28 with its own byte of bits, and its 4 items of 2 bytes
start at 30, after one byte of padding. The list lies inside the record, so a `Window` is one block of 40 bytes with no
pointer in it.

## A path is an offset

`window.samples` is not a lookup at run time. Its bits lie at offset 0 of the window and its items at offset 4, numbers
the compiler knows. A path through records and lists is a sum of offsets, so a path to a field that does not exist is
refused:

```ck 14-memory/no-field/Main.ck
mod Main

// A point on a grid of whole numbers.
record Point { x: Int, y: Int }

const corner: Point = Point { x: 3, y: 4 };

// A Point has no field z, so the path corner.z names no offset.
// refuses: E0814: 10, 27
fn main() -> Int = corner.z
```

```output 14-memory/no-field check
no-field/Main.ck:10:27: error[E0814]: no record or variant declares a field `z`
```

An index is an offset too: slot `i` of a list lies at the items' offset plus `i` times the stride. When the compiler
knows the index, it knows whether the slot exists, and an index past the capacity is refused:

```ck 14-memory/past-the-end/Main.ck
mod Main

// A list of 2 slots holds the slots 0 and 1, so slot 2 lies past its end.
// refuses: E0756: 8, 18
fn main() -> Int {
    let levels: List<Int, 2> = [40, 2];
    let at: Int = 2;
    match levels[at] { | Some(v) => v | None => 0 }
}
```

```output 14-memory/past-the-end check
past-the-end/Main.ck:8:18: error[E0756]: index 2 is outside the declared size bound 2
```

A read inside the capacity answers an `Option`: `Some` of the item when the slot is filled, `None` when it is empty:

```ck 14-memory/empty-slot/Main.ck
mod Main

// A list of 4 slots holds 3 levels, in the slots 0 to 2. Slot 3 lies inside the capacity, but it is empty.
// returns: 42
fn main() -> Int {
    let levels: List<Int, 4> = [10, 20, 12];
    match levels[3] { | Some(v) => v | None => 42 }
}
```

When the compiler cannot know the index, the read carries a check that the next chapter, on proofs and bounds,
explains.

## Frames, registers and temporaries

Each function has a frame: the bytes its call takes on the stack. `ckc memory` prints it under the function's name,
and every local by its function's name and its own:

```ck 14-memory/frames/Main.ck
mod Main

// The bytes of a list, added up. Four bytes of at most 255 add up to at most 1020, so the sum never overflows.
fn total(levels: List<u8, size: 4>) -> Int {
    let mut sum: Int = 0;
    for level in levels {
        mut sum with sum + level::<Int>;
    }
    sum
}

// 10 + 20 + 12 is 42.
// returns: 42
fn main() -> Int {
    let levels: List<u8, 4> = [10, 20, 12];
    total(levels)
}
```

```output 14-memory/frames memory levels
main.levels: List<u8, size: 4>  5 bytes, align 1

  @0  bits   occupancy    1
  @1  items  u8 x 4       4
```

```output 14-memory/frames memory main
fn main   16 bytes, align 8

  @0        main_levels   List<u8, size: 4>    5
  @5        ·             padding              3
  @8        temporary     Bool                 8  from Main.ck:6:5
  register  main_levels   address              0
  register  main_sum      Int as i64           0
  register  main_level    u8                   0
  register  main_slot.at  Int as i64           0

calls     72 bytes

  fn main      72
```

`ckc memory` lays out the program as `ckc build` compiles it, with the optimisations on. `total` is called from one
place, so its body runs inside `main` and its locals are `main`'s: `main_sum` is the `sum` of `total`. The size column
is the bytes a slot takes in the frame. Read the rows from the top:

- `main_levels`: the list lies in the frame at offset 0 and takes 5 bytes, its byte of bits and 4 items of 1 byte. The 3
  bytes after it are padding, so that the temporaries lie at 8.
- `temporary`: a value the function computes on the way, here the bit the `for` of line 6 reads to know whether a slot
  holds a level. Each temporary that lives in memory has a row of its own, after the named locals, and the row ends
  with the line and column of the source it came from.
- `main_levels` as `address`: the parameter `levels` of `total` is the address of that list, and it lives in a register.
- `main_sum`, `main_level` and `main_slot.at`, the loop's place in the list, each live in a register for the whole
  function. A row marked `register` takes no byte of the frame, so its size is 0.

Under the frame, `calls` is the function's call stack: the deepest chain of calls down from a call of it, each
function with the bytes a call to it takes on the stack, its frame, its return address and the registers it saves.
`main` calls nothing once `total` runs inside it, so its chain is `main` alone, 16 bytes of frame, 8 of return address
and 48 of the six registers it saves.

A value stored whole, as a list is, lives in the frame. Every slot keeps its place for the whole function, so the frame
is one fixed layout, and its size is a number.

The stack a program needs is a number too: the bytes its deepest chain of calls takes. The binary carries that number,
and its start-up code maps the whole stack before `main` runs. `ckc binary` reads it from the binary:

```output 14-memory/padding binary
stack     47 B   ck_stack_bytes, absolute
```

## The whole program on one page

`ckc memory --html` draws the same layout as one HTML page: every type, local and frame as bytes to scale, padding
included, and the stack along its deepest call chain. It writes the page to `-o` or the temp directory, prints its
path and opens it:

```sh
ckc memory padding --html
```

## What is not here yet

The design runs a program in two phases: the first learns the hard sizes, such as the size of a file, and the second
runs the bounded program with those sizes fixed. The compiler has no first phase today. Every size in this chapter
comes from the source alone.
