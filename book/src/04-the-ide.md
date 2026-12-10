# The IDE

With the languages of old, we always got a bespoke IDE. CkLang is such a different system that its author decided to go
that route too:

> With the languages of old, we always got a bespoke IDE, because CkLang is such a different system, I have decided to
> go that route.

So the IDE is not a plugin for a general editor. It is built with the compiler, in the same repository, and it shows
what only this compiler knows: the memory of a value, the stack a function asks for, the reasons behind a proof. It
reads them from `ckc` itself, so what it shows is what `ckc memory` and `ckc check` print.

This chapter covers what the IDE on master shows today: the files of a project, highlighting, the diagnostics of a
compile with the reasons of a proof, the layout of a record, and a function's frame and call stack. It has no
images. Each thing the IDE shows is also a verb of `ckc`, and the outputs below are what the compiler answers.

## Starting it

```sh
ckc ide --path rooms
```

`--path` names the project's directory. The IDE serves it on `127.0.0.1`, port 4610 unless `--port` names another, and
prints the address. Open it in a browser. It runs until you stop it. The launcher adds `--stdlib`, as for every verb.

The page has the project's files on the left, the editor in the middle, the diagnostics under it, and a side bar called
Memory on the right. Click a file to open it. The first `Main.ck` opens by itself.

This chapter's two projects are `rooms`, which lays out a record and a chain of calls:

```ck 04-the-ide/rooms/Main.ck
mod Main

// A room on a floor plan, in whole metres.
record Room { width: Int, depth: Int }

// The floor a room covers, in square metres.
fn floor(room: Room) -> Int = room.width * room.depth

// The floor of `rows` rooms like this one, counted a room at a time.
fn rec<8> row(room: Room, rows: Int) -> Int = if rows <= 0 { 0 } else { floor(room) + row(room, rows - 1) }

const hall: Room = Room { width: 2, depth: 5 };

// Three halls of 10 square metres.
// returns: 30
fn main() -> Int = row(hall, 3)
```

and `narrow`, which the compiler refuses.

## Highlighting and the compile

An edit and a save do different work:

- On every edit, the text goes to `ckc`'s own lexer alone, and the editor colours keywords, types, numbers, text and
  comments from what it answers. Nothing else runs.
- On save, Ctrl-S, the IDE writes the file and runs the full compile: the names, the types, the effects, the proofs and
  the lowering, as `ckc check` does.

The two are apart because the IDE needs fast highlighting while the compiler needs real proofs and checking. A lexer
answers between two keystrokes. A proof does not, and a proof that ran on half a sentence would only be wrong. So the
colours follow your typing, and every other thing the page shows, the diagnostics and the memory, is from the last
save. Once the text has changed since the save, the page says so: the diagnostics are marked as from the last save,
and the side bar asks you to save to lay the changes out.

While the lexer refuses the text, as inside a string you have not closed, the page names the refusal under the editor
and the colours it gave last stay, moving with your edits.

## Errors and their reasons

A save puts each diagnostic of the compile in three places: a wavy mark over the place it points to, its terse line
under the line it ends on, and a list of all of them under the editor, grouped by file. Click an entry of the list and
the editor opens its place. Errors, warnings and defects of the compiler itself are told apart.

Each diagnostic offers two things one click away. Its help opens under it, the line `ckc check --verbose` prints. Its
code, such as `E0840`, opens the book's explanation of that code from [Diagnostics](19-diagnostics.md).

`narrow` narrows a reading into a `u8` after a test that lets only large readings through:

```ck 04-the-ide/narrow/Main.ck
mod Main

// A level as one byte. Not every Int is a u8, so every call must pass one that is.
fn level(reading: Int) -> u8 = reading::<u8>

// The test lets only readings of 300 or more reach level, and no u8 holds them.
// refuses: E0840: 12, 27
fn loudest(readings: List<Int, size: 4>) -> Int {
    let mut top: Int = 0;
    for reading in readings {
        if reading >= 300 {
            mut top with (level(reading))::<Int>;
        }
    }
    top
}

fn main() -> Int = loudest([1, 2, 3, 4])
```

`ckc check` prints the refusal and its help:

```output 04-the-ide/narrow check --verbose
narrow/Main.ck:12:27: error[E0840]: `reading` in `level` never fits `u8` by the values `level(reading)` passes: the proofs know it lies from 300 to 9223372036854775807, outside 0 to 255

12 |             mut top with (level(reading))::<Int>;
   |                           ^^^^^^^^^^^^^^

Test that it lies from 0 to 255 before it, or keep it in a type that holds it.
```

