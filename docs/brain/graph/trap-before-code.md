---
kind: idea
subjects: [effects-and-config, proofs-and-safety]
named-by: user
born: 2026-10-08
session: d0aa84a3-94e9-408e-bb47-d0d2d65b561a
---
# Trap arms match the union of errors that can happen; an untrapped error is a compile error; a trapped one is gone unless rethrown

`raise` is for an error that breaks the stack. A function traps the errors its code can raise, at the top of its body, before the code:

```
record SomeError { ... }
impl Error<SomeError> { ... }   // SomeError is an error that can be raised

mod StdioConsole provides Console {
  fn out(s: String) -> Unit {
    raise SomeError { ... }
  }
}

fn greet() effect Console -> Unit {
  trap error {
    SomeError -> ...
  }
  Console::out("hi there")
}
```

The compiler knows which errors can happen from the bodies themselves: a `raise` in a provider's operation puts that error into the union for every caller of the operation. A trap's arms match the error types in that union, and a catch-all arm takes the rest. A trapped error is gone unless the arm raises it again. The compiler does not let an error go untrapped: an error that can reach a function with no trap that matches it is a compile error, so no program crashes on an untrapped error. Functional errors are not raised; they are returned as values, which is a separate route.

## Why
We need error handling, and this is the route for errors that break the stack.

## Edges
- refines -> match-tests-type
- part-of -> no-runtime-raise
