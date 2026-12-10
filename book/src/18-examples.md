# Examples

This chapter is a gallery of small programs to read, run and change. They come from two places in the repository:

- `tests/corpus/` holds the canonical programs: a prime sieve, a breadth-first search, a ledger, an order book, an
  autopilot, a perceptron, a shop in folders, a game server and a word count over files.
  They are the language's documentation, written to read as idiomatic CkLang.
- `tests/examples/` holds little apps written for this book: a thermostat, a sensor monitor, a calculator, a checksum
  and two actors trading.

The book shows each one from `listings/18-examples/`, which links to the program's folder, so the code you read here is
the code the book's build checks, tests and runs. A corpus program's tests say what it does, and this chapter shows
what its run prints. Each app's `Main.ck` pins what its run returns and prints.

To change one, copy its folder, edit it and run it:

```sh
cp -r tests/examples/thermostat my-thermostat
ckc check my-thermostat
ckc test my-thermostat
ckc run my-thermostat
```

Each section says what the program shows and what to try. When you try something, run `ckc check` first and read what
it says: a refusal names its rule by its code, and the appendix [Diagnostics](19-diagnostics.md) lists every code.

## A first effect: greeting

**What it shows:** an effect, `Console`, called from a module, and a test that reads the lines through the mock.

```ck 18-examples/greeting/Greeting.ck
mod Greeting

// "Hello, ", the name and "!", one line. A String holds 64 bytes, so a name too long to fit with them leaves the line
// "Hello!".
fn greet(name: String) effect Console -> Unit {
    let mut text: String = "Hello, ";
    mut text {
        match text.append(name) {
        | Unit => {
            match text.append([33]) {
            | Unit => {}
            | CollectionFull => text = "Hello!"
            }
        }
        | CollectionFull => text = "Hello!"
        }
    }
    Console::line(text)
}

fn farewell() effect Console -> Unit = Console::line("Goodbye.")

// A test's run calls the mock of StdioConsole for each line, which keeps it: one greeting is one line, the name in it.
test fn a_greeting_is_one_line_with_the_name() -> Unit {
    greet("Ada");
    Assert::that(StdioConsole::mock.lines == ["Hello, Ada!"])
}
```

A `String` is a list of bytes, 64 of them unless its type says otherwise. `text.append(name)` writes the bytes into
the free slots of `text`, or answers `CollectionFull` and writes nothing. `mut text { ... }` is a region: inside it,
and only there, `text = ...` assigns. `[33]` is the one byte of `!`.

```output 18-examples/greeting run
Hello, world!
Goodbye.
```

**Try:** greet another name in `Main.ck`, and change the test that reads the mock's lines to match. Greet a name of
60 letters and see which line comes out.

## Bounded loops: primes

**What it shows:** the sieve of Eratosthenes over a list of `Bool`, and `while` loops whose bounds are constants.

```ck 18-examples/primes/Primes.ckh
mod Primes

// The sieve covers the numbers below its size, 0 to 99.
const sieve: Int = 100;

// How many primes lie below the limit, by the sieve of Eratosthenes: every multiple of a prime, from its square on,
// is marked composite, and each unmarked number is the next prime. A limit past the sieve reads past its end.
fn primes_below(limit: Int) -> Int
```

```ck 18-examples/primes/Primes.ck
mod Primes

// The least prime: the sieve starts there, since no number below it is prime.
const smallest: Int = 2;

// Each number of the sieve takes a pass, and the multiples of a prime, 2 the least, take at most half the sieve.
const multiples: Int = sieve / 2;

// A filled slot is a number marked composite: the sieve covers the numbers 0 to 99.
type Sieve = List<Bool, size: sieve>

fn primes_below(limit: Int) -> Int {
    let mut composite: Sieve = [];
    let mut count: Int = 0;
    let mut n: Int = smallest;
    while<sieve> n < limit {
        match composite[n] {
        | Some(taken) => { }
        | None => {
            mut count with count + 1;
            let mut multiple: Int = n * n;
            while<multiples> multiple < limit {
                mut composite[multiple] with true;
                mut multiple with multiple + n;
            }
        }
        }
        mut n with n + 1;
    }
    count
}

// The sieve starts at 2, the least prime, so no number below 2 is counted.
test fn no_prime_lies_below_two() -> Unit = Assert::that(primes_below(2) == 0)

// Below 10 the primes are 2, 3, 5 and 7: 4, 6, 8 and 9 are multiples of 2 or 3.
test fn four_primes_lie_below_ten() -> Unit = Assert::that(primes_below(10) == 4)

// Below 30 the primes are 2, 3, 5, 7, 11, 13, 17, 19, 23 and 29: each number from 4 to 29 that is not one of them is a
// multiple of 2, 3 or 5, the primes whose square lies below 30.
test fn ten_primes_lie_below_thirty() -> Unit = Assert::that(primes_below(30) == 10)
```

A slot of a list is filled or empty, so reading one answers an `Option`: `Some(taken)` for a filled slot, `None` for
an empty one. The sieve never stores `false`: an empty slot is a number not yet marked. `while<sieve>` names the most
passes the loop may take: a `while` without its bound is refused, as the appendix [Diagnostics](19-diagnostics.md)
shows.

### What the compiler made of it

`ckc flow` lists every check the sieve could need, and what became of each:

```output 18-examples/primes flow
Primes::primes_below 16:5 the count of while<sieve> n < limit fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 99 by a loop moves the count of while<sieve> n < limit by 1 on each of at most 98 passes; the check of composite[n] at 17:15
Primes::primes_below 17:15 composite[n] inside 100  checked at run time
Primes::primes_below 20:28 count + 1 fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 99 by a loop moves count by 0 to 1 on each of at most 98 passes; the check of composite[n] at 17:15
Primes::primes_below 21:37 n * n fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 4 to 9801 by a loop moves n by 1 on each of at most 98 passes; the check of composite[n] at 17:15
Primes::primes_below 22:13 the count of while<multiples> multiple < limit fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 1 to 50 by a loop moves the count of while<multiples> multiple < limit by 1 on each of at most 50 passes; the test while<multiples> multiple < limit at 22:13
Primes::primes_below 23:21 composite[multiple] inside 100  checked at run time
Primes::primes_below 24:35 multiple + n fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 6 to 198 by a loop moves n by 1 on each of at most 98 passes; the check of composite[n] at 17:15; the check of composite[multiple] at 23:21
Primes::primes_below 28:20 n + 1 fits -9223372036854775808 to 9223372036854775807  proven: the value lies in 3 to 100 by a loop moves n by 1 on each of at most 98 passes; the check of composite[n] at 17:15
```

Every sum and product is proven: the loops' bounds hold `n` below 100, so `n * n` lies in 4 to 9801 and no overflow
check is left. The read and the write of `composite` stay checked at run time: `primes_below` takes any `limit`, and
nothing proves it is at most `sieve`.

`main` is the only caller of `primes_below` in the program `main` starts, and a test is no part of that program, so
`primes_below` is inlined into `main`. `ckc memory` shows its frame:

```output 18-examples/primes memory main
fn main   152 bytes, align 8

  @0        main_composite    Sieve as List<Bool, size: 100>    113
  @113      ·                 padding                             7
  @120      main_taken        Bool                                8
  @128      temporary         Option<Bool>                        2  from Primes.ck:17:15
  @130      ·                 padding                             6
  @136      temporary         Bool                                8  from Primes.ck:17:15
  @144      temporary         Int as i64                          8  from Primes.ck:17:9
  register  main_count        Int as i64                          0
  register  main_n            Int as i64                          0
  register  main_while.count  Int as i64                          0
  register  main_multiple     Int as i64                          0
  register  main_while.count  Int as i64                          0

calls     208 bytes

  fn main      208
```

The sieve sits on the stack as 13 bytes of occupancy bits, one per slot, then the 100 `Bool`s. `count`, `n`,
`multiple` and the two loops' pass counts live in registers and take no bytes of the frame. The three temporaries all
come from `match composite[n]` on line 17: the `Option<Bool>` the read `composite[n]` answers and the bit that read
tests, both named at the read, 17:15, and the tag the `match` at 17:9 reads of the `Option`.

`ckc assembly` shows the code:

