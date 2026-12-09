---
kind: idea
subjects: [pipe, errors, unions]
named-by: user
born: 2026-12-09
session: 3a4f56e7-b6c6-47a8-af98-55e47c4f6cef
---
# The pipe |> sends the side the next step takes and passes the other sides on; the chain's type is that union

A pipe chain is `distance(g, 1, 6) |> double |> describe`. Each step receives the side of the union its parameter
type names: `double` takes `Int`, so the `Int` side goes in, and `NoPath` skips the rest of the chain untouched. The
chain's type is the last result plus every side that skipped, here `String or NoPath`.

A step whose parameter names more than one side receives exactly those sides, and the rest pass on. A step that takes
`Int or NoPath` gets both, so recovering from an error is just another step in the chain. A parameter names whole
sides, never part of one.

When a type comes out of the chain from more than one place, it is one side of the chain's flat union. With
`fn reserve(f: Flight) -> Seat or CollectionFull` and `fn board(s: Seat) -> Pass or CollectionFull`, both steps of
`reserve(f) |> board` can answer `CollectionFull`, and the chain's type is `Pass or CollectionFull`, never
`CollectionFull` twice. Within a chain the sides merge; the refusal of a
type on two sides holds for a union written or instantiated, not for what a chain gathers.

A side that skips leaves the chain at once. When `reserve` answers `CollectionFull`, the chain answers it straight
away: no later step tests it or passes it along.

A step takes one argument, the value coming down the chain. A function of more parameters becomes a step through a
lambda, `|> (n: Int) => scale(2, n)`, so the pipe needs no partial application.

A value that is not a union is one side: `5 |> double` is `double(5)`. A step whose parameter names none of the sides
coming in, or names a side that is not coming in, is refused: a step that never runs and a parameter wider than what
reaches it are both inexact. A generic step, `|> id` over `fn id(t: T) -> T`, is refused too, since its parameter
names no side to pick.

A lambda is a step like any named function, and its parameter type picks the side the same way. Here it turns the
distance into the record the next function takes:

```
record Trip { km: Int, legs: Int }

fn describe(t: Trip) -> String = ...

fn plan(g: Graph) -> String or NoPath =
   distance(g, 1, 6)
   |> (n: Int) => Trip { km: n * 2, legs: 1 }
   |> describe
```

The lambda receives the `Int` side; `NoPath` skips it and `describe` as it skips any step. Its parameter carries its type,
since that type is what picks the side. `|>` binds looser than `=>`: a lambda's body ends at the next `|>`, so a
lambda step needs no parentheses. A `|>` inside parentheses, brackets or a block in the body stays in the body.

That union is a real type like any other. A caller matches over it, with an arm per side named by its type:

```
fn label(g: Graph) -> String =
   match distance(g, 1, 6) |> double |> describe {
   | s: String => s
   | NoPath => "no path"
   }
```

or a function returns it as is, and its caller matches:

```
fn route(g: Graph) -> String or NoPath = distance(g, 1, 6) |> double |> describe
```

The arms are the ones a union match already has: `s: String` binds the side by its type, and `NoPath` names it alone. The type forces the error to
be handled; the pipe's syntax adds no rule of its own.

A pipe stands as a statement, as a call does, when the chain's whole type is `Unit`: a step that does something
beyond answering carries an effect, and an effectful call is a statement. The effect is named only where it is used,
on `log`; `report` names none.

```
fn log(n: Int) effect Log -> Unit = ...

fn report(n: Int) -> Unit {
   n |> log;
}
```

A chain that could still answer an error side is no statement: dropping it is refused as any dropped value is.

A `Fn` parameter is a step like a named function or a lambda: `Fn` is a type, and what stands behind it does not
matter. `x |> f`, with `f: Fn(Int) -> Int or NoPath`, calls `f` on the side its parameter type names.

A step with a `mut` parameter writes the side it takes where it lies, as `mut match` binds a list slot as a place:

```
fn bump(mut c: Counter) -> Int { ... }

let mut slot: Counter or NoPath = find(7);
let seen: Int or NoPath = slot |> bump;
```

When `slot` holds a `Counter`, `bump` writes that `Counter` inside `slot`, and `slot` still holds a `Counter`
afterwards, changed. When it holds `NoPath`, nothing is written and `seen` is that `NoPath`. As with a direct call,
only a place the code may write is lent.

This came up in place of automatic extension methods, which were rejected: `x.f()` resolving to any free function in
scope would give `.` two meanings and let an import change what a line calls.

## Edges
- refines -> functional-error-in-union
- relates-to -> dot-is-values
- relates-to -> union-any-number-of-sides
- relates-to -> subject-decides-the-arm
- relates-to -> arm-body-stops-at-bar
- relates-to -> union-is-flat-adhoc-data
- relates-to -> mut-match-binds-a-place
- relates-to -> parameter-read-only
