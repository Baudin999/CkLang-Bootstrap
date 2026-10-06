mod Counter

record Ping { n: Int }

actor Counter {
   let mut hits: Int = 0;

   fn spawn() -> Unit {}

   fn receive<Ping>(m: Ping) -> Unit concurrency 16 {
      stop();
   }
}
