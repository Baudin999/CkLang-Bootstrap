# Compiler tests

A `.cktest` file is one compiler test: a small project and what the compiler
must do with it. `scripts/test.sh` runs every `.cktest` under this
directory through `ckc test`, which reads each one in memory, and every one
must pass. A test the compiler does not pass yet
belongs in `tests/cktest_parked`, which nothing runs.

## Format

A line that is exactly one of these headers starts a section. A section runs to
the next header. Text before the first header is ignored.

- `# page: /<path>` holds one file of the project at `<path>`. Trailing blank lines are dropped. `/project.ck` is the
  project file. A page under `/stdlib/`, such as `/stdlib/Types.ck`,
  replaces that unit of `tests/stdlib` for this test alone.
- `# trap` holds one line per refusal, `<code>: <line>, <column>`. `ckc check`
  must report `error[<code>]` at that line and column.
- `# refusals` holds one line per refusal, `<code>: <line>, <column>`, with `error` as the code of a refusal that has
  none. `ckc check` must report exactly these refusals, in this order, and no other, so a spurious refusal fails the
  test. A refusal pin uses it rather than `# trap`.
- `# expected:` holds one expectation per line:

| Line | Holds when |
|---|---|
| `check clean` | `ckc check` prints `is clean`; every `.ck` page must also round-trip |
| `check <text>` | `ckc check` output contains `<text>` |
| `check --verbose <text>` | `ckc check --verbose` output contains `<text>`: a refusal's source line, caret and help |
| `memory <text>` | `ckc memory` output contains `<text>` |
| `flow <line>` | a line of `ckc flow` output is exactly `<line>`: one claim a run-time check makes, as `main 5:28 xs[i] inside 5  proven: <fact>` when the proofs removed the check, or `main 5:28 xs[i] inside 5  checked at run time` when it still runs |
| `hir <line>` | a line of `ckc hir` output is exactly `<line>`: the HIR of the project's files, one line per module header and per item, so a line pins a whole item |
| `hir --spans <line>` | a line of `ckc hir --spans` output is exactly `<line>`: the same HIR with every node marked by its span, `+synthetic`, `+grouped` and `+braceless` |
| `hir --symbols <line>` | a line of `ckc hir --symbols` output is exactly `<line>`: a name, as `Main.ck:4:9 total -> local total Main.ck:3:9`, with what the resolver resolved it to; a local's owner, as `Main.ck:3:9 total in function main Main.ck:2:4`; a lambda's owner and captures, as `Main.ck:5:13 lambda in function main Main.ck:2:4 captures local total Main.ck:3:9`; the witness and the method of a stdlib operator's `trait.add(a, b)`, as `Operators.ck:95:29 add -> method Add::add Prelude.ck:12:7`; or `refusal …`, a name it refused |
| `binary <text>` | `ckc binary` output contains `<text>`: the stack the built binary asks the crt to map and commit at start, read from its own symbol table, as `stack     471 B   ck_stack_bytes, absolute` |
| `runs: <n>` | `ckc run` reports `exit <n>`; a raise is `runs: 101`, and a program the machine cannot give its stack is `runs: 102` |
| `stderr <text>` | the program `ckc run` runs writes `<text>` on stderr |
| `typecheck: <code>` | `ckc run` reports a failed build that names `<code>` |

Blank lines and lines starting with `//` are comments. Any other line fails
the test.

A `memory` line of a function's frame says where each named slot lives. A slot in memory is spelled at its offset in
the frame, as `main_xs List<Int, 4> @0 (40)`. A slot in a register lives there for the whole function and takes no
byte of the frame, so it is spelled by its register and has no offset, as `sum_total Int in rbp`; a frame whose slots
all live in registers is `size 0`. A parameter its caller passes on the stack is spelled at its offset in the
incoming area, `incoming @0`, followed by `in rbx` when it lives in a register once it arrives. `temporaries` spans
the temporaries that live in the frame. The frame's size counts only the bytes it holds, and the `stack` line counts
for each function its frame, its return address and a word for each register it saves.

A function is labelled by what it is, the same in `memory`, `flow` and the HTML page. A function is `fn first`, and an
impl's method `fn Area<Rect>::area`, under the trait its impl answers. A function outside the entry's module is labelled
under its module, as the source writes the path to it: `fn Util::double`. An instance follows its declaration with what
makes it that instance, in angle brackets: the concrete type of each type parameter, then the function passed for each
parameter of type `Fn`, each labelled the same way, as `fn keep<Point>`, `fn count<isOdd>` or `fn count<main.lambda1>`.
A type is spelled by what it is, never by an alias a call wrote, so an instance at `Int` is `fn keep<i64>`, and its
slots of that type are `i64`. A lambda is its function's label, at the function's types, followed by `.lambdaN`, N
counted from 1 in source order among the lambdas the function holds, as `fn main.lambda1` or `fn apply<i64>.lambda1`. A
slot is labelled by its function's label, as `count<isOdd>_n` or `main.lambda1_n`, and a `let` by the label of the
function or lambda that holds it, as `main.lambda1.total`. The assembly symbol spells the same parts, each function by
its own symbol, as `ck_Main.count<ck_Main.isOdd>`.

Whatever its lines say, a test whose project parses also holds four invariants: every node of its HIR lies in the
node that holds it, every slot a node holds is one it lists to the phase that seals it, every name points at the one
symbol its declaration holds, and every local and lambda is owned by the very symbol its enclosing declaration holds,
as `src/CkLang.Compiler/driver/Invariants.cs` says. `ckc invariants <dir>` holds a project on disk to the same set.

```
# page: /project.ck
mod Project

const name: String = "assoc";
const deps: List<String> = [];

# page: /Main.ck
mod Main

fn main() -> Int = 1 + 2 + 3

# trap
E0146: 3, 26
```
