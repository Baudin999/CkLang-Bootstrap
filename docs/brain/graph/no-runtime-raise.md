---
kind: idea
subjects: [proofs-and-safety, effects-and-config]
named-by: user
born: 2026-10-09
session: e8581384-c805-489c-9cb3-e14fa5d98c22
---
# Every error the program can raise is handled in the code; only the machine failing under the program crashes it

A CkLang program says what happens on every error it can cause. An error is either proven impossible at compile time, raised and trapped, or returned as a value.

Arithmetic is held to the same rule. A sum, difference, product, negation or quotient that may overflow its type, a division whose divisor may be zero, and a shift whose amount may pass the width must be dealt with by the programmer:

```
fn add(a: Int, b: Int) -> Int = a + b                       // a + b may overflow

fn add(a: i32, b: i32) -> i64 = a::<i64> + b::<i64>         // widened: cannot overflow

fn add(a: Int, b: Int) -> Int {
  if (a > -1000 && a < 1000) && (b > -1000 && b < 1000) { a + b } else { 0 }   // proven by the test
}
```

The test bounds both ends: a sum overflows below as well as above, so `a < 1000 && b < 1000` alone proves nothing.

The compiler never cuts the overflowing part off on its own: that is indeterministic and leads to strange behaviour.

For now the compiler warns where arithmetic may fail, and the program crashes at run time when it does. A user who does not fix the warning gets that crash. The warning becomes a compile error once trapping arithmetic errors is built; until then this is a migration state, not the rule.

What the program cannot cause, it cannot handle: RAM pulled out mid execution, the power failing. Those kill the application, and we log what we can.

## Why
HFT, satellites, robotics and game engines cannot crash on a sum. In the user's words: "We are not JavaScript!", so the compiler never wraps an overflow silently. Crashing for now is the most deterministic and provable reaction, and the warning tells the user before it happens, without rewriting everything now.

## Edges
- serves -> cklang-domains
