mod Logger

record Line {
  a: Int,
  b: Int,
}

// A second registering actor, deliberately a DIFFERENT size (a wider message
// and a deeper ring), so the plex's fields cannot all share one stride.
actor Logger {
  let mut seen: Int = 0;

  fn spawn() -> Unit {
    stop();
  }

  fn receive<Line>(m: Line) -> Unit concurrency 2 {
    seen with mut (seen + m.a);
  }
}
