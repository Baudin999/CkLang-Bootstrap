---
kind: information
subjects: []
named-by: user
born: 2026-10-30
session: 442fb6d9-0e68-4a3c-a1b9-9ce48edcdf0a
---
# A provider of an effect carries its own mock in a mock block, in the same file

A module that provides an effect, such as `mod StdioConsole provides Console`, holds its own mock beside its real operations: a `mock` block with the mock's `state`, if it needs any, and a mock implementation of each operation a test calls. A test reaches the mock of the provider it runs against. The effect's declaration holds only the contract. The block is called `mock` and not `test`, because `test` names a test and this block is a stand-in.

```
mod StdioConsole provides Console {
  mock {
    state { ... }
    fn out(s: String) -> Unit { ... }
  }
  fn out(s: String) -> Unit { ... }
}
```

## Why
In the user's words: "It is important that an implementation carries it's own mock so that we have that in the same file." The mock then changes with the implementation it stands in for.

## Edges
- refines -> effects-injected