```output 18-examples/primes assembly main
	.type "ck_Main.main", @function
"ck_Main.main":
	push %rbx
	push %rbp
	push %r12
	push %r13
	push %r14
	push %r15
	sub $152, %rsp
".Lck_Main.main_entry":
".Lck_Main.main_block0":
	jmp ".Lck_Main.main_block2"
".Lck_Main.main_block1":
	mov %r15, %rax
".Lck_Main.main_return1":
	add $152, %rsp
	pop %r15
	pop %r14
	pop %r13
	pop %r12
	pop %rbp
	pop %rbx
	ret
".Lck_Main.main_block2":
	lea 0(%rsp), %rdx
	movq $0, 0(%rdx)
	movl $0, 8(%rdx)
	movb $0, 12(%rdx)
	lea 13(%rsp), %rdi
	mov $12, %rcx
	xor %eax, %eax
	rep stosq
	stosl
	mov $0, %r12
	mov $2, %rbx
	mov $0, %r14
".Lck_Main.main_block3":
	cmp $100, %rbx
	jge ".Lck_Main.main_block6"
".Lck_Main.main_block5":
	add $1, %r14
	cmp $100, %rbx
	jae .Lck_raise_ReadOutsideBounds
	lea 0(%rsp), %rdx
	mov %rbx, %rcx
	shr $3, %rcx
	add %rcx, %rdx
	mov %rbx, %rcx
	and $7, %ecx
	movzbq 0(%rdx), %rax
	shr %cl, %rax
	and $1, %rax
	mov %rax, 136(%rsp)
	cmpq $0, 136(%rsp)
	jne ".Lck_Main.main_block7"
	jmp ".Lck_Main.main_block8"
".Lck_Main.main_block6":
	mov %r12, %r15
	jmp ".Lck_Main.main_block1"
".Lck_Main.main_block7":
	movb $0, 128(%rsp)
	lea 13(%rsp,%rbx,1), %rcx
	lea 129(%rsp), %rdx
	mov 0(%rcx), %al
	mov %al, 0(%rdx)
	jmp ".Lck_Main.main_block9"
".Lck_Main.main_block8":
	movb $1, 128(%rsp)
".Lck_Main.main_block9":
	movzbq 128(%rsp), %rax
	mov %rax, 144(%rsp)
	cmpq $0, 144(%rsp)
	jne ".Lck_Main.main_block11"
".Lck_Main.main_block10":
	movzbq 129(%rsp), %rax
	mov %rax, 120(%rsp)
	jmp ".Lck_Main.main_block12"
".Lck_Main.main_block11":
	add $1, %r12
	mov %rbx, %rbp
	imul %rbx, %rbp
	mov $0, %r13
	jmp ".Lck_Main.main_block13"
".Lck_Main.main_block12":
	add $1, %rbx
	jmp ".Lck_Main.main_block3"
".Lck_Main.main_block13":
	cmp $100, %rbp
	jge ".Lck_Main.main_block12"
".Lck_Main.main_block14":
	cmp $50, %r13
	jge .Lck_raise_IterationBoundExceeded
".Lck_Main.main_block15":
	add $1, %r13
	cmp $100, %rbp
	jae .Lck_raise_WriteOutsideBounds
	movb $1, 13(%rsp,%rbp,1)
	lea 0(%rsp), %rdx
	mov %rbp, %rcx
	shr $3, %rcx
	add %rcx, %rdx
	mov %rbp, %rcx
	and $7, %ecx
	mov $1, %eax
	shl %cl, %eax
	or %al, 0(%rdx)
	add %rbx, %rbp
	jmp ".Lck_Main.main_block13"
	.size "ck_Main.main", .-"ck_Main.main"
```

The checks `flow` reported are here and no others: `jae .Lck_raise_ReadOutsideBounds` before the read of
`composite[n]`, `jae .Lck_raise_WriteOutsideBounds` before the write, and `cmp $50, %r13` for the inner loop's bound
of `multiples` passes. A write sets the item's byte and its occupancy bit; a read tests the bit first.

**Try:** raise `sieve` to 1000 and pin the 168 primes below 1000 in `Main.ck`.

## Bounded recursion: fib

**What it shows:** `rec<N>`, the bound every recursive function names, and two ways to compute one number.

```ck 18-examples/fib/Fib.ck
mod Fib

fn rec<100> fib(n: Int) -> Int or IntegerBound {
    if n <= 1 {
        n
    } else {
        match fib(n - 1) {
        | bound: IntegerBound => bound
        | a: Int => {
            match fib(n - 2) {
            | bound: IntegerBound => bound
            | b: Int => Int::checked(a + b)
            }
        }
        }
    }
}

fn fib_linear(n: Int) -> Int or IntegerBound = fib_acc(n, 0, 1)

// a and b are neighbours in the sequence; each step moves both one place on.
fn rec<100> fib_acc(remaining: Int, a: Int, b: Int) -> Int or IntegerBound {
    if remaining <= 0 {
        a
    } else {
        match Int::checked(a + b) {
        | bound: IntegerBound => bound
        | next: Int => fib_acc(remaining - 1, b, next)
        }
    }
}

// The sequence from fib(0) runs 0, 1, 1, 2, 3, 5, 8, 13, 21, 34, 55: fib(10) is 55.
test fn fib_of_ten_is_fifty_five() -> Unit {
    match fib(10) {
    | n: Int => Assert::that(n == 55)
    | IntegerBound => Assert::that(false)
    }
}
```

`rec<100>` bounds the deepest chain of calls at 100, so the compiler computes the stack the program needs. `ckc binary`
prints it:

```output 18-examples/fib binary
stack     15351 B   ck_stack_bytes, absolute
```

Each sum is `Int::checked`: a number past the Int answers `Overflow`, a value each caller matches and hands on, so no
sum crashes and nothing warns. fib(92) is the last number the Int holds, and `fib_linear(92)` already answers
`Overflow`, as its last step sums fib(93).

**Try:** lower both bounds to `rec<20>` and compare what `ckc binary` prints.

## Strings: strings

**What it shows:** a string as a list of bytes, split into words, reversed and joined with `++`.

```ck 18-examples/strings/Strings.ckh
mod Strings

// The words of the text, split on a space, each in its own entry, in the order they stand. Runs of spaces and spaces at
// either end make no empty word. A text of 64 bytes holds at most 32 words, so the 32 entries always suffice.
fn words(text: String) -> List<String, 32>

// The filled bytes of the text in the opposite order.
fn reverse(text: String) -> String

// How many bytes of the text are equal to the target.
fn count(text: String, target: byte) -> Int

// The first, a space and the second, as a new string that holds the slots of all three.
fn sentence(first: String<size: 8>, second: String<size: 8>) -> String<17>

// The text with the extra bytes appended into its free slots. When they do not all fit, nothing is written and the text
// comes back as it was.
fn extend(text: String<size: 8>, extra: String<size: 8>) -> String<8>
```

`String<8>` is a string of 8 bytes. `++` joins two lists slot by slot into a list of both sizes, so `String<8> ++
String<1> ++ String<8>` is a `String<17>`, and the result's type says so. The module's `Strings.ck` holds the bodies
and seven tests; read them to see how each function treats holes and full strings.

```output 18-examples/strings run
the
quick
brown
fox
desserts
hello world
abcdefgh
abcdef
```

**Try:** add a function that counts the words of a text, with a test beside it.

## Sorting and searching: sort_search

**What it shows:** a newtype with a trait of its own, a comprehension that filters a list, and a binary search whose
loop bound follows from the list's size.

```ck 18-examples/sort_search/Sorting.ckh
mod Sorting

// A list holds twelve numbers.
const slots: Int = 12;

// A list of up to slots numbers.
newtype Numbers = List<Int, size: slots>

// What a list of numbers can do: put itself in order and find a number in it.
trait Sortable<T> {
    // The list in ascending order, built by insertion: each element goes before the first one above it in the sorted
    // elements before it. Equal elements keep their order.
    fn sort(xs: T) -> T

    // The slot of the target in a sorted list that fills its slots from the first, or None when it is not there. Each
    // pass halves the slots that may hold it, and twelve slots take at most four passes.
    fn search(sorted: T, target: Int) -> Option<Int>
}
```

A `newtype` is a new type over the same bytes, so a `Numbers` is no plain list: it takes the trait's methods, called as
`numbers.sort().search(wanted)`. `Numbers` derives nothing, so it inherits none of the list's impls;
[Values and types](05-values-and-types.md) teaches `derive`. `Sorting.ck` reads the list through `xs::<Slots>`, which
converts a `Numbers` to the list it holds. `[for y in sorted::<Slots> if y <= x => y]` builds the list of the elements
at or below `x`. `Sorting.ck` also indexes `sorted::<Slots>` and asks it for `pos`.

**Try:** search for a number that is not in the list, and pin the `-1` main answers then.

## A graph search: bfs

**What it shows:** a breadth-first search over a fixed maze, with a queue and a visited set that never grow, and a
search that is a pure function: it takes no effect.

```ck 18-examples/bfs/Bfs.ckh
mod Bfs

// The maze is side cells wide and side high.
const side: Int = 5;
const cells: Int = side * side;

// The maze, row by row: a dot is an open cell and a hash is a wall. The rows are "...#.", "##.#.", ".....", "#####"
// and ".....", so the last row can only be reached from itself.
const maze: String = "...#.##.#.......#####.....";

// Where a cell lies: the column x and the row y, both counted from 0.
record Cell { x: Int, y: Int }

// The fewest steps from one cell to another, or None when no path joins them. A step moves to an open cell above,
// below, left or right. A cell that is a wall or lies outside the maze is joined to no cell.
fn shortest(from: Cell, to: Cell) -> Option<Int>
```

`Bfs.ckh` is the surface. The maze is data of the program: `maze` holds the 25 cells of a 5 by 5 grid, row by row, a dot
for an open cell and a hash for a wall. `shortest` takes two `Cell`s and answers the fewest steps between them as an
`Option<Int>`: `None` says no path joins them. Its row names no effect.

