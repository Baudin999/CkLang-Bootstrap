---
kind: information
subjects: [effects-and-config, tooling-and-tests]
named-by: user
born: 2026-12-10
session: cb426912-cd97-4f24-8496-30c03d054451
---
# A test feeds a mock through the mock's own functions, which only a test fn may call

A mock block may declare functions beyond its effect's operations, such as `fn feed(line: String)` in StdioConsole's
mock, which appends a line for `Console::read` to hand out. Only a `test fn` may call them; code under test and a
provider's own code cannot. A test still never writes a mock's state itself: it calls one of the mock's functions, and
that function writes. A cktest gives the real provider its standard input through a `# stdin` section.

## Why
A test must be able to arrange what a mock hands out, such as the lines a console reads or the files a disk holds. A
test that writes a mock's state directly is refused, because only the mock's own functions write it. Mock functions
keep that rule whole and still let the test arrange the world.

## Edges
- refines -> provider-carries-its-mock
- relates-to -> cktest-format
- relates-to -> tests-are-real-programs
