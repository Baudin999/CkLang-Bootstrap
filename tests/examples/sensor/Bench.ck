mod Bench provides Probe

// The bench: a pressure that rises by 5 kilopascals a tick from 100.
fn read(tick: Int) -> Int = 100 + tick * 5

// A test's run reads this probe instead: it answers 300 at the third tick and 100 at every other, and counts the reads.
mock {
  let mut reads: Int = 0;

  fn read(tick: Int) -> Int {
    mut reads with reads + 1;
    if tick == 3 { 300 } else { 100 }
  }
}
