mod Worker

record Ping {
  n: Int,
}

// A registering actor: two declared instances, each a field of the program plex.
actor Worker {
  let mut n: Int = 0;

  fn spawn() -> Unit {
    stop();
  }

  fn receive<Ping>(m: Ping) -> Unit {
    n with mut (n + m.n);
  }
}