```ck 18-examples/bfs/Bfs.ck
mod Bfs

// A cell in the queue, with the steps it took to reach it.
record Step { cell: Cell, steps: Int }

// The four moves, as the change of column and the change of row: up, down, left, right.
const moves: Int = 4;
const across: List<Int, size: moves> = [0, 0, -1, 1];
const down: List<Int, size: moves> = [-1, 1, 0, 0];

// The byte of an open cell.
const open: byte = 46;

type Seen = List<Bool, size: cells>
type Frontier = Ring<Step, size: cells>

// The change one move makes: the move's slot of the list, or 0 when the slot is empty.
fn shift(changes: List<Int, size: moves>, move: Int) -> Int {
    match changes[move] {
    | Some(change) => change
    | None => 0
    }
}

// The place of a cell in the maze and in the seen list, or None when the cell lies outside the maze.
fn slot(cell: Cell) -> Option<Int> {
    let x: Int = cell.x;
    let y: Int = cell.y;
    if (x >= 0 && x < side) && (y >= 0 && y < side) {
        Some(y * side + x)
    } else {
        None
    }
}

fn is_open(cell: Cell) -> Bool {
    match slot(cell) {
    | Some(at) => {
        match maze[at] {
        | Some(b) => b == open
        | None => false
        }
    }
    | None => false
    }
}

fn is_seen(seen: Seen, cell: Cell) -> Bool {
    match slot(cell) {
    | Some(at) => {
        match seen[at] {
        | Some(done) => done
        | None => false
        }
    }
    | None => false
    }
}

// Marks the cell seen and queues it. Each cell is queued once, so the queue, which has a slot for every cell, is
// never full.
fn enter(mut queue: Frontier, mut seen: Seen, cell: Cell, steps: Int) -> Unit {
    match slot(cell) {
    | Some(at) => mut seen[at] with true
    | None => {}
    }
    match queue.write(Step { cell: cell, steps: steps }) {
    | Unit => {}
    | RingFull => {}
    }
}

fn shortest(from: Cell, to: Cell) -> Option<Int> {
    let mut found: Option<Int> = None;
    let mut searching: Bool = is_open(from) && is_open(to);
    let mut queue: Frontier = Ring { slots: [], write: 0, read: 0 };
    let mut seen: Seen = [];
    if searching {
        enter(queue, seen, from, 0);
    }
    // Each pass takes one cell off the queue, and no cell is queued twice, so cells passes empty it.
    while<cells> searching {
        match queue.read() {
        | None => { mut searching with false; }
        | Some(step) => {
            if step.cell.x == to.x && step.cell.y == to.y {
                mut found with Some(step.steps);
                mut searching with false;
            } else {
                // A coordinate or a step count at the edge of an Int stays there. The edge lies outside the maze, so a
                // cell clamped to it is no open cell, and no path of a 25-cell maze is that long.
                for move in moves {
                    let column: Int = Int::clamp(step.cell.x + shift(across, move));
                    let row: Int = Int::clamp(step.cell.y + shift(down, move));
                    let next: Cell = Cell { x: column, y: row };
                    if is_open(next) && !is_seen(seen, next) {
                        enter(queue, seen, next, Int::clamp(step.steps + 1));
                    }
                }
            }
        }
        }
    }
    found
}

// The cell at column x of row y.
fn cell_at(x: Int, y: Int) -> Cell = Cell { x: x, y: y }

// From (0, 0) the path runs right to (2, 0), down to (2, 2), right to (4, 2) and up to (4, 0): 2 + 2 + 2 + 2 steps.
test fn a_reachable_goal_is_the_fewest_steps_away() -> Unit {
    match shortest(cell_at(0, 0), cell_at(4, 0)) {
    | Some(steps) => Assert::that(steps == 8)
    | None => Assert::that(false)
    }
    match shortest(cell_at(0, 0), cell_at(2, 2)) {
    | Some(steps) => Assert::that(steps == 4)
    | None => Assert::that(false)
    }
}

// The row of walls splits the maze: the bottom row is open, and no path leads into it or out of it.
test fn a_goal_walled_off_has_no_path() -> Unit {
    match shortest(cell_at(0, 0), cell_at(0, 4)) {
    | Some(steps) => Assert::that(false)
    | None => {}
    }
    match shortest(cell_at(0, 4), cell_at(4, 0)) {
    | Some(steps) => Assert::that(false)
    | None => {}
    }
}

test fn a_start_equal_to_the_goal_is_0_steps_away() -> Unit {
    match shortest(cell_at(2, 1), cell_at(2, 1)) {
    | Some(steps) => Assert::that(steps == 0)
    | None => Assert::that(false)
    }
}

// The cell (3, 0) is a wall, and (0, 5) and (-1, 0) lie outside the maze.
test fn a_wall_or_a_cell_outside_the_maze_joins_no_cell() -> Unit {
    match shortest(cell_at(3, 0), cell_at(4, 0)) {
    | Some(steps) => Assert::that(false)
    | None => {}
    }
    match shortest(cell_at(0, 0), cell_at(0, 5)) {
    | Some(steps) => Assert::that(false)
    | None => {}
    }
    match shortest(cell_at(-1, 0), cell_at(4, 0)) {
    | Some(steps) => Assert::that(false)
    | None => {}
    }
}
```

**How the queue and the visited set stay bounded.** A breadth-first search takes the cells in the order it met them: it
queues the start, and each cell it takes off the queue queues the open neighbours it has not seen. `Frontier` is a
`Ring` of `cells` slots, the stdlib's queue from [The standard library](20-standard-library.md): a fixed list read in
the order it was written, whose two heads go round. `seen` is a `List<Bool, size: cells>`, a slot for each cell, and
`enter` fills a cell's slot before it queues the cell. A cell is queued only when its slot is not yet filled, so each of
the 25 cells enters the queue at most once, and a ring with a slot for each of them is never full. That is why `enter`'s
`RingFull` arm is empty. Both are locals of `shortest`, built from `[]` and `Ring { slots: [], write: 0, read: 0 }`:
nothing is allocated, and the search ends with the function.

**Why the loop is bounded.** `while<cells>` says the loop takes at most 25 passes. Each pass takes one cell off the
queue, and no cell is queued twice, so 25 passes empty it. The search stops earlier, when the cell it takes is the goal
or when `queue.read()` answers `None`, the queue empty with the goal not found. Every cell queued is one step further
than the cell that queued it: breadth-first order takes all the cells at `n` steps before any at `n + 1`, so the first
time the goal comes off the queue, its `steps` is the fewest.

**Why the arithmetic is clean.** `slot` tests that both coordinates lie inside the maze before it computes
`y * side + x`, so the proofs know the answer fits, and a cell outside the maze, such as column -1, has no slot: it is
no open cell and no seen cell. The two sums that move a cell, `step.cell.x + shift(across, move)` and its twin for the
row, and `step.steps + 1` may not fit as far as the proofs know, so each says what it means: `Int::clamp` stops at the
edge of an `Int`. The edge lies outside the maze, so a clamped cell is no open cell, and no path of 25 cells is
`Int`-long. The reads `maze[at]` and `seen[at]` answer an `Option`, so no index can raise.

**Why the search needs no effect.** It reads the maze, a constant, and the two cells it is given, and answers a value.
It never writes, reads a clock or asks the world anything, so it is a pure function of its arguments, and a call with
the same cells always answers the same. Only `main` has an effect row, `Console`, for the line it prints.

```ck 18-examples/bfs/Main.ck
mod Main

// The top left cell, and the cell at the top of the right column.
const start: Bfs::Cell = Cell { x: 0, y: 0 };
const goal: Bfs::Cell = Cell { x: 4, y: 0 };

// What main answers when no path joins the cells.
const no_path: Int = -1;

// From (0, 0) the path runs right to (2, 0), down to (2, 2), right to (4, 2) and up to the goal (4, 0): 2 + 2 + 2 + 2
// = 8 steps. main prints 8 and answers it.
fn main() effect Console -> Int {
    match Bfs::shortest(start, goal) {
    | Some(steps) => {
        Console::line(steps.show());
        steps
    }
    | None => {
        Console::line("no path");
        no_path
    }
    }
}
```

From the start `(0, 0)` the path runs right to `(2, 0)`, down the open column to `(2, 2)`, right to `(4, 2)` and up the
right column to the goal `(4, 0)`: 2 + 2 + 2 + 2 = 8 steps. The wall at `(3, 0)` forbids the short way across the top
row. `main` matches the answer: it prints the steps and answers them, or prints "no path" and answers `no_path`, -1.

```output 18-examples/bfs run
8
```

The tests live in `Bfs.ck`, beside the function they test, and match the `Option` each search answers. They cover the
three ends of a search. `a_reachable_goal_is_the_fewest_steps_away` checks the 8 and a nearer cell, 4 steps away.
`a_goal_walled_off_has_no_path` aims at the bottom row, which the row of hashes cuts off: the search queues every cell
it can reach, takes the last, finds the queue empty and answers `None`. `a_start_equal_to_the_goal_is_0_steps_away`
finds the goal at the first cell it takes: 0 steps. The fourth test gives a wall and cells outside the maze, which
`shortest` answers with `None` before it queues anything.

**Try:** open the wall at `(3, 0)` by changing the fourth byte of `maze` to a dot, and see the answer drop to 4. Put the
wall back and fill `(2, 2)` with one instead, and see the goal come back unreachable. Change `side` to 6 and `maze` to
36 cells, and the lists and the ring grow with `cells`. Add the four diagonals to `across` and `down`, with `moves` at
8.

## A todo list: todo

**What it shows:** strings of a fixed size inside records, and a functional error from a full list, `T or
CollectionFull`.

```ck 18-examples/todo/Todo.ckh
mod Todo

// The list holds at most eight tasks, and a title at most sixteen bytes.
const capacity: Int = 8;
const title_size: Int = 16;

// What a task is called.
type Title = String<size: title_size>

// What to add: the id and the title of a task, which starts open.
record Entry { id: Int, title: Title }

// One thing to do. A task starts open and `complete` marks it done.
record Task { id: Int, title: Title, done: Bool }

// A list of up to capacity tasks.
newtype Tasks = List<Task, size: capacity>

// What a list of tasks can do: take a task, finish one and count the open ones.
trait Checklist<T> {
    // The list with one more open task in its first empty slot, or, when all eight slots hold a task, `CollectionFull`
    // and no list: the caller keeps the list it has.
    fn add(tasks: T, entry: Entry) -> T or CollectionFull

    // The list with the task of that id done. An id no task has leaves the list as it was.
    fn complete(tasks: T, id: Int) -> T

    // How many tasks are still open.
    fn open_count(tasks: T) -> Int
}
```

