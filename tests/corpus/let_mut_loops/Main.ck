// let_mut_loops — the loop-carried `let mut` shapes, over the store law.
//
// This app exercises the four shapes a `let mut` local must survive, all over
// the ONE store law (owner ruling, 2026-07-18): a mutable binding is a fixed
// one-word frame slot; every read is a `Load` off it and every `with mut` a
// visible `Store` into it — the SAME generic law an actor `state` field lowers
// by. Because the value lives in memory, it crosses `while<N>` back-edges,
// match merges, and loop exits with no register threading (Cranelift
// `Variable`/block-param machinery for user locals is CONDEMNED by the same
// ruling).
//
// Each shape is a helper returning an exact value; `main` chains exact-value
// `match`es (the primes proof-chain pattern) so a bug in ANY shape lands on its
// own exit code (1..5), and all-correct lands **exit 42**.
//
//   accumulate()  loop-carried counter + accumulator: sum 0..10 = 45
//   count_lt()    mutation INSIDE a match arm, inside a loop: |{i<5 : 0..10}| = 5
//   nested()      a mut total threaded through TWO loop heads: sum i*j, 0..3 = 9
//   escape()      a mut accumulator READ AFTER the loop (the final store is
//                 observed past the loop exit): 6

mod Main

// Loop-carried counter `i` and accumulator `sum`, both `let mut`, both advanced
// by `with mut` at the tail of the body — the counter idiom. Returns 0+1+..+9.
fn accumulate() -> Int {
  let mut i: Int = 0;
  let mut sum: Int = 0;
  while<100> i < 10 {
    sum with mut sum + i;
    i with mut i + 1;
  }
  sum
}

// The mutation happens INSIDE a match arm — the `true` arm's block stores into
// `count`'s slot, the `false` arm does not — so the read after the arms' merge
// observes whichever store ran (memory needs no merge phi). Counts how many i
// in 0..10 satisfy i < 5 (= 5).
fn count_lt() -> Int {
  let mut i: Int = 0;
  let mut count: Int = 0;
  while<100> i < 10 {
    let step = match i < 5 {
      true  -> { count with mut count + 1; 1 }
      false -> 1
    };
    i with mut i + step;
  }
  count
}

// A mut `total` threaded through BOTH the outer and inner loop heads (mutated in
// the inner body). Returns sum over i,j in 0..3 of i*j = (0+1+2)*(0+1+2) = 9.
fn nested() -> Int {
  let mut i: Int = 0;
  let mut total: Int = 0;
  while<10> i < 3 {
    let mut j: Int = 0;
    while<10> j < 3 {
      total with mut total + (i * j);
      j with mut j + 1;
    }
    i with mut i + 1;
  }
  total
}

// The accumulator `acc` is read AFTER the loop — its final value escapes the
// loop exit (reached by the head's condition-false branch). Sums 1+2+3 = 6.
fn escape() -> Int {
  let mut k: Int = 0;
  let mut acc: Int = 0;
  while<10> k < 3 {
    k with mut k + 1;
    acc with mut acc + k;
  }
  acc
}

fn main() -> Int {
  match accumulate() == 45 {
    true -> match count_lt() == 5 {
      true -> match nested() == 9 {
        true -> match escape() == 6 {
          true  -> 42
          false -> 4
        }
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
