// Grand — the grandchild. Nothing about it differs from a child: it registers
// its own tick in its own `ck_start` and drains its own mailbox.

mod Grand

record Go2 {}

actor Grand {

  fn spawn() effect Log -> Unit {
    Log::info("grand spawned\n");
  }

  fn receive<Go2>(m: Go2) effect Log -> Unit {
    Log::info("grand dispatched\n");
    stop();
  }
}