```ck 18-examples/todo/Main.ck
mod Main

// The four tasks to add, and the ids of the two to complete.
const plan: List<Todo::Entry, 4> = [
    Entry { id: 1, title: "write report" },
    Entry { id: 2, title: "water plants" },
    Entry { id: 3, title: "call the bank" },
    Entry { id: 4, title: "book flights" }
];

const finished: List<Int, 2> = [2, 4];

// Four tasks are added and two completed, so two stay open.
fn main() -> Int {
    let mut tasks: Todo::Tasks = []::<Todo::Tasks>;
    for entry in plan {
        match tasks.add(entry) {
        | added: Todo::Tasks => mut tasks with added
        | CollectionFull => {}
        }
    }
    for id in finished {
        mut tasks with tasks.complete(id);
    }
    tasks.open_count()
}
```

**Try:** lower `capacity` to 3. The fourth `add` answers `CollectionFull`, and `main` answers another count.

## A ledger: ledger

**What it shows:** the program of the chapter [Writing an application](17-writing-an-application.md), written another
way: the accounts are a newtype, their operations a trait, and the outcome of a transfer a `data` type of four
variants instead of a union.

```ck 18-examples/ledger/Ledger.ckh
mod Ledger

// The ledger holds at most four accounts.
const holders: Int = 4;

// An account and what it holds. A balance is never below 0, and holds at most 4294967295.
record Account { id: Int, balance: u32 }

// An amount to move from one account to another.
record Transfer { from: Int, to: Int, amount: u32 }

// The accounts of a ledger, up to holders of them.
newtype Accounts = List<Account, size: holders>

// What a transfer came to: it Moved its money, and the accounts are those after; it was Overdrawn, the paying account
// short by that much, and nothing moved; it found the receiving account Full, as the amount would take its balance
// past what a balance holds, and nothing moved; or it was Malformed, because an account is unknown, the two accounts
// are one or the amount is 0, and nothing moved.
data Outcome {
  | Moved { accounts: Accounts }
  | Overdrawn { short: Int }
  | Full
  | Malformed
}

// What a set of accounts can do: take a transfer and add up what it holds.
trait Banking<T> {
    // Applies the transfer.
    fn apply(accounts: T, transfer: Transfer) -> Outcome

    // The sum of every balance. A transfer takes from one account what it gives to another, so it never changes the
    // total.
    fn total(accounts: T) -> Int
}
```

A balance is a u32, so four of them always sum inside the Int. `Ledger.ck` spells both edges of a transfer with
`u32::checked`: the payer's balance less the amount below 0 is `Overdrawn`, and the payee's plus the amount past the u32
is `Full`.

**Try:** compare the two designs. A union lets each error be a record of its own that other functions can answer too;
a `data` type keeps the outcomes of one operation together under one name.

## An order book: order_book

**What it shows:** a limit order book that matches buyers and sellers by price and then by arrival, with each side a
bounded list of resting orders.

```ck 18-examples/order_book/OrderBook.ckh
mod OrderBook

// Each side of the book rests at most depth orders.
const depth: Int = 8;

// Which way an incoming order trades: a buyer meets the asks and a seller the bids.
data Side {
  | Buy
  | Sell
}

// A limit order: the most a buyer pays or the least a seller takes per unit, and how many units, a u32, never below 0.
// Ids grow with arrival.
record Order { id: Int, price: Int, qty: u32 }

// The resting orders of one side.
type Orders = List<Order, size: depth>

// The resting orders of each side and the volume traded so far, which stops at the Int's largest.
record Book { bids: Orders, asks: Orders, filled: Int }

// A book with nothing in it.
fn empty() -> Book

// What a book can do: take an order.
trait Trading<T> {
    // A buyer meets the lowest asks at or under its price and a seller the highest bids at or over its price, the
    // earliest of equal prices first, each trade at the resting order's price. What it does not trade rests on its own
    // side, a buyer's as a bid and a seller's as an ask. When its own side has no free slot, what it does not trade
    // finds none to rest in: it answers `CollectionFull` and no book, and the caller keeps the book it has.
    fn submit(book: T, side: Side, order: Order) -> T or CollectionFull
}
```

The whole book is two lists of 8 orders and a count: its size is fixed, and submitting an order never allocates. In
`OrderBook.ck`, `fill` trades with one resting order a pass, in a `while<passes>` loop whose bound is `depth + 1`.

**Try:** submit a ninth sell order at a price no buyer meets, and see the book refuse it whole.

## A control loop: autopilot

**What it shows:** `f64` arithmetic in a PID controller that holds a craft at a target height.

```ck 18-examples/autopilot/Autopilot.ck
mod Autopilot

// The seconds one step of flight takes.
const interval: f64 = 0.1;

// How much of the climb rate the drag takes away each second.
const drag: f64 = 0.5;

// The steps of one flight: 300 of them take 30 seconds.
const steps: Int = 300;

// A size in metres is counted in thousandths.
const thousandths: f64 = 1000.0;

// The reading of a size the Int does not hold: its largest.
const largest: Int = 9223372036854775807;

impl Flying<Craft> {
    fn step(craft: Craft, gains: Gains, target: f64) -> Craft {
        let error: f64 = target - craft.height;
        let integral: f64 = craft.integral + error * interval;
        let slope: f64 = (error - craft.error) / interval;
        let thrust: f64 = gains.kp * error + gains.ki * integral + gains.kd * slope;
        let velocity: f64 = craft.velocity + (thrust - drag * craft.velocity) * interval;
        Craft { height: craft.height + velocity * interval, velocity: velocity, integral: integral, error: error }
    }
}

fn fly(gains: Gains, target: f64) -> f64 {
    let mut craft: Craft = Craft { height: 0.0, velocity: 0.0, integral: 0.0, error: target };
    for tick in steps {
        mut craft with craft.step(gains, target);
    }
    target - craft.height
}

fn rounded_thousandths(error: f64) -> Int {
    let size: f64 = if error < 0.0 { -error } else { error };
    let scaled: f64 = size * thousandths;
    if scaled >= 0.0 && scaled < 9223372036854775808.0 { scaled.round() } else { largest }
}

// From rest on the ground, 100 metres under its target, a controller that only pushes against the error thrusts 100:
// the craft climbs at 10 metres a second and rises 1 metre in the step, 1000 thousandths.
test fn one_step_pushes_against_the_error() -> Unit {
    let ground: Craft = Craft { height: 0.0, velocity: 0.0, integral: 0.0, error: 100.0 };
    let pushing: Gains = Gains { kp: 1.0, ki: 0.0, kd: 0.0 };
    Assert::that(rounded_thousandths(ground.step(pushing, 100.0).height) == 1000)
}

// An error of 0.0383 metres under or over the target is 38.3 thousandths, which round to 38.
test fn an_error_rounds_to_whole_thousandths_either_side() -> Unit {
    Assert::that(rounded_thousandths(0.0383) == 38);
    Assert::that(rounded_thousandths(-0.0383) == 38)
}
```

`for tick in steps` loops `steps` times. A float becomes an `Int` through a named rounding, here `round`, which says
how the fraction is lost. The test before it keeps every float it rounds from 0 up to below 2^63, inside the Int, so
the compiler proves the rounding; a size past that, or no number, reads as the Int's largest.

**Try:** change the gains in `Main.ck` and watch the error grow or shrink. A pure P controller, `ki: 0.0, kd: 0.0`, is
a good start.

## A grid: life

**What it shows:** Conway's Game of Life on an 8 by 8 grid stored as one list, with nested `for` loops over the rows
and the columns.

```ck 18-examples/life/Life.ckh
mod Life

// The grid is side cells wide and side high, row by row, and the world ends at its edge: past it every cell is dead.
const side: Int = 8;
const cells: Int = side * side;

// The cells of the world, row by row. A filled slot is a live cell.
newtype Grid = List<Bool, size: cells>

// Where a cell lies: the column x and the row y, both counted from 0.
record Cell { x: Int, y: Int }

// What a grid can do: take a live cell, grow a generation and count what lives.
trait Evolve<T> {
    // The grid with a live cell at the cell's column and row. A cell past the grid raises.
    fn place(grid: T, cell: Cell) -> T

    // The next generation: a live cell with two or three live neighbours lives on, a dead cell with exactly three
    // comes alive, and every other cell is dead.
    fn next(grid: T) -> T

    // How many cells are alive.
    fn live_count(grid: T) -> Int
}
```

A constant may be computed from another, as `cells` from `side`, and a list's capacity may name it.

**Try:** place a glider instead of the R-pentomino in `Main.ck`, and count its cells after four generations.

## Integer machine learning: perceptron

**What it shows:** a perceptron trained with integer weights, a training loop bounded by its epochs.

