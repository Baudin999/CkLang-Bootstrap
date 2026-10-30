---
kind: idea
subjects: [effects-and-config, proofs-and-safety]
named-by: user
born: 2026-10-08
session: d0aa84a3-94e9-408e-bb47-d0d2d65b561a
---
# Trap arms match the union of errors that can happen; an untrapped error is a compile error; a trapped one is gone unless rethrown

`raise` is for an error that breaks the stack. A function traps the errors its code can raise in one `trap error` block, at the top of its body, before the code. The block is written like a `match`, its arms starting with `|`, and it runs whenever an error is raised:

```
record WriteFailed { reason: String<64> }
impl Error<WriteFailed> { ... }   // WriteFailed is an error that can be raised

mod StdioConsole provides Console {
  fn out(s: String) -> Unit {
    ...
    raise WriteFailed { reason: "stdout closed" }
  }
}

fn greet() effect Console -> Unit {
  trap error {
    | WriteFailed =>   // nothing to handle: the greeting is lost, greet ends here
  }
  Console::out("hi there")
}
```

`error` names the trapped error, so an arm reads its fields without destructuring it: `| WriteFailed => error.reason`.

The compiler knows which errors can happen from the bodies themselves: a `raise` in a provider's operation puts that error into the union for every caller of the operation. A trap's arms match the error types in that union, and a catch-all arm takes the rest. An arm may be empty: the error ends there and nothing happens. A trapped error is gone unless the arm raises it again. Turning a trapped error into a returned one only cascades it through the whole application when nobody up the chain can do anything with it. The compiler does not let an error go untrapped: an error that can reach a function with no trap that matches it is a compile error, so no program crashes on an untrapped error. Functional errors are not raised; they are returned as values, which is a separate route.

## Why
We need error handling, and this is the route for errors that break the stack.

## Edges
- refines -> match-tests-type
- part-of -> no-runtime-raise
