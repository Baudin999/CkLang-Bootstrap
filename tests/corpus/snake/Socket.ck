// Socket — impl: the self-specifying `effect Socket` and its in-memory test mock.
// The module prose and the supporting types (`ClientId`, `Packet`) live in
// Socket.ckh. Rowless: the capability IS the effect; the sink (a real TCP socket
// in production, the loopback queue below in tests) lives in the provider.

mod Socket

effect Socket {
  /// <summary>Begin accepting client connections on `port`.</summary>
  fn listen(port: i64) -> Unit

  /// <summary>Drain every datagram received since the last poll — a bounded batch
  /// (the 100-client arena).</summary>
  fn poll() -> List<Packet, 100>

  /// <summary>Push `bytes` to one connected client.</summary>
  fn send(to: ClientId, bytes: Bytes<1024>) -> Unit

  /// <summary>Drop a client's connection.</summary>
  fn close(to: ClientId) -> Unit

  test {
    // An in-memory loopback: `inbox` is what clients have "sent" (staged by the
    // `deliver` seed helper), `sent` records what the server pushed back. Real
    // queues, no kernel — the mock invents no work.
    state {
      inbox: List<Packet, 100> = [],
      sent:  List<Packet, 100> = [],
    }

    fn listen(port: i64) -> Unit {}

    // There is no bare `=` reassignment in CkLang, by design (docs/actors.md).
    // A mock's `state { }` is `uniq`, so its list fields grow and empty through
    // the in-place list ops, the same way corpus/mock_mutate's do.
    fn poll() -> List<Packet, 100> {
      let batch = inbox;
      inbox.clear();
      batch
    }

    fn send(to: ClientId, bytes: Bytes<1024>) -> Unit {
      sent.append(Packet { from: to, bytes: bytes })
    }

    fn close(to: ClientId) -> Unit {}

    // Seed helper: stage a datagram as if a client sent it (seed_keyword).
    seed fn deliver(packet: Packet) -> Unit {
      inbox.append(packet)
    }
  }
}