```ck 18-examples/perceptron/Perceptron.ckh
mod Perceptron

// Training reads at most eight samples.
const batch: Int = 8;

// A point on the plane, each coordinate from -128 to 127, and the side of the line it belongs to, 1 or -1.
record Sample { x1: i8, x2: i8, label: i8 }

// A line: a point is on side 1 when w1 * x1 + w2 * x2 + bias is 0 or more, and on side -1 otherwise. Training nudges
// each weight at most 160 times, by a label times a coordinate, at most 128 * 128 = 16384, so each fits an i32.
record Model { w1: i32, w2: i32, bias: i32 }

// The samples training reads, up to batch of them.
type Samples = List<Sample, size: batch>

// What a line can do: put a sample on a side and count the samples it puts right.
trait Classifier<T> {
    // The side the model puts the sample on.
    fn predict(model: T, sample: Sample) -> Int

    // How many samples the model puts on their own side.
    fn correct(model: T, samples: Samples) -> Int
}

// The model the perceptron rule trains from zero weights: each wrong sample adds its label times its point to the
// weights and its label to the bias. Samples no line parts never settle, and training raises after 20 epochs.
fn train(samples: Samples) -> Model
```

Integer weights make every step of training exact, and their types bound them: from i8 points, 160 nudges keep each
weight inside an i32, so the proofs see that every product and sum of `predict` fits.

**Try:** move one sample across the line in `Main.ck`, so no line parts them, and read what the header says happens.

## Floating point: orbit

**What it shows:** a formula in `f64`, the period of a circular orbit, and a square root.

```ck 18-examples/orbit/Orbit.ck
mod Orbit

// 2 pi.
const tau: f64 = 6.283185307179586;

// Earth's standard gravitational parameter mu, in m^3 / s^2.
const mu: f64 = 398600441800000.0;

fn period(radius: f64) -> f64 = tau * (radius * radius * radius / mu).sqrt()

fn whole_seconds(seconds: f64) -> Int or Uncounted {
    if seconds >= 0.0 && seconds < 9223372036854775808.0 {
        seconds.truncate()
    } else {
        Uncounted { seconds: seconds }
    }
}

// At 6771 km from the centre of the Earth, radius cubed over mu is about 778768 s^2, its root about 882.5 s, and 2 pi
// times that about 5544.8 s: 5544 whole seconds.
test fn the_space_station_orbits_in_5544_whole_seconds() -> Unit {
    match whole_seconds(period(6771000.0)) {
    | seconds: Int => Assert::that(seconds == 5544)
    | Uncounted => Assert::that(false)
    }
}

// A negative period has no whole seconds an orbit takes.
test fn a_negative_period_is_uncounted() -> Unit {
    match whole_seconds(-1.0) {
    | seconds: Int => Assert::that(false)
    | Uncounted => {}
    }
}
```

```ck 18-examples/orbit/Main.ck
mod Main

// The space station's distance from the centre of the Earth, in metres.
const station: f64 = 6771000.0;

// The space station's orbit takes 5544 whole seconds, about 92 minutes. A period no Int counts has no whole seconds to
// return, and main returns 0.
fn main() -> Int {
    match Orbit::whole_seconds(Orbit::period(station)) {
    | seconds: Int => seconds
    | Uncounted => 0
    }
}
```

`whole_seconds` tests the period before it truncates it, so every period it truncates fits the Int and the compiler
proves it. A period past the Int, or no number, answers `Uncounted`, a record of `Orbit.ckh` that holds the period, and
`main` matches it.

**Try:** compute the period of a geostationary orbit, at 42164000 metres. It is close to one sidereal day, 86164
seconds.

## Folders: shop

**What it shows:** modules in folders. The folder `Shop` holds `Tax` and the folder `Cart`, which holds `Cart` and
`Line`, so their paths are `Shop::Tax`, `Shop::Cart::Cart` and `Shop::Cart::Line`. A module calls a neighbour in its own
folder by its name alone, and any other module through its full path.

```ck 18-examples/shop/Shop/Cart/Cart.ckh
mod Cart

// A cart holds at most four lines.
const capacity: Int = 4;

// What the lines of a cart cost together, with the tax added.
fn checkout(lines: List<Item, size: capacity>) -> Int
```

```ck 18-examples/shop/Shop/Cart/Cart.ck
mod Cart

// Line is the neighbour Shop::Cart::Line in this folder, and the tax stands one folder up, so its path names it in full.
fn checkout(lines: List<Item, size: capacity>) -> Int {
    let mut sum: Int = 0;
    for line in lines {
        mut sum with sum + Line::cost(line);
    }
    Shop::Tax::added(sum)
}

test fn an_empty_cart_costs_nothing() -> Unit {
    Assert::that(checkout([]) == 0)
}

// Two units of 150 cents cost 300, and the tax adds a tenth, 30.
test fn a_cart_costs_its_lines_with_the_tax_added() -> Unit {
    Assert::that(checkout([Item { units: 2, cents: 150 }]) == 330)
}
```

```ck 18-examples/shop/Main.ck
mod Main

// A cart of three lines: 2 of 150 cents, 1 of 400 and 3 of 50, 850 cents before tax. The tax adds a tenth, 85, so the
// cart comes to 935.
fn main() -> Int {
    let cart: List<Item, Shop::Cart::capacity> = [
        Item { units: 2, cents: 150 },
        Item { units: 1, cents: 400 },
        Item { units: 3, cents: 50 }
    ];
    Shop::Cart::checkout(cart)
}
```

`Main` writes `Shop::Cart::capacity`, a constant, through its full path, and `Item`, a type, bare: a type is one name
for the whole program.

**Try:** raise the tax's `percent` to 20 in `Shop/Tax.ckh`, and pin the 1020 the cart then comes to.

## A game server: game_server

**What it shows:** two actors on a clock. The Metronome reads the `Clock` effect, sleeps until each tick's deadline and
sends the tick to the World, which steps the players through a trait its newtype implements and writes the checksum of
their state with `show()`.

```ck 18-examples/game_server/Game.ckh
mod Game

// A game seats at most four players.
const seats: Int = 4;

// One player on the grid: where it stands, the step it takes on each tick and its health, 0 when it is out.
record Player { id: Int, x: Int, y: Int, dx: Int, dy: Int, health: Int }

// The players of a game, up to seats of them.
newtype Players = List<Player, size: seats>

// What a game of players can do: run a tick and tell its state from another's.
trait Simulation<T> {
    // Each live player takes its step, then every live player standing on a square with other live players loses 25
    // health for each of them, down to 0. A player out of the game stays where it fell. A step past the Int stops at
    // its edge.
    fn tick(players: T) -> T

    // A number that tells two states apart: it folds each player's health, position and place in the list into one
    // Int.
    fn checksum(players: T) -> Int
}
```

```ck 18-examples/game_server/Main.ck
mod Main

const full_health: Int = 100;

// The time between two ticks of the game: 30 ms, in nanoseconds.
const period: Int = 30_000_000;

// The ticks the game runs before the server stops.
const ticks: Int = 5;

// Players 0, 1 and 2 meet on the square (2, 0) at the second tick, and each takes 25 damage from each of the other two.
// Player 3 walks the diagonal alone. The state after 5 ticks has the checksum 2575581.
const opening: Game::Players = [
    Player { id: 0, x: 0, y: 0, dx: 1, dy: 0, health: full_health },
    Player { id: 1, x: 4, y: 0, dx: -1, dy: 0, health: full_health },
    Player { id: 2, x: 2, y: 2, dx: 0, dy: -1, health: full_health },
    Player { id: 3, x: 9, y: 9, dx: -1, dy: -1, health: full_health }
]::<Game::Players>;

// A tick of the game, the n-th since the server started.
record Tick { n: Int }

// The Metronome keeps the server's time. Its start reads the clock as its deadline and sends it the first Tick. Each
// Tick it sleeps until the deadline one period on, sends the Tick to the World and the next Tick to itself. A deadline
// already past returns at once, so a late server catches up and tick n stays n periods after the start. Its mailbox
// holds 2 slots, since the call that sends the next Tick still holds the slot of its own.
actor Metronome {
    let mut deadline: Int = 0;

    fn start() effect Supervisor, Clock -> Unit {
        mut deadline with Clock::now();
        Supervisor::send<Metronome>(Tick { n: 1 });
    }

    fn receive<Tick, 2>(tick: Tick) effect Supervisor, Clock -> Unit {
        mut deadline with Int::clamp(deadline + period);
        Clock::sleepUntil(deadline);
        Supervisor::send<World>(tick);
        Supervisor::send<Metronome>(Tick { n: Int::wrap(tick.n + 1) });
    }
}

// The World holds the players and steps them one tick per Tick, which it runs in the round the Metronome sends it. On
// the last tick it writes the checksum of their state and stops the Metronome and itself.
actor World {
    let mut players: Game::Players = opening;

    fn receive<Tick, 1>(tick: Tick) effect Supervisor, Console -> Unit {
        mut players with players.tick();
        if tick.n == ticks {
            Console::line(players.checksum().show());
            Supervisor::stop<Metronome>();
            Supervisor::stop<World>();
        } else {
        }
    }
}

// main starts the Supervisor, which starts the Metronome and serves it and the World until both stop. The World steps
// the players on ticks 1 to 5, the same 5 ticks as the simulation's own loop would run, and writes the checksum of the
// state after them, 2575581, in its decimal digits and a line break. Once both actors stop, start returns and main
// returns 0.
fn main() effect Supervisor -> Int {
    Supervisor::start();
    0
}

// The simulation's own loop over the same 5 ticks steps the opening players to the state whose checksum the World
// writes, 2575581.
test fn five_ticks_step_the_players_to_checksum_2575581() -> Unit {
    let mut players: Game::Players = opening;
    for _ in ticks {
        mut players with players.tick();
    }
    Assert::that(players.checksum() == 2575581)
}
```

```ck 18-examples/game_server/config.dev.ck
config {
  effects: [ ],
  actors: [ Metronome, World ]
}
```

```output 18-examples/game_server run
2575581
```

### What the compiler made of it

A `Player` is six `Int`s, 48 bytes:

