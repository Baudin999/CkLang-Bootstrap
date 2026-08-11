
mod ShouldCompileAndRun

fn notMain() -> Int {
  let n = 1;
  match n {
    0 -> 100
    1 -> 42
    _ -> 7
  }
}

test fn testNotMain() -> Unit {
  let m = notMain();

  Assert::check(m == 42, "m needs to be 42");
}
