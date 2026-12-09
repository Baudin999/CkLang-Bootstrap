---
kind: information
subjects: [syntax, types-and-generics]
named-by: user
born: 2026-12-08
session: 6c53acd8-b21a-42aa-a924-adbe49a42435
---
# A literal is coerced into the type an operation or parameter needs, through that type's door, and refused at compile time when it cannot fit

A literal has a default type: `3` is an Int, `3.4` a `Decimal<places: 1>`, exact, `$12.99` and `EUR 23.44` are Money. Where an operation or a
parameter needs another type, the literal is coerced into it when its value fits exactly, and the compilation fails when
it does not:

```
newtype Cents = Decimal<2>
price + 3             // 3.00: fits, coerced
price + 3.456         // refused: three places do not fit in two
let b: i8 = x + 300   // refused: 300 does not fit in an i8
```

A newtype that guards what it holds names its door, and a literal coerced into it goes through that door. The literal is
known while compiling, so the compiler runs the door then, and its error is a compile error:

```
// package mail
newtype Email = String<64>
impl Literal<Email> {
    fn from(s: String<64>) -> Email or EmailParseError { ... }
}

// a program
send("kelk@x.nl")       // from runs while compiling: an Email
send("not an email")    // refused while compiling: EmailParseError
send(input)             // not a literal: the program calls Email::from(input) and handles the error
```

A newtype without a door takes literals only inside its own package, where its representation is open anyway.

## Why
In the user's words: "if the value can be coerced into what it needed for the arithmatic or fuction, I would love for
that to be automatic", and "if 3 cannot be safeely coerced into Cents, we throw a compilation error. Else we coerce."
Going through the door keeps a newtype's guarantee: no `Email` is made that its own parse refused. "That's at least how
errors as values are supposed to work."

## Edges
- refines -> literal-claims
- refines -> never-lose-precision
- refines -> widening-keeps-the-value
