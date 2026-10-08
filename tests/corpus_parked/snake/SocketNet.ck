// SocketNet — the production `NetCap` provider, implemented OVER the lower
// `Socket` transport. It keeps the connected-client roster, so it is an `actor`
// provider (like todo_effect/TodoMem), not a bodiless `mod` provider (effects.md
// · "Module providers vs actor providers"). Being the only `provides NetCap` in
// the build, `NetCap` resolves to it with no config line (provider_binding_config
// · one impl -> use it).
//
// `Frame` <-> `Bytes` is the wire codec. Serialising a typed value for a
// NON-CkLang peer is the runtime's job (send_is_serialize), so `Wire::encode` /
// `Wire::decode` are PROVISIONAL here — the codec module is unbuilt, flagged the
// same way route/ flags `String.chars`. Roster de-duplication is likewise elided
// (a real impl learns clients from the transport's connect events); the point of
// the file is the NetCap-over-Socket LAYERING, not the bookkeeping.

mod SocketNet

actor SocketNet provides NetCap {
  // An actor's persistent state IS its actor-scope `let mut` bindings — there is
  // no separate `state { }` construct on an actor (plan_actor_state.md §1/§2).
  // The empty list carries its pin: a bare `[]` has no element to synthesize
  // from (plan_values_02.md §2a · E0713).
  let mut clients: List<Socket::ClientId, 100> = []::<Socket::ClientId, 100>;

  // `spawn` calls `Socket::listen` directly, so it names `Socket` (effect-rows.md
  // · a row is exactly the DIRECT effects). The same holds for the two operations.
  fn spawn() effect Socket -> Unit {
    Socket::listen(9000)
  }

  fn broadcast(frame: Snake::Frame) effect Socket -> Unit {
    for c in clients {
      Socket::send(c, Wire::encode(frame))
    }
  }

  fn intents() effect Socket -> List<Snake::Intent, 100> {
    let batch = Socket::poll();
    clients with mut (clients ++ batch.map((p: Socket::Packet) => p.from));
    batch.map((p: Socket::Packet) => Wire::decode(p.bytes))
  }

  test {}
}
