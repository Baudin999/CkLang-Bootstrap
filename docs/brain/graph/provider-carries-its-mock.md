---
kind: information
subjects: [effects-and-config, tooling-and-tests]
named-by: user
born: 2026-10-30
session: 442fb6d9-0e68-4a3c-a1b9-9ce48edcdf0a
---
# A provider of an effect carries its own mock in a mock block, in the same file

A module that provides an effect, such as `mod StdioConsole provides Console`, holds its own mock beside its real operations: a `mock` block with the mock's state, if it needs any, and a mock implementation of each operation a test calls. Within the `mock` block the state lives as normal `let mut` fields, and a test reads them through the provider, as `StdioConsole::mock.lines`. A test reaches the mock of the provider it runs against. The effect's declaration holds only the contract. The block is called `mock` and not `test`, because `test` names a test and this block is a stand-in.

```
mod StdioConsole provides Console

mock {
  let mut lines: ...;
  fn line(text: ...) -> Unit { ... }
}

fn line(text: ...) -> Unit { ... }
```

## Why
In the user's words: "It is important that an implementation carries it's own mock so that we have that in the same file." The mock then changes with the implementation it stands in for. And: "within mock {} the state can live as normal let mut fields".

## Edges
- refines -> effects-injected
