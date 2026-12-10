# Getting started

This chapter installs `ckc`, the CkLang compiler, and walks through a first project: a program that answers a number,
one that prints a line, and one split into two modules.

## Install ckc

`ckc` runs on Linux on x86-64. It writes assembly and runs `as` and `ld` from GNU binutils to make each program's
binary, so the machine needs binutils. There are two ways to install it: download it, or build it from source.

### Download

The book's site offers `ckc` as one archive, `ckc-linux-x64.tar.gz`. It needs glibc, which every common distribution
has, and nothing else beside binutils. Download it, unpack it into `~/.local/share` and link its launcher into
`~/.local/bin`:

```sh
curl -LO https://home.baudin.nl/cklang-book/ckc-linux-x64.tar.gz
mkdir -p ~/.local/share ~/.local/bin
tar -xzf ckc-linux-x64.tar.gz -C ~/.local/share
ln -sf ~/.local/share/ckc/ckc ~/.local/bin/ckc
```

The archive unpacks to one folder, `ckc`. It holds the compiler, `bin/ckc`, with the start-up assembly `ck_start.s`
beside it, the stdlib in `stdlib`, and a launcher, `ckc`, which runs the compiler and adds `--stdlib` with that stdlib
unless the command already names a `--stdlib`.

Make sure `~/.local/bin` is on your `PATH`. To update, remove `~/.local/share/ckc` and run the commands again.

### From source

`ckc` builds from the CkLang-Bootstrap repository. The build needs the .NET 10 SDK with what Native AOT needs to
link. From the root of the repository:

```sh
scripts/deploy-local-aot.sh
```

The script does three things:

1. It publishes `src/CkLang.CLI` with Native AOT for `linux-x64` into `~/.local/libexec/ckc-cs`: one native binary,
   `ckc`, with the start-up assembly `ck_start.s` beside it.
2. It removes the files of the old Rust compiler, if an old install left any.
3. It writes a launcher, `~/.local/bin/ckc`, which runs that binary and adds `--stdlib <repository>/tests/stdlib`
   unless the command already names a `--stdlib`.

Make sure `~/.local/bin` is on your `PATH`. Run the script again after you pull a newer compiler.

### What --stdlib is

The compiler knows no type and no operator of its own. `Int`, `Bool`, `String`, `+` and `==` are declared in the
stdlib, a directory of CkLang units: `Types.ck` declares the primitive types, `Operators.ck` the operators, and
`Terminal.ckh` the `Console` effect a program prints with. Every `ckc` command takes the stdlib with `--stdlib <dir>`.
Either launcher passes one, so the commands in this book leave it out.

## A first project

A project is a directory. Its `project.ck` names it:

```ck 02-getting-started/answer/project.ck
mod Project

const name: String = "answer";
const deps: List<String> = [];
```

Its `Main.ck` holds `main`, where the program starts. `main` takes nothing and answers an `Int`:

```ck 02-getting-started/answer/Main.ck
mod Main

// main answers 42, and the run exits with it.
// returns: 42
fn main() -> Int = 42
```

Build and run it from the directory that holds `answer`:

```sh
ckc run answer
echo $?
```

`ckc run` builds a native binary and runs it. The binary exits with the Int main returns, 42 here. An exit status
keeps 8 bits, so it shows the low 8 bits of that Int.

The `// returns: 42` line is a pin. Every listing in this book pins what its run must do, and the book's build runs
each listing and fails when the run does anything else.

## Printing a line

Writing to stdout is an effect, `Console`, so `main` names it in its row, after `effect`:

```ck 02-getting-started/hello/Main.ck
mod Main

// main writes one line on stdout and answers 0.
// prints: Hello, world!
// returns: 0
fn main() effect Console -> Int {
    Console::line("Hello, world!");
    0
}
```

```sh
ckc run hello
```

```output 02-getting-started/hello run
Hello, world!
```

A block runs its statements in order, each ended by `;`. Its last expression, without a `;`, is the value it answers.

## A second module

A module is a `.ck` file whose first line names it, `mod Geometry`. Its header, the `.ckh` file of the same name,
declares what other modules may use: here one function, by its signature alone.

```text
modules/
  project.ck
  Main.ck
  Geometry.ckh
  Geometry.ck
```

```ck 02-getting-started/modules/Geometry.ckh
mod Geometry

// The area of a rectangle, its width times its height.
fn area(width: Int, height: Int) -> Int
```

The `.ck` file holds the body. A `test fn` beside it is a test: it takes nothing, answers `Unit` and asserts with
`Assert::that`.

```ck 02-getting-started/modules/Geometry.ck
mod Geometry

fn area(width: Int, height: Int) -> Int = width * height

// A rectangle 3 wide and 4 high covers 12 squares.
test fn three_by_four_is_twelve() -> Unit = Assert::that(area(3, 4) == 12)
```

`Main` reaches the function through its module, `Geometry::area`. `Main` has no header: it exposes nothing.

```ck 02-getting-started/modules/Main.ck
mod Main

// A room 6 wide and 7 high has an area of 42.
// returns: 42
fn main() -> Int = Geometry::area(6, 7)
```

`ckc run modules` exits with 42. `ckc test` runs every `test fn` of the project, each as a run of its own:

```sh
ckc test modules
```

```output 02-getting-started/modules test
ok    modules::three_by_four_is_twelve
tests: 1 passed, 0 failed
```

The next chapter goes through every command of `ckc`.
