# 18. Markup

> **Status: DESIGNED. NOT IMPLEMENTED.** None of this chapter compiles. The
> bootstrap refuses markup at its first `<` with `E0048` (fixture
> `docs/examples/markup_does_not_parse`, which fails the day markup parses).
> `View<n>` is not declared in `Grammar.ckx` or any stdlib unit. The delivered
> pieces it stands on are cited where they are used.

This is how CkLang writes a user interface: JSX-shaped markup as an ordinary
expression, a view as a value whose size the compiler computes, and a click as
a message to the actor that owns the state.

The model is CkNative, a C# UI stack in the owner's CkWorkMonitor repository:
markup inside a strict superset of C#, compiled ahead of time to a GTK window
and to a browser. This chapter keeps what CkNative gets right and replaces what
C# lets it get away with.

---

## What carries over unchanged

*(DESIGNED — every item in this section.)*

- **Style files.** A `.style` file holds CSS-spelled rules and compiles to
  constants; no string from it reaches the binary. The property subset is the
  one CkNative measured from its stylebook: 28 families covering 2,342 of 2,476
  declarations. A property outside it is refused by name, never dropped.
- **Classes named through their type.** `{plan.style.card}` names the rule
  `card` in the style type `plan`. A bare class names the component's own
  rules and nothing else. One name, one meaning: Law 2.
- **Node ids are constants.** The compiler numbers every node it emits, so a
  patch names a number, never a path.
- **Slots are inferred.** A piece of state becomes reactive because a view
  reads it. There is no `useState`, no signal type, no wrapper.
- **One layout algorithm, flex.** `display: block` is a column.

This is what CkNative's `Counter.ckx` looks like, and it is the feel CkLang
keeps:

```ckx
View Render() =>
    <div class={theme.style.card}>
        <span class={theme.style.value} onClick={click}>{number}</span>
        <span class={theme.style.foot}>{clicks} clicks, total {Total()}</span>
    </div>;
```

## What C# was hiding

CkNative leans on four things the Laws forbid. Each has a stricter answer.

| CkNative construct | Law it breaks | CkLang answer (DESIGNED) |
|---|---|---|
| `List<Feature>` and its edit log | 1 | `List<Feature, 32>`; the edit log is bounded by the most edits one handler makes |
| one GC object per component instance | 1 | the view tree is one sized region, printed by `ckc sizes` |
| `onClick={() => clicks++}`, `Action<Feature>` | 1, 4 | a handler is a message value, `Msg::Drop(f)` |
| `n + " tickets"` | 1 | `++` sums the bounds ([chapter 3](03-types.md)), so a text hole has a width |

---

## Markup is an expression, anywhere

*(DESIGNED.)* Markup is legal in every operand position, with no keyword in
front of it. It can be bound, returned, passed and stored like any other value.

CkNative permits markup only "in the expression body of a method returning
`View`". That makes the parse depend on a return type, which is a contextual
rule, and Law 2 has no room for one. CkLang doesn't need it.

*(DELIVERED — fixture `markup_does_not_parse`.)* No expression begins with `<`
today. The fixture binds `<div>…</div>` and the first refusal lands on the
`<` itself:

```
error[E0048]: expected expression
 --> docs/examples/markup_does_not_parse/Main.ck:4:15
  |
4 |    let card = <div><span>done</span></div>;
  |               ^ E0048
```

Every `<` in `Grammar.ckx` follows something:

| where `<` appears | example |
|---|---|
| after a type name | `List<Int, 8>` |
| after `::` | `Actor::start::<Counter>()` |
| after `rec` | `fn rec<8> down(n: Int) -> Int` |
| after `while` | `while <16> i < n { … }` |
| between two operands | `a < b` |

So `<` in operand position is free, and `<div>` there reads as markup the way
`-x` reads as negation. The grammar position decides it, never the surrounding
context.

```ck
let card = <div class={plan.style.card}><span>{f.title}</span></div>;
let big  = n < 10;                // `<` between operands: a comparison
```

---

## A view is a sized value

*(DESIGNED.)* A value that moves between functions needs a size, and `View<n>`
gets one by the rules `String<n>` already follows. No new rule, one new type.

| rule | `String` (DELIVERED, [chapter 3](03-types.md)) | `View` (DESIGNED) |
|---|---|---|
| a literal types itself by its content | `"hi"` is `String<2>` | `<div><span/></div>` is `View<2>` |
| an annotated `let` widens it | `let s: String = "hi"` | `let v: View<8> = <span/>` |
| anywhere else, widening is written | `greet(hi::String)`, or `E0702` | `show(v::View<8>)`, or `E0702` |
| a branch | not applicable | the larger arm plus a tag, as `data` is `max(cases) + tag` |
| a `for` over `List<T, 32>` | not applicable | 32 times the body |

```ck
fn chip(s: Status) -> View<2> =
   if s == Status::Done { (<span>done</span>)::View<2> }
   else { <div><span>{s}</span></div> };
```

A text hole costs the width of its string: `{f.title}` is as wide as
`f.title`'s `String<n>`. The size of a whole window then follows from rules the
book already has.

---

## A handler is a message

*(DESIGNED.)* A view that travels cannot hold a closure: `onClick={drop}` would
have to say whose state `drop` mutates. So a handler is data, a case of the
owner's message type.

```ck
data Msg = Drop(Feature) | Finish(Feature) | Reread

fn card(f: Feature) -> View<7> =
   <div class={plan.style.card} onClick={Msg::Drop(f)}>
      <span class={plan.style.card-title}>{f.title}</span>
      <StatusChip state={f.state}/>
   </div>;
```

That fixes the shape:

1. One actor owns the state ([chapter 9](09-actors.md)).
2. `render` is a pure `fn` from that state to a `View<n>`.
3. The window draws the view; a click posts the `Msg` stored on the node.
4. The actor's `receive<Msg>` updates the state, and the loop repeats.

A component is a `fn` returning `View<n>`, never an actor. Only the owner of
state has a mailbox, so thirty-two cards cost thirty-two views and one mailbox.

```ck
actor Features {
   let mut features: List<Feature, 32> = [];

   fn spawn() -> Unit {}

   fn receive<Msg>(m: Msg) -> Unit {
      match m { Msg::Drop(f) => …, Msg::Finish(f) => …, Msg::Reread => … }
   }

   fn render() -> View<1 + 32 * 7> =
      <div class={plan.style.grid-cards}>
         {for f in features { card(f) }}
      </div>;
}
```

Under Law 5 a click has a worst case: `receive<Msg>`, plus `render`, plus the
patch, each over a bounded call tree. Law 5 has no implementation at all today
([chapter 16](16-gaps.md)), so that number is DESIGNED twice over.

---

## What it costs

CkNative finds a component's slots by reading one `Render` method. Views built
from many `fn`s move that into the call tree: the compiler follows `render`
down to every field it reads. The tree is bounded, so the answer is computable,
but it is a whole-program analysis where CkNative's is per file.

Markup also joins the set of tokens that can **begin** an expression, and
[chapter 3](03-types.md) reads a coercion target's `<…>` as type arguments only
when the token after its `>` cannot begin one. That rule has to be restated
over the new set before either lands.

## Open questions

1. Does an `if` widen its arms to the larger one, or does the author write
   `::View<n>` on the smaller arm, as strings require today?
2. Does `View<n>` count nodes, or bytes including text widths? Nodes read
   better; Law 1 prices bytes.
3. Are a component's props a `record`, or plain `fn` parameters?
4. What is the first capability cell? The smallest candidate is
   `let v: View<1> = <span/>;` checking clean.

---

**Back to:** [the index](README.md)
