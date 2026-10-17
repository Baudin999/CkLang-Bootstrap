// World — the game-server actor: a thin mailbox around the pure `Rules`. Each
// `Cmd::Tick` (driven by a Clock actor, ~20/s, in the full app) drains the client
// intents `NetCap` has buffered, applies them, advances the board one pure
// `Rules::step`, and broadcasts the new frame. All game logic is in Rules.ck; this
// file only sequences effects — "lowering belongs to lowering, running to running"
// (split_by_responsibility).

mod World

data Cmd {
  Tick,
}

actor World {
  // An actor's persistent state IS its actor-scope `let mut` bindings — there is
  // no separate `state { }` construct on an actor (plan_actor_state.md §1/§2:
  // "a `let mut` binding lives in the allocation of its lexical scope"). Each
  // lives in the actor's region and is mutated with the one mutation operator,
  // `mut … with`; there is no bare-`=` reassignment (docs/actors.md).
  let mut board: Snake::Board = Snake::Board { w: 32, h: 32, players: []::<Snake::Player, 100>, food: []::<Snake::Pos, 64> };
  let mut tick:  i64          = 0;

  fn spawn() -> Unit {}

  // Directly calls `NetCap::intents` / `NetCap::broadcast`, so the row names
  // exactly `NetCap` (effect-rows.md · direct effects only — not `Log` or
  // `Assert`, which `apply` reaches). `apply`'s `Assert::check` is AMBIENT (never
  // written on a row — assert_meta_model) and `Rules::*` is pure, so neither adds.
  fn receive<Cmd>(msg: Cmd) effect NetCap -> Unit {
    match msg {
      Cmd::Tick -> {
        for intent in NetCap::intents() {
          mut board with apply(board, intent);
        }
        mut board with Rules::step(board);
        mut tick  with (tick + 1);
        NetCap::broadcast(Snake::Frame { tick: tick, board: board })
      }
    }
  }

  test {}
}

// Fold one client intent into the board. Both a full arena and the illegal-reversal
// cheat are NOT error paths here — they are soft meta OBSERVATIONS (`Assert::check`,
// non-fatal; assert_meta_model) that a detector actor reads off the stream while
// the tick proceeds and the bad move is dropped. Ambient `Assert`, pure `Rules` —
// no effect row.
fn apply(board: Snake::Board, intent: Snake::Intent) effect Assert -> Snake::Board {
  match intent {
    Snake::Intent::Join(id) -> match Rules::join(board, id) {
      refused: Snake::GameErr -> {
        Assert::check(false, ("arena full: join by " ++ Show::show(id)) ++ " refused");
        board
      }
      admitted: Snake::Board -> admitted
    }

    Snake::Intent::Turn(id, dir) -> match Rules::legal_turn(board, id, dir) {
      true  -> Rules::apply_turn(board, id, dir)
      false -> {
        Assert::check(false, ("player " ++ Show::show(id)) ++ " sent an illegal 180-degree reversal — dropped");
        board
      }
    }

    Snake::Intent::Leave(id) -> Rules::leave(board, id)
  }
}
