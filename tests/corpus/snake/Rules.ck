// Rules — the bodies for the pure ruleset declared in Rules.ckh. Structural,
// total functions over `Snake::Board`. The only collection op not yet in the
// established List surface is `drop_last` (drop the tail cell), flagged
// PROVISIONAL the same way route/Parser.ck flags `String.chars` and todo/ flags
// the pending Map/List ops — it is in the sketched List spec (bounded_collections),
// not invented here.

mod Rules

// --- One snake's step -----------------------------------------------------
//
// The head is `body[0]`; a step prepends the new head and, unless the snake ate,
// drops the tail (`drop_last`, PROVISIONAL). Death is NOT decided here —
// `dead_after` needs every snake's post-move body, so `step` runs this over all
// snakes first, then does the death pass.
fn advance(p: Snake::Player, board: Snake::Board) -> Snake::Player {
  match p.alive {
    false -> p
    true  -> {
      let next_head = head_after(p);
      let ate       = board.food.filter((c: Snake::Pos) => c == next_head).len() > 0;
      let grown     = [next_head] + p.body;
      let body      = match ate {
        true  -> grown
        false -> grown.drop_last()
      };
      p with {
        body:  body,
        score: match ate { true -> p.score + 1  false -> p.score },
      }
    }
  }
}

// The next head cell for `p`'s current heading. One cell, no wrap — leaving the
// board is death, decided by `in_bounds` in `dead_after`.
fn head_after(p: Snake::Player) -> Snake::Pos {
  let h = p.body[0];
  match p.dir {
    Snake::Dir::Up    -> Snake::Pos { x: h.x,     y: h.y - 1 }
    Snake::Dir::Down  -> Snake::Pos { x: h.x,     y: h.y + 1 }
    Snake::Dir::Left  -> Snake::Pos { x: h.x - 1, y: h.y     }
    Snake::Dir::Right -> Snake::Pos { x: h.x + 1, y: h.y     }
  }
}

fn in_bounds(board: Snake::Board, at: Snake::Pos) -> Bool {
  ((at.x >= 0 && at.x < board.w) && at.y >= 0) && at.y < board.h
}

// A snake is dead after moving if its head left the board, hit its OWN body
// (the head cell appears more than once in its body), or hit another living
// snake's body. Three plain predicates over the moved board — no half-updated
// state, no threshold arithmetic.
fn dead_after(board: Snake::Board, p: Snake::Player) -> Bool {
  let head     = p.body[0];
  let off_grid = in_bounds(board, head) == false;
  let self_hit = p.body.filter((c: Snake::Pos) => c == head).len() > 1;
  let other_hit = board.players
    .filter((q: Snake::Player) => q.alive)
    .filter((q: Snake::Player) => q.id != p.id)
    .filter((q: Snake::Player) => q.body.filter((c: Snake::Pos) => c == head).len() > 0)
    .len() > 0;
  (off_grid || self_hit) || other_hit
}

// The public step: advance all, then kill the doomed. Two passes so collisions
// see every snake's moved body, never a half-updated board.
fn step(board: Snake::Board) -> Snake::Board {
  let moved = board.players.map((p: Snake::Player) => advance(p, board));
  let after = board with { players: moved };
  let alive = moved.map((p: Snake::Player) => match dead_after(after, p) {
    true  -> p with { alive: false }
    false -> p
  });
  after with { players: alive }
}

// --- Joining, turning, leaving --------------------------------------------

fn spawn_snake(id: i64, board: Snake::Board) -> Snake::Player {
  // A deterministic start slot from the id keeps two joiners from overlapping at
  // spawn without any RNG (no_gc · determinism).
  let x = (id * 3) % board.w;
  let y = (id * 5) % board.h;
  Snake::Player {
    id:    id,
    body:  [Snake::Pos { x: x, y: y }],
    dir:   Snake::Dir::Right,
    alive: true,
    score: 0,
  }
}

fn join(board: Snake::Board, id: i64) -> Snake::Board or Snake::GameErr {
  match board.players.len() < 100 {
    true  -> board with { players: board.players + [spawn_snake(id, board)] }
    false -> Snake::GameErr::Full("the arena holds at most 100 players")
  }
}

fn is_reverse(a: Snake::Dir, b: Snake::Dir) -> Bool {
  match a {
    Snake::Dir::Up    -> b == Snake::Dir::Down
    Snake::Dir::Down  -> b == Snake::Dir::Up
    Snake::Dir::Left  -> b == Snake::Dir::Right
    Snake::Dir::Right -> b == Snake::Dir::Left
  }
}

fn legal_turn(board: Snake::Board, id: i64, dir: Snake::Dir) -> Bool {
  // No living snake with this id is currently heading the opposite way.
  board.players
    .filter((p: Snake::Player) => p.id == id)
    .filter((p: Snake::Player) => is_reverse(p.dir, dir))
    .len() == 0
}

fn apply_turn(board: Snake::Board, id: i64, dir: Snake::Dir) -> Snake::Board {
  board with {
    players: board.players.map((p: Snake::Player) => match p.id == id {
      true  -> p with { dir: dir }
      false -> p
    }),
  }
}

fn leave(board: Snake::Board, id: i64) -> Snake::Board {
  board with {
    players: board.players.filter((p: Snake::Player) => p.id != id),
  }
}
