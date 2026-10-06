mod Guard

effect Guard {
  fn admit(n: Int) -> Int

  test {
    fn admit(n: Int) -> Int = n
  }
}
