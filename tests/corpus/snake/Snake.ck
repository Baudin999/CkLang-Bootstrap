// Snake — the board vocabulary: what a cell, a snake, and a whole game frame
// are, plus the two wire-shaped messages that cross the network edge. Pure
// data, no behaviour — the shared seam World.ck, Rules.ck, NetCap.ck, and
// SocketNet.ck all speak. The domain-only split mirrors todo/Todo.ck: the types
// live here, the policy and the actors live elsewhere.
//
// Every construct is traceable to the design docs (cited inline); this file
// invents nothing. It is reference material, not a parser fixture.

mod Snake

/// A single grid cell. `composes Equals` so collision tests can compare cells
/// by value (docs/traits.md · derivable `Equals`).
record Pos composes Equals {
  x: i64,
  y: i64,
}

/// The four heading directions. `data` is or-union sugar (five-keyword carve-up);
/// variants stay namespaced — `Dir::Up` (type_model · "variants stay namespaced").
data Dir composes Equals {
  Up,
  Down,
  Left,
  Right,
}

/// One player's snake. `body` is head-first — `body[0]` is the head — and bounded
/// (bounded_collections · every collection carries a max size): a snake can never
/// outgrow the board, and 256 is the demo cap.
record Player composes Equals {
  id:    i64,
  body:  List<Pos, 256>,
  dir:   Dir,
  alive: Bool,
  score: i64,
}

/// The whole game state for one tick: the grid bounds, up to 100 snakes (the
/// North-Star arena size — north_star_mmo_snake), and the food cells on the board.
record Board composes Equals {
  w:       i64,
  h:       i64,
  players: List<Player, 100>,
  food:    List<Pos, 64>,
}

/// A client -> server request. `Turn` carries the player id and the requested
/// heading; the server validates it (a 180-degree reversal is rejected as a cheat).
data Intent composes Equals {
  Join(i64),
  Turn(i64, Dir),
  Leave(i64),
}

/// A server -> client snapshot: the tick number and the board after it. What
/// `NetCap::broadcast` pushes to every client each tick.
record Frame composes Equals {
  tick:  i64,
  board: Board,
}

/// The two ways a request is refused. `composes Error` (type_model · "`Error` is
/// a trait"): each variant carries the machine payload it needs, and the
/// human-readable explanation rides the inherited `hint` — the error
/// constructor's trailing argument, exactly as in calc/Calc.ck's `CalcErr`.
data GameErr composes Error {
  Full,
  IllegalMove(i64),
}
