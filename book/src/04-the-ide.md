# The IDE

> With the languages of old, we always got a bespoke IDE, because CkLang is such a different system, I have decided to
> go that route.

So the IDE is not a plugin for a general editor. It is built with the compiler, in the same repository, and it shows
what only this compiler knows: the memory of a value, the stack a function asks for, the reasons behind a proof. It
reads them from `ckc` itself, so what it shows is what `ckc memory`, `ckc assembly` and `ckc check` print.

This chapter covers the files of a project, highlighting, the diagnostics of a compile with the reasons of a proof, the
layout of a record, a function's frame and call stack, and its assembly. Each thing the IDE shows is also a verb of `ckc`, and the
outputs below are what the compiler answers.

## Starting it

```sh
ckc ide --path rooms
```

`--path` names the project's directory. The IDE serves it on `127.0.0.1`, port 4610 unless `--port` names another, and
prints the address. Open it in a browser. It runs until you stop it. The launcher adds `--stdlib`, as for every verb.

The page has the project's files on the left, the editor in the middle, the diagnostics under it, and a side bar on the
right: Memory, and under it Assembly. Click a file to open it. The first `Main.ck` opens by itself.

This chapter's projects are `rooms`, which lays out a record and a chain of calls:

```ck 04-the-ide/rooms/Main.ck
mod Main

// A room on a floor plan, in whole metres, each side at most 255.
record Room { width: u8, depth: u8 }

// The floor a room covers, in square metres. Two sides of at most 255 cover at most 65025.
fn floor(room: Room) -> Int = room.width::<Int> * room.depth::<Int>

// The floor space of a tower of `levels` rooms like this one, each level adding its floor to what lies below it.
// Past a million square metres the count stays where it is, which keeps every sum inside an Int.
fn rec<8> tower(room: Room, levels: Int) -> Int {
    if levels <= 0 {
        0
    } else {
        let below: Int = tower(room, levels - 1);
        if below > 1000000 { below } else { below + floor(room) }
    }
}

const hall: Room = Room { width: 2, depth: 5 };

// A tower of 3 halls covers 3 * 10 square metres.
// returns: 30
fn main() -> Int = tower(hall, 3)
```

`narrow`, which the compiler refuses, and `hall`, whose one function the compiler inlines.

## Highlighting and the compile

An edit and a save do different work:

- On every edit, the text goes to `ckc`'s own lexer alone, and the editor colours keywords, types, numbers, text and
  comments from what it answers. Nothing else runs.
- On save, Ctrl-S, the IDE writes the file and runs the full compile: the names, the types, the effects, the proofs and
  the lowering, as `ckc check` does.

The two are apart because the IDE needs fast highlighting while the compiler needs real proofs and checking. A lexer
answers between two keystrokes. A proof does not, and a proof that ran on half a sentence would only be wrong. So the
colours follow your typing, and every other thing the page shows, the diagnostics, the memory and the assembly, is from
the last save. Once the text has changed since the save, the page says so: the diagnostics are marked as from the last
save, and the side bar asks you to save to lay the changes out. The side bar asks the last save's compile about the
cursor's place in the text that save saw, as the marks of the diagnostics move with your edits, so a declaration your
edits moved still answers. Where the cursor stands in text the last save never saw, the side bar asks you to save.

While the lexer refuses the text, as inside a string you have not closed, the page names the refusal in the status line
at the top right, above the editor, and the colours it gave last stay, moving with your edits.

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
Room      2 bytes, align 1

  @0  width  u8    1
  @1  depth  u8    1
```

A field that holds a record, a data type or a list is a row you click to step into its own layout, and the way back is
a link above it. A data type's variants and the padding the compiler leaves between fields show in the strip as they
fall in memory. A name with several instances, such as a generic record, lists each instance.

## The call stack

On the declaration of a function, or a call of it, the bar shows the function's frame, laid out as a record is, each
slot at its offset. Under it comes its call stack: the deepest chain of calls down from a call of the function, each
function on it with the bytes its frames take on the stack, as one strip to scale and a table.

```output 04-the-ide/rooms memory Main.ck:11:11
fn tower  32 bytes, align 8

  @0        temporary     Int as i64    8  from Main.ck:15:38
  @8        temporary     Int as i64    8  from Main.ck:15:26
  @16       temporary     address       8  from Main.ck:16:53
  @24       temporary     Int as i64    8  from Main.ck:16:53
  register  tower_room    address       0
  register  tower_levels  Int as i64    0
  register  tower_below   Int as i64    0

