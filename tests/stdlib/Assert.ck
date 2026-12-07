// Assert.ck — the effect a program guards itself with. `Assert::that(condition)` holds the condition, and a condition
// that fails logs and crashes the program on purpose: nothing traps it. Only a function whose row names `Assert` calls
// it, and a `test fn` has `Assert` in its row without writing it. Its provider is Crash.ck.

mod Assert

effect Assert {
   fn that(condition: Bool) -> Unit
}
