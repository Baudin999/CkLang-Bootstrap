mod Source

effect Source {
  fn take(bytes: Size) -> List<byte, bytes>

  test {
    fn take(bytes: Size) -> List<byte, bytes> = []
  }
}