```output 18-examples/game_server memory Player
Player    48 bytes, align 8

  @0   id      Int as i64    8
  @8   x       Int as i64    8
  @16  y       Int as i64    8
  @24  dx      Int as i64    8
  @32  dy      Int as i64    8
  @40  health  Int as i64    8
```

An actor is laid out like a record. `ckc memory` shows the World: its state, the flags the Supervisor keeps on it, and
one mailbox per message it receives, with the one slot its `receive<Tick, 1>` asks for:

```output 18-examples/game_server memory World
World     280 bytes, align 8

  @0    players        Game::Players                                 200
  @0      bits         occupancy                                       1
  @1      ·            padding                                         7
  @8      items        Player x 4                                    192
  @200  actor.stopped  Bool                                            1
  @201  actor.crashed  Bool                                            1
  @202  ·              padding                                         6
  @208  actor.mail0    OrderedMailbox<Tick, Unit, Unit, slots: 1>     72
  @208    calls        List<Call<Tick, Unit, Unit>, size: 1>          40
  @208      bits       occupancy                                       1
  @209      ·          padding                                         7
  @216      items      Call<Tick, Unit, Unit> x 1                     32
  @248    order        Ring<Int as i64, size: 1>                      32
  @248      slots      List<i64, size: 1>                             16
  @248        bits     occupancy                                       1
  @249        ·        padding                                         7
  @256        items    i64 x 1                                         8
  @264      write      Int as i64                                      8
  @272      read       Int as i64                                      8
```

The four players take 200 bytes in place, with no pointer to a heap.

**Try:** set `hit_damage` to 0 in `Game.ck`, so the three players that meet pass through each other, and pin the
checksum the World then writes.

## Files: wc

**What it shows:** the effect `File` and its provider `LinuxDisk`, a function that reads a file whole into a fixed
list, and tests that seed the mock disk instead of touching a real one.

```ck 18-examples/wc/Wc.ckh
mod Wc

// The most bytes of a file that `count` reads.
const capacity: Int = 64;

// What a text holds: its line breaks, its words and its bytes.
record Counts { lines: Int, words: Int, bytes: Int }

// The line breaks, the words and the bytes of the filled slots of `text`. A line break is the byte 10, and a word is a
// run of bytes that are none of a space, a tab or a line break.
fn tally(text: List<byte, size: n>) -> Counts

// The counts of the file at `path`, read whole into `capacity` slots. A missing file answers `NotFound`, a refused one
// `NoAccess`, and a file of more than `capacity` bytes `FileTooLarge`.
fn count(path: String) effect File -> Counts or NotFound or NoAccess or FileTooLarge
```

`Wc.ckh` is the module's surface: `tally` counts a text, and `count` counts a file. `tally` takes `List<byte, size: n>`,
so it counts a `String` and a list of any other size alike, and it names no effect: it is a pure function of its
bytes. `count` is the only function of `Wc` that touches the disk, and its row says so: `effect File`. Its answer is
`Counts or NotFound or NoAccess or FileTooLarge`, the three errors `File::read` can answer, which the caller matches.

```ck 18-examples/wc/Wc.ck
mod Wc

// The bytes that end a word: a tab, a line break and a space.
const tab: byte = 9;
const newline: byte = 10;
const space: byte = 32;

fn is_blank(b: byte) -> Bool = b == tab || b == newline || b == space

fn tally(text: List<byte, size: n>) -> Counts {
    let mut lines: Int = 0;
    let mut words: Int = 0;
    let mut inside: Bool = false;
    for b in text {
        if b == newline {
            mut lines with lines + 1;
        }
        if is_blank(b) {
            mut inside with false;
        } else {
            if !inside {
                mut words with words + 1;
            }
            mut inside with true;
        }
    }
    Counts { lines: lines, words: words, bytes: text.pos() }
}

fn count(path: String) effect File -> Counts or NotFound or NoAccess or FileTooLarge {
    let mut into: List<byte, size: capacity> = [];
    match File::read(path, into) {
    | read: Int => tally(into)
    | NotFound => NotFound
    | NoAccess => NoAccess
    | FileTooLarge => FileTooLarge
    }
}
```

`File::read(path, into)` fills the first slots of `into` with the file's bytes and answers how many it wrote. It takes
the whole file or none: a file of more than `capacity` bytes answers `FileTooLarge` and writes nothing, so `count` never
counts half a file. `tally` then walks the filled slots once. A line break is the byte 10. A word starts at a byte that
is no tab, no line break and no space, after a byte that was one or after nothing, so `inside` remembers whether the
last byte was part of a word. Two spaces between words, as in `three  four`, make one word. The bytes are `text.pos()`,
the filled slots. No allocation happens: `into` is a local list of 64 slots, and `tally` builds one record.

```ck 18-examples/wc/Main.ck
mod Main

// The directory main writes in, which Linux keeps for temporary files, and the file it writes there.
const directory: String = "/tmp";
const path: String = "/tmp/poem.txt";

// What the file holds: four lines, the second with two spaces between its words, the third empty.
const text: String = "one two\nthree  four\n\nfive\n";

// What main answers when the file cannot be written or counted.
const failed: Int = -1;

// main writes the text to the file, 26 bytes: "one two" and its break are 8, "three  four" and its break 12, the empty
// line 1, and "five" and its break 5. It reads them back and counts 4 line breaks, 5 words and 26 bytes, and answers
// the bytes.
fn main() effect File, Console -> Int {
    match File::write(path, text) {
    | Unit => {
        match Wc::count(path) {
        | counts: Wc::Counts => {
            Console::line(counts.lines.show());
            Console::line(counts.words.show());
            Console::line(counts.bytes.show());
            counts.bytes
        }
        | NotFound => failed
        | NoAccess => failed
        | FileTooLarge => failed
        }
    }
    | NotFound => failed
    | NoAccess => failed
    }
}

// The mock disk starts empty in each test, so the seeded file is the only one: its counts are the text's.
test fn count_reads_the_seeded_file_and_counts_it() -> Unit {
    LinuxDisk::mock.seedFile("seeded.txt", text);
    match Wc::count("seeded.txt") {
    | counts: Wc::Counts => {
        Assert::that(counts.lines == 4);
        Assert::that(counts.words == 5);
        Assert::that(counts.bytes == 26)
    }
    | NotFound => Assert::that(false)
    | NoAccess => Assert::that(false)
    | FileTooLarge => Assert::that(false)
    }
}

test fn an_empty_text_has_no_line_no_word_and_no_byte() -> Unit {
    let counts: Wc::Counts = Wc::tally("");
    Assert::that(counts.lines == 0);
    Assert::that(counts.words == 0);
    Assert::that(counts.bytes == 0)
}

// A last line with no break ends no line, but its word counts: "a b" holds 0 line breaks, 2 words and 3 bytes.
test fn a_last_line_without_a_break_counts_its_words_not_a_line() -> Unit {
    let counts: Wc::Counts = Wc::tally("a b");
    Assert::that(counts.lines == 0);
    Assert::that(counts.words == 2);
    Assert::that(counts.bytes == 3)
}

test fn a_missing_path_answers_not_found() -> Unit {
    match Wc::count("missing.txt") {
    | counts: Wc::Counts => Assert::that(false)
    | NotFound => {}
    | NoAccess => Assert::that(false)
    | FileTooLarge => Assert::that(false)
    }
}

test fn a_refused_path_answers_no_access() -> Unit {
    LinuxDisk::mock.seedFile("secret.txt", text);
    LinuxDisk::mock.refuse("secret.txt");
    match Wc::count("secret.txt") {
    | counts: Wc::Counts => Assert::that(false)
    | NotFound => Assert::that(false)
    | NoAccess => {}
    | FileTooLarge => Assert::that(false)
    }
}

// The file holds 65 bytes, one past the 64 slots count reads into.
test fn a_file_past_the_capacity_answers_file_too_large() -> Unit {
    let mut big: List<byte, size: 100> = [];
    for _ in 65 {
        match big.append([97]) {
        | Unit => {}
        | CollectionFull => {}
        }
    }
    LinuxDisk::mock.seedFile("big.txt", big);
    match Wc::count("big.txt") {
    | counts: Wc::Counts => Assert::that(false)
    | NotFound => Assert::that(false)
    | NoAccess => Assert::that(false)
    | FileTooLarge => {}
    }
}

// main runs over the mock disk too. The mock starts with no directory, so the test seeds the one main writes in; then
// main writes the file there and reads it back, and the lines it printed are kept.
test fn main_writes_the_file_counts_it_and_prints_the_counts() -> Unit {
    LinuxDisk::mock.seedDirectory(directory);
    let returned: Int = main();
    Assert::that(returned == 26);
    Assert::that(StdioConsole::mock.lines == ["4", "5", "26"])
}
```

`main` writes `text` to `/tmp/poem.txt` with `File::write`. It then reads the file back through `Wc::count` and writes
the three counts, one on a line. Its row names `File` for the write and `Console` for the lines, and `count` names
`File` itself. Each error of both unions has an arm, and each answers `failed`, -1. The text holds 26 bytes, 4 line
breaks and 5 words, so main prints 4, 5 and 26 and answers 26. Its comment derives them from the text, not from a run.
The path is in `/tmp`, the directory Linux keeps for temporary files, which every user may write in.

```output 18-examples/wc run
4
5
26
```

