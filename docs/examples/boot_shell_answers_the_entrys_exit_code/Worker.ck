mod Worker

actor Worker {

  let mut n: u8 = 0::u8;

  fn spawn() -> Unit {
    n with mut (n + 1::u8);
  }
}
