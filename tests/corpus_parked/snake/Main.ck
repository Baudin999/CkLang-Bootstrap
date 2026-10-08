// Main — the snake server's entry actor and its tests. `spawn` logs one startup
// line (in the full app the tick loop is driven by a Clock actor sending
// `World::Cmd::Tick`); the behaviour worth pinning lives in the `test fn`s, which
// drive `World` through its mock and assert on the `NetCap` mock's captured frames
// and on the meta stream — the same test shape greeter/ and counter/ use.
//
// The North-Star scorecard for snake is fast / correct / observable /
// cheat-detecting (north_star_mmo_snake); the last two are what these tests
// demonstrate — `NetCap` frames are inspectable, and an illegal move surfaces on the
// meta substrate as a soft `AssertEvaluated { passed: false }`: cheat detection as
// OBSERVATION, not a crash.

mod Main

actor Main {
  fn spawn() effect Log -> Unit {
    Log::info("snake server up: World steps the board each Clock tick and broadcasts a Frame")
  }

  test {}
}

// --- A join creates a snake and broadcasts a frame -------------------------
//
// Names two mocks: `World`'s behaviour mock (`w`) and the `NetCap` mock (`n`). The
// intent is staged on the NetCap mock, one tick drains and applies it, and the board
// and captured frames are read back directly (the same direct field inspection
// greeter/ and todo/ use — effects.md · "Mocks as parameters").
test fn a_join_creates_a_snake(w: World, n: NetCap) effect Assert {
  n.client_sends(Snake::Intent::Join(1));
  w.send(World::Cmd::Tick);

  Assert::equal(w.board.players.len(), 1, "the join created exactly one snake");
  Assert::equal(w.board.players[0].id, 1, "the snake carries the joining id");
  Assert::equal(n.frames.len(), 1, "the tick broadcast exactly one frame");
}

// --- An illegal reversal is dropped and observed ---------------------------
//
// A snake spawns heading `Right`; a `Turn(.., Left)` is a 180-degree reversal, the
// one move the server rejects. It is dropped (the snake keeps its heading) and the
// rejection is a soft meta observation, matched on the stream by value.
test fn an_illegal_reversal_is_dropped_and_observed(w: World, n: NetCap, meta: MetaStream) effect Assert {
  n.client_sends(Snake::Intent::Join(7));
  w.send(World::Cmd::Tick);
  n.client_sends(Snake::Intent::Turn(7, Snake::Dir::Left));
  w.send(World::Cmd::Tick);

  Assert::equal(w.board.players[0].dir, Snake::Dir::Right, "the illegal reversal was dropped — still heading Right");
  Assert::any(
    meta.events,
    (e: MetaEvent) => e is AssertEvaluated { passed: false, .. },
    "the cheat surfaced on the meta stream as a soft, non-fatal observation",
  );
}

// --- The tick is a deterministic pure function -----------------------------
//
// `Rules::step` has no effects, so the same board yields the same next board — the
// property that makes a reported desync replayable from one captured tick
// (replay_faulty_message). Asserted by value (`Board composes Equals`).
test fn the_tick_is_deterministic() effect Assert {
  let b = Snake::Board {
    w: 8,
    h: 8,
    players: [Snake::Player { id: 1, body: [Snake::Pos { x: 2, y: 2 }], dir: Snake::Dir::Right, alive: true, score: 0 }],
    food: [],
  };
  Assert::equal(Rules::step(b), Rules::step(b), "stepping the same board twice yields the same board");
}
