// NetCap — impl: the self-specifying `effect NetCap` and its bundled test mock.
// The module prose lives in NetCap.ckh; the types it moves (`Frame`, `Intent`) are
// in Snake.ck. Rowless: the capability IS the effect, the sink lives in the
// provider (SocketNet for production, the mock below for tests).

mod NetCap

effect NetCap {
  /// <summary>Push this tick's board snapshot to every connected client.</summary>
  fn broadcast(frame: Snake::Frame) -> Unit

  /// <summary>Every client intent received since the last drain — a bounded batch
  /// (the 100-client arena).</summary>
  fn intents() -> List<Snake::Intent, 100>

  test {
    // In-memory capture: `frames` is every board pushed out, `pending` is the
    // intents staged by `client_sends`. Reading `frames` back is how a test
    // asserts what the server broadcast — no faked work.
    state {
      frames:  List<Snake::Frame, 64>   = [],
      pending: List<Snake::Intent, 100> = [],
    }

    // There is no bare `=` reassignment in CkLang, by design (docs/actors.md:
    // "mut … with mutates a uniq binding in place … everything else is imm").
    // A mock's `state { }` is `uniq`, so its list fields grow and empty through
    // the in-place list ops, the same way corpus/mock_mutate's do.
    fn broadcast(frame: Snake::Frame) -> Unit {
      frames.append(frame)
    }

    fn intents() -> List<Snake::Intent, 100> {
      let batch = pending;
      pending.clear();
      batch
    }

    // Seed helper: stage a client's intent for the next `intents` drain
    // (seed_keyword — setup only, not an operation of the effect).
    seed fn client_sends(intent: Snake::Intent) -> Unit {
      pending.append(intent)
    }
  }
}
