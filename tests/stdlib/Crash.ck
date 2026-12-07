// Crash.ck — the provider of `Assert` every program has: `that` is the Floor leaf `assert`, which logs and crashes
// the program when its condition fails, and a call of `Assert::that` reaches that leaf in place.

mod Crash provides Assert

fn that(condition: Bool) -> Unit = Floor::assert<Bool>(condition)