A test's run does not call Linux. `LinuxDisk` keeps a mock disk in memory, empty at the start of each test. The test
sets it up with the mock's own functions, `LinuxDisk::mock.seedFile(path, bytes)` to put a file there and
`LinuxDisk::mock.refuse(path)` to make every operation on a path answer `NoAccess`. Then it calls `Wc::count` and reads
what comes back. So the tests pin what no real disk could pin without setting one up: the counts of a seeded file, a
path that is not there, a path the kernel refuses and a file of 65 bytes, one past the 64 slots. The two tests of the
counting rules, an empty text and a last line with no break, call `Wc::tally` directly: it needs no disk.

`main_writes_the_file_counts_it_and_prints_the_counts` runs `main` itself over the mock. The mock holds no directory
until a test seeds one, as `seedDirectory` does for `/tmp`, so a write into a missing directory answers `NotFound`. With
`/tmp` seeded, the write goes to the mock disk, and the three lines `main` prints are kept in
`StdioConsole::mock.lines`. A record has no `==` here, since `==` goes through `Equals` and `Counts` has no impl, so
each test checks one field at a time.

**Try:** change `text` and the counts its tests expect with it. Add a tab to a word gap and see that the count of words
holds. Lower `capacity` to 16: the 26 bytes of the file no longer fit, `count` answers `FileTooLarge`, `main` answers
-1 and prints nothing, and the tests that read the file fail.

## A thermostat

**What it shows:** a control loop with hysteresis, a `data` type for the heater's mode, `is` tests and a line written
when the mode changes, with the temperature it changed at.

```ck 18-examples/thermostat/Thermostat.ckh
mod Thermostat

// What the heater is doing.
data Mode {
  | Heating
  | Idle
}

// The room: its temperature in tenths of a degree and what the heater does.
record Room { tenths: Int, mode: Mode }

// The heater's mode for the room's temperature. Below the low mark it heats, above the high mark it idles, and between
// the two it keeps its mode, so a temperature near one mark does not switch it on and off at every step.
fn decide(room: Room) -> Mode

// One minute of the room: heating warms it by 3 tenths, idling cools it by 2.
fn step(room: Room) -> Room

// The prefix and a temperature of 0 or more tenths in degrees, with one decimal: "heat on at " and 180 make
// "heat on at 18.0".
fn reading(prefix: String, tenths: Int) -> String
```

```ck 18-examples/thermostat/Thermostat.ck
mod Thermostat

// The heater turns on below 19.5 degrees and off above 20.5.
const low: Int = 195;
const high: Int = 205;

fn decide(room: Room) -> Mode {
    if room.tenths < low {
        Mode::Heating
    } else if room.tenths > high {
        Mode::Idle
    } else {
        room.mode
    }
}

fn step(room: Room) -> Room =
    match room.mode {
    | Heating => Room { tenths: room.tenths + 3, mode: room.mode }
    | Idle => Room { tenths: room.tenths - 2, mode: room.mode }
    }

fn reading(prefix: String, tenths: Int) -> String {
    let whole: Int = tenths / 10;
    let tenth: Int = tenths - whole * 10;
    let mut line: String = joined(prefix, whole.show());
    mut line with joined(line, ".");
    joined(line, tenth.show())
}

// The text with the extra bytes written into its free slots. When the extra bytes do not fit in the 64 a String holds,
// the text comes back without them.
fn joined(text: String, extra: String) -> String {
    let mut line: String = text;
    match line.append(extra) {
    | Unit => {}
    | CollectionFull => {}
    }
    line
}

// 18.0 degrees shows its tenth, 0, after the point.
test fn a_reading_shows_one_decimal() -> Unit {
    Assert::that(reading("at ", 180) == "at 18.0");
    Assert::that(reading("at ", 207) == "at 20.7")
}

// Between the marks the heater keeps what it was doing.
test fn between_the_marks_the_mode_holds() -> Unit {
    Assert::that(decide(Room { tenths: 200, mode: Mode::Heating }) is Heating);
    Assert::that(decide(Room { tenths: 200, mode: Mode::Idle }) is Idle)
}

// Past a mark the heater switches.
test fn past_a_mark_the_mode_switches() -> Unit {
    Assert::that(decide(Room { tenths: 190, mode: Mode::Idle }) is Heating);
    Assert::that(decide(Room { tenths: 210, mode: Mode::Heating }) is Idle)
}
```

Temperatures are counted in tenths of a degree, in an `Int`, so every comparison is exact.

```ck 18-examples/thermostat/Main.ck
mod Main

// The minutes the loop runs.
const minutes: Int = 12;

// The room starts cold, at 18.0 degrees, and idle. In the first minute the heater turns on, and it warms the room by
// 0.3 degrees a minute: 18.3, 18.6, up to 20.7 after the ninth minute. In the tenth minute 20.7 is past the high mark,
// so the heater turns off, and the room cools by 0.2 degrees a minute: 20.5, 20.3 and 20.1, which lies between the
// marks, so the heater stays off.
// prints: heat on at 18.0
// prints: heat off at 20.7
// returns: 201
fn main() effect Console -> Int {
    let mut room: Thermostat::Room = Room { tenths: 180, mode: Thermostat::Mode::Idle };
    for minute in minutes {
        let mode: Thermostat::Mode = Thermostat::decide(room);
        if mode is Heating && room.mode is Idle {
            Console::line(Thermostat::reading("heat on at ", room.tenths));
        }
        if mode is Idle && room.mode is Heating {
            Console::line(Thermostat::reading("heat off at ", room.tenths));
        }
        mut room with Thermostat::step(Room { tenths: room.tenths, mode: mode });
    }
    room.tenths
}
```

```output 18-examples/thermostat run
heat on at 18.0
heat off at 20.7
```

`reading` builds each line: `n.show()` answers the digits of an `Int` as a `String`, and `append` writes them after the
prefix.

**Try:** narrow the marks to 199 and 201 and count how often the heater switches in the twelve minutes. Then change
`minutes` and the pins.

## Injected effects: sensor

**What it shows:** an effect of the program's own, `Probe`, two modules that provide it, a config that chooses one,
and a mock that a test reads.

```ck 18-examples/sensor/Probes.ckh
mod Probes

// A probe reads a pressure, in kilopascals, once a tick.
effect Probe {
  fn read(tick: Int) -> Int
}
```

An effect is an interface: it declares its operations and no body. A module provides it by naming it after `provides`
and giving each operation a body. `Bench` is a simulated probe, and its `mock` is what a test's run calls instead:

```ck 18-examples/sensor/Bench.ck
mod Bench provides Probe

// The bench: a pressure that rises by 5 kilopascals a tick from 100.
fn read(tick: Int) -> Int = 100 + tick * 5

// A test's run reads this probe instead: it answers 300 at the third tick and 100 at every other, and counts the reads.
mock {
  let mut reads: Int = 0;

  fn read(tick: Int) -> Int {
    mut reads with reads + 1;
    if tick == 3 { 300 } else { 100 }
  }
}
```

`Rig` provides `Probe` too:

```ck 18-examples/sensor/Rig.ck
mod Rig provides Probe

// The rig: a pressure that holds at 120 kilopascals.
fn read(tick: Int) -> Int = 120
```

With two providers, the config chooses which one the program is built with:

```ck 18-examples/sensor/config.dev.ck
config {
  effects: [ Probe { provider: Bench } ]
}
```

The code that reads the probe names only the effect, never a provider:

```ck 18-examples/sensor/Monitor.ck
mod Monitor

// A monitor watches at most 16 ticks.
const watch: Int = 16;

fn peak(ticks: Int) effect Probe -> Int {
    let mut highest: Int = 0;
    let mut tick: Int = 0;
    while<watch> tick < ticks {
        let pressure: Int = Probe::read(tick);
        if pressure > highest {
            mut highest with pressure;
        }
        mut tick with tick + 1;
    }
    highest
}

// The mock answers 300 at the third tick alone, so that is the peak, and the monitor read the probe once a tick.
test fn the_peak_is_the_highest_reading() -> Unit {
    Assert::that(peak(5) == 300);
    Assert::that(Bench::mock.reads == 5)
}
```

```ck 18-examples/sensor/Main.ck
mod Main

// The config chooses the Bench for Probe. Over ticks 0 to 5 it reads 100, 105, up to 125 at tick 5: the peak is 125,
// which main writes and answers.
// prints: 125
// returns: 125
fn main() effect Console -> Int {
    let peak: Int = Monitor::peak(6);
    Console::line(peak.show());
    peak
}
```

```output 18-examples/sensor run
125
```

**Try:** choose `Rig` in the config, and change the pins of `main` to the 120 it then writes and answers. Then remove the config
file and see what `ckc check` says about two providers and no choice.

## A calculator: rpn

**What it shows:** a stack machine for reverse Polish notation, a `data` type whose variants carry fields, and a union
of four sides that carries each error with the slot of the token that failed.

```ck 18-examples/rpn/Calculator.ckh
mod Calculator

// A stack holds at most eight numbers.
const depth: Int = 8;

// One token of a program in reverse Polish notation: a number to push, or an operator that pops two numbers and pushes
// what it makes of them.
data Token {
  | Push { value: Int }
  | Plus
  | Times
}

// The error of an operator that finds fewer than two numbers on the stack.
record StackEmpty { at: Int }

// The error of a push onto a stack that holds depth numbers.
record StackFull { at: Int }

// The error of a program that leaves no number, or more than one, on the stack.
record NoAnswer { left: Int }

// Runs the tokens in order and answers the one number left on the stack. `at` in an error is the slot of the token
// that failed.
fn evaluate(tokens: List<Token, size: 16>) -> Int or StackEmpty or StackFull or NoAnswer

// The text with the number after it, as "numbers left on the stack: 2". When the number's digits do not fit in the 64
// bytes a String holds, the text comes back without them.
fn failure(text: String, number: Int) -> String
```