calls     728 bytes

  fn tower  8 frames of 88    704
  fn floor                     24
```

`tower` recurses up to its bound of 8, so the chain holds 8 frames of 88 bytes, 704, and then one call of `floor`,
24: 728 bytes in all. A lambda that reenters a recursion says so, and its calls count in that recursion's call
stack.

## Assembly

Under Memory, the side bar has Assembly. It is off until you ask for it: click Show, and it shows the x86 assembly of
the function the cursor names, found as the call stack finds it: on its declaration, on a call of it, or anywhere in its
body. While it is on, it follows the cursor, and Hide turns it off. The text is what `ckc assembly` prints for that
function, from the binary the last save's compile emits: the code `ckc build` links. `ckc assembly` takes a place as the
cursor gives it too. On the declaration of `floor` in `rooms`:

```output 04-the-ide/rooms assembly Main.ck:7:4
	.type "ck_Main.floor", @function
"ck_Main.floor":
	push %rbx
	push %rbp
	mov %rdi, %rbx
".Lck_Main.floor_entry":
".Lck_Main.floor_block0":
	movzbq 0(%rbx), %rbp
	movzbq 1(%rbx), %rcx
	imul %rcx, %rbp
	mov %rbp, %rax
".Lck_Main.floor_return0":
	pop %rbp
	pop %rbx
	ret
	.size "ck_Main.floor", .-"ck_Main.floor"
```

`floor` reads the two bytes of the room, widens each to an Int and multiplies them. A function of several instances,
such as a generic one, shows each instance's text.

A function the compiler inlined into its callers has no code of its own, and the bar says so. `hall` calls its `floor`
from one place, so the compiler inlines it into `main`:

```ck 04-the-ide/hall/Main.ck
mod Main

// A hall on a floor plan, in whole metres, each side at most 255.
record Hall { width: u8, depth: u8 }

// The floor a hall covers, in square metres. main calls it from one place, so the compiler inlines it there.
fn floor(hall: Hall) -> Int = hall.width::<Int> * hall.depth::<Int>

// returns: 10
fn main() -> Int = floor(Hall { width: 2, depth: 5 })
```

```output 04-the-ide/hall assembly Main.ck:7:4
ckc: error[E0981]: hall at Main.ck:7:4: the binary holds no code of its own for fn floor: the compiler inlined it into its callers, or no run reaches it
```

Its work is in `main`'s text instead: the same two reads of a byte and the multiplication, in `main`'s frame.

```output 04-the-ide/hall assembly Main.ck:10:4
	.type "ck_Main.main", @function
"ck_Main.main":
	push %rbx
	push %rbp
	push %r12
	push %r13
	sub $2, %rsp
".Lck_Main.main_entry":
".Lck_Main.main_block0":
	movb $2, 0(%rsp)
	movb $5, 1(%rsp)
	lea 0(%rsp), %rbp
	mov %rbp, %rbx
	jmp ".Lck_Main.main_block2"
".Lck_Main.main_block1":
	mov %r12, %rax
".Lck_Main.main_return1":
	add $2, %rsp
	pop %r13
	pop %r12
	pop %rbp
	pop %rbx
	ret
".Lck_Main.main_block2":
	movzbq 0(%rbx), %r13
	movzbq 1(%rbx), %rcx
	imul %rcx, %r13
	mov %r13, %r12
	jmp ".Lck_Main.main_block1"
	.size "ck_Main.main", .-"ck_Main.main"
```

On a record, or a place no function holds, the bar says the place names no function.

[Memory](14-memory.md) explains the layouts and [Proofs and bounds](15-proofs-and-bounds.md) the proofs.