The IDE shows more than that. A refusal of a proof rests on facts, its reasons, and the IDE puts each one where the
source states it. Put the cursor on the line of the diagnostic, or click it, and it marks the test `reading >= 300` at
line 11 and words it at the end of that line, beside the code that makes it. A reason that no place of the open file
states, such as what a type holds, is listed in the diagnostic's own line. A reason in another file carries that
file's place, and a click opens it. Here the reasons are three:

- the value lies in 300 to 9223372036854775807;
- the test `reading >= 300`, marked on line 11;
- a load of an `Int` place holds the whole range of an `i64` by its type.

The marks move with your edits, so a mark stays on the text it was made for. The reasoning is of the last save, as
every diagnostic is.

## Memory

The side bar answers one question: what is the compiler's layout of what the cursor names? Rest the cursor on a
declaration, or on a use of the name, and the bar shows it. `ckc memory` prints the same entry, and takes a place as
the cursor gives it, a file, a line and a column.

On the declaration of `Room`, or on a use of it, the bar shows the record's plex: its size and alignment, a strip of
its bytes drawn to scale, each field in it, and a table of each field with its type, its offset and its size.

```output 04-the-ide/rooms memory Main.ck:4:8
Room      16 bytes, align 8

  @0  width  Int as i64    8
  @8  depth  Int as i64    8
rooms/Main.ck:10:73: warning[E0795]: `floor(room) + row(room, rows - 1)` may overflow `i64`, and the program crashes at run time if it does
rooms/Main.ck:10:73: warning[E0795]: `room.width * room.depth` in `floor` may overflow `i64` by the values `floor(room)` passes, and the program crashes at run time if it does
```

`ckc memory` prints the compile's warnings after the layout; the IDE shows them inline instead.

A field that holds a record, a data type or a list is a row you click to step into its own layout, and the way back is
a link above it. A data type's variants and the padding the compiler leaves between fields show in the strip as they
fall in memory. A name with several instances, such as a generic record, lists each instance.

## The call stack

On the declaration of a function, or a call of it, the bar shows the function's frame, laid out as a record is, each
slot at its offset. Under it comes its call stack: the deepest chain of calls down from a call of the function, each
function on it with the bytes its frames take on the stack, as one strip to scale and a table.

```output 04-the-ide/rooms memory Main.ck:10:11
fn row    32 bytes, align 8

  @0        temporary  address       8  from Main.ck:10:87
  @8        temporary  Int as i64    8  from Main.ck:10:97
  @16       temporary  Int as i64    8  from Main.ck:10:87
  @24       temporary  Int as i64    8  from Main.ck:10:87
  register  row_room   address       0
  register  row_rows   Int as i64    0

calls     728 bytes

  fn row    8 frames of 88    704
  fn floor                     24
rooms/Main.ck:10:73: warning[E0795]: `floor(room) + row(room, rows - 1)` may overflow `i64`, and the program crashes at run time if it does
rooms/Main.ck:10:73: warning[E0795]: `room.width * room.depth` in `floor` may overflow `i64` by the values `floor(room)` passes, and the program crashes at run time if it does
```

`row` recurses up to its bound of 8, so the chain holds 8 frames of 88 bytes, 704, and then one call of `floor`,
24: 728 bytes in all. A lambda that reenters a recursion says so, and its calls count in that recursion's call
stack.

The warnings of the compile print after the layout, as above, and show in the IDE too. `ckc check` prints them alone:

```output 04-the-ide/rooms check
ckc: rooms is clean
rooms/Main.ck:10:73: warning[E0795]: `floor(room) + row(room, rows - 1)` may overflow `i64`, and the program crashes at run time if it does
rooms/Main.ck:10:73: warning[E0795]: `room.width * room.depth` in `floor` may overflow `i64` by the values `floor(room)` passes, and the program crashes at run time if it does
```

They sit inline under line 10, marked as warnings and not as errors. [Memory](14-memory.md) explains the layouts and
[Proofs and bounds](15-proofs-and-bounds.md) the proofs.

## What the IDE does not show yet

The assembly of a function, a call chain's effects and its boundaries, and highlighting by call chain are still to
come. When a slice lands, this chapter gets it.