```ck 18-examples/rpn/Calculator.ck
mod Calculator

type Stack = List<Int, size: depth>

// The two numbers on top of the stack, the top one on the right, and the stack without them.
record Pair { left: Int, right: Int, rest: Stack }

fn top(stack: Stack, slot: Int) -> Int {
    match stack[slot] {
    | Some(value) => value
    | None => 0
    }
}

fn pair(stack: Stack, at: Int) -> Pair or StackEmpty {
    let count: Int = stack.pos();
    if count < 2 {
        StackEmpty { at: at }
    } else {
        let mut rest: Stack = stack;
        rest.clear(count - 1);
        rest.clear(count - 2);
        Pair { left: top(stack, count - 2), right: top(stack, count - 1), rest: rest }
    }
}

// The stack with the value pushed on it. It answers to an operator, which took two numbers off the stack, so the value
// always finds a free slot.
fn refill(rest: Stack, value: Int) -> Stack {
    let mut pushed: Stack = rest;
    match pushed.append([value]) {
    | Unit => {}
    | CollectionFull => {}
    }
    pushed
}

fn step(stack: Stack, token: Token, at: Int) -> Stack or StackEmpty or StackFull {
    match token {
    | Push { value } => {
        let mut pushed: Stack = stack;
        match pushed.append([value]) {
        | Unit => pushed
        | CollectionFull => StackFull { at: at }
        }
    }
    | Plus => {
        match pair(stack, at) {
        | p: Pair => refill(p.rest, p.left + p.right)
        | empty: StackEmpty => empty
        }
    }
    | Times => {
        match pair(stack, at) {
        | p: Pair => refill(p.rest, p.left * p.right)
        | empty: StackEmpty => empty
        }
    }
    }
}

fn evaluate(tokens: List<Token, size: 16>) -> Int or StackEmpty or StackFull or NoAnswer {
    let mut stack: Stack = [];
    let mut failed: Bool = false;
    let mut error: StackEmpty or StackFull = StackEmpty { at: 0 };
    for (token, at) in tokens {
        if !failed {
            match step(stack, token, at) {
            | next: Stack => { mut stack with next; }
            | empty: StackEmpty => {
                mut error with empty;
                mut failed with true;
            }
            | full: StackFull => {
                mut error with full;
                mut failed with true;
            }
            }
        }
    }
    if failed {
        match error {
        | empty: StackEmpty => empty
        | full: StackFull => full
        }
    } else if stack.pos() == 1 {
        top(stack, 0)
    } else {
        NoAnswer { left: stack.pos() }
    }
}

fn failure(text: String, number: Int) -> String {
    let mut line: String = text;
    match line.append(number.show()) {
    | Unit => {}
    | CollectionFull => {}
    }
    line
}

// 2 3 + 4 * is (2 + 3) * 4.
test fn an_operator_takes_the_two_numbers_below_it() -> Unit {
    let tokens: List<Token, 16> = [Token::Push { value: 2 }, Token::Push { value: 3 }, Token::Plus, Token::Push { value: 4 }, Token::Times];
    match evaluate(tokens) {
    | answer: Int => Assert::that(answer == 20)
    | StackEmpty => Assert::that(false)
    | StackFull => Assert::that(false)
    | NoAnswer => Assert::that(false)
    }
}

// The `+` in slot 1 finds one number on the stack.
test fn an_operator_without_two_numbers_is_an_error_at_its_slot() -> Unit {
    let tokens: List<Token, 16> = [Token::Push { value: 2 }, Token::Plus];
    match evaluate(tokens) {
    | Int => Assert::that(false)
    | StackEmpty { at } => Assert::that(at == 1)
    | StackFull => Assert::that(false)
    | NoAnswer => Assert::that(false)
    }
}

// Two numbers and no operator leave two numbers on the stack, which is no one answer.
test fn a_program_that_leaves_two_numbers_has_no_answer() -> Unit {
    let tokens: List<Token, 16> = [Token::Push { value: 2 }, Token::Push { value: 3 }];
    Assert::that(evaluate(tokens) is NoAnswer)
}
```

`step` answers the next stack or an error, and `evaluate` stops stepping at the first error and answers it.

```ck 18-examples/rpn/Main.ck
mod Main

// 6 7 * 8 + 2 * is ((6 * 7) + 8) * 2, which is (42 + 8) * 2: 100.
// prints: 100
// returns: 0
fn main() effect Console -> Int {
    let program: List<Calculator::Token, 16> = [
        Token::Push { value: 6 },
        Token::Push { value: 7 },
        Token::Times,
        Token::Push { value: 8 },
        Token::Plus,
        Token::Push { value: 2 },
        Token::Times
    ];
    match Calculator::evaluate(program) {
    | answer: Int => Console::line(answer.show())
    | StackEmpty { at } => Console::line(Calculator::failure("no two numbers for the token in slot ", at))
    | StackFull { at } => Console::line(Calculator::failure("no room on the stack for the token in slot ", at))
    | NoAnswer { left } => Console::line(Calculator::failure("numbers left on the stack: ", left))
    }
    0
}
```

`main` writes the answer, or what went wrong with the slot of the token that failed:

```output 18-examples/rpn run
100
```

**Try:** add a `Minus` token. Every `match` over `Token` must then name it.

## Bytes: checksum

**What it shows:** a loop over the bytes of a string, a byte widened into an `Int` with `::<Int>`, and Fletcher's
16-bit checksum checked against its published values.

```ck 18-examples/checksum/Fletcher.ck
mod Fletcher

// The sum brought back below 255. Each sum it takes adds two numbers below 256, so one subtraction is enough.
fn fold(sum: Int) -> Int = if sum >= 255 { sum - 255 } else { sum }

fn checksum(text: String) -> Int {
    let mut low: Int = 0;
    let mut high: Int = 0;
    for b in text {
        mut low with fold(low + b::<Int>);
        mut high with fold(high + low);
    }
    high * 256 + low
}

// The published values of Fletcher-16: "abcde" is 0xC8F0 and "abcdef" is 0x2057.
test fn the_checksum_matches_the_published_values() -> Unit {
    Assert::that(checksum("abcde") == 51440);
    Assert::that(checksum("abcdef") == 8279)
}

// Swapping "a" and "b" keeps the first sum, 195, and changes the second: 97 + 195 against 98 + 195.
test fn swapping_two_bytes_can_change_the_checksum() -> Unit {
    Assert::that(checksum("ab") != checksum("ba"))
}
```

```ck 18-examples/checksum/Main.ck
mod Main

// Fletcher-16 of "abcdefgh" is 0x0627: 1575, which main writes and answers.
// prints: 1575
// returns: 1575
fn main() effect Console -> Int {
    let sum: Int = Fletcher::checksum("abcdefgh");
    Console::line(sum.show());
    sum
}
```

```output 18-examples/checksum run
1575
```

**Try:** Fletcher's sums count modulo 255, so the bytes 0 and 255 count the same. Write a test that finds two
different texts with one checksum.

## Actors that ask: quotes

**What it shows:** two actors, one that answers questions and one that awaits the answers.

```ck 18-examples/quotes/Market.ck
mod Market

// A question for the price of a symbol, by its number.
record Question { symbol: Int }

// The order to trade with a budget: buy each of the first two symbols that costs no more than it.
record Go { budget: Int }

// Quotes knows the price of four symbols and answers each question for one.
actor Quotes {
    let prices: List<Int, 4> = [120, 95, 300, 41];

    fn start() -> Unit {
    }

    fn receive<Question, 2>(question: Question) -> Int {
        match prices[question.symbol] {
        | Some(price) => price
        | None => 0
        }
    }
}

// The decision and the price it was made at, as "buy symbol 1 at 95". When the price's digits do not fit in the 64
// bytes a String holds, the decision comes back without them.
fn decision(text: String, price: Int) -> String {
    let mut line: String = text;
    match line.append(price.show()) {
    | Unit => {}
    | CollectionFull => {}
    }
    line
}

// Trader asks Quotes for two prices and waits for each answer before it decides.
actor Trader {
    fn start() effect Supervisor -> Unit {
        Supervisor::send<Trader>(Go { budget: 100 });
    }

    fn receive<Go, 1>(go: Go) effect Supervisor, Console -> Unit {
        let first: Int = await Supervisor::send<Quotes>(Question { symbol: 0 });
        if first <= go.budget {
            Console::line(decision("buy symbol 0 at ", first));
        } else {
            Console::line(decision("skip symbol 0 at ", first));
        }
        let second: Int = await Supervisor::send<Quotes>(Question { symbol: 1 });
        if second <= go.budget {
            Console::line(decision("buy symbol 1 at ", second));
        } else {
            Console::line(decision("skip symbol 1 at ", second));
        }
        Supervisor::stop<Quotes>();
        Supervisor::stop<Trader>();
    }
}
```

A `receive` that answers a value, as the one of Quotes answers an `Int`, is awaited:
`await Supervisor::send<Quotes>(...)` sends the question and waits for the answer, and the Trader's receive
goes on with the price once Quotes has answered.
A `receive` that answers `Unit` is fire and forget, as the Trader's own.

```ck 18-examples/quotes/config.dev.ck
config {
  effects: [ ],
  actors: [ Quotes, Trader ]
}
```

```output 18-examples/quotes run
skip symbol 0 at 120
buy symbol 1 at 95
```

**Try:** raise the budget to 120 in `Trader`'s `start`, and pin the two lines it then writes.
