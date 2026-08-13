// Othello — the implementation of the rules and of the weighted evaluation.
// Everything the header does not name is PRIVATE, by location: there is no `pub`
// keyword, so `Step`, `directions`, `ray`, `flip_ray`, `code_disc`, `pass_turn`,
// `in_play` and `first_legal` are visible here and nowhere else
// (algorithms_TopoSort_trapped is the precedent for the `.ckh` / `.ck` split).
//
// THE ONE RECURSION, AND WHY IT IS THE ONLY ONE. `ray` walks one direction until
// it leaves the board, meets an empty square, or meets one of my own discs. That
// is a genuine recursion and its depth is the length of a line: an 8-line holds
// at most 6 squares strictly between two others, so the walk is <= 6 interior
// steps + the terminal square + the one off-board activation that ends it — eight
// activations, `rec<8>`, exact rather than rounded up.
//
// EVERY OTHER SWEEP IS A `while<N>` WITH A `let mut` ACCUMULATOR. `count_of`,
// `legal_count`, `evaluate`, `first_legal`, `best_move`, `from_codes` and `zeros`
// are flat walks of the 64 squares; `flips_at` and `apply_move` are flat walks of
// the 8 directions; `flip_ray` is a flat walk of the <= 6 interior squares of one
// run; `self_play` is a flat walk of the <= 122 plies. Written as recursions they
// would hold one live frame PER SQUARE, each carrying a 536-byte `Board`; written
// as loops they hold one. The bound is the same either way — the FOOTPRINT is
// not, and the footprint is what CLAUDE.md §1 asks the compiler to answer with a
// number.
//
// THE EIGHT RAYS OUT OF ONE SQUARE ARE PAIRWISE DISJOINT — two different
// directions from the same origin share no square other than the origin, and the
// origin is never on any ray. So `apply_move` may place the disc first and then
// flip the eight runs IN SEQUENCE, reading each ray off the board as it stands,
// and still land on the position simultaneous flipping would give. That is why
// there is no scratch board and no pending-flips list anywhere in this file.
//
// THE CELL WRITE. `set_at` and `set_cell` are the same law twice — over
// `List<Int, 64>` and over `List<Disc, 64>` — and both go through an annotated
// `let` slot, because the concatenation's computed bound is 64 + bucket(1) + 64 =
// 130 and only the `let` annotation narrows it back to 64. Returning the concat
// directly, or pinning it with the `::List<T, 64>` turbofish, is `E0722`
// (`trap.md` finding 2). The list surface itself — `take`, `drop`, `++` — is
// values.md's; it resolves for a user `data` element type exactly as it does for
// `Int`.
//
// NO `/`, NO `%`, NO FLOAT, NO `Floor`, NO `Alloc`, NO `Region`. `row_of` is
// `i >> 3` and `col_of` is `i & 7`; 8 is 2^3, so those are not approximations of
// the divide and the modulo, they ARE them (operators.md · the shift ISTs).

mod Othello

// ── discs ────────────────────────────────────────────────────────────────────

fn same(a: Disc, b: Disc) -> Bool =
  match a {
    Disc::Empty -> match b { Disc::Empty -> true, _ -> false },
    Disc::Black -> match b { Disc::Black -> true, _ -> false },
    Disc::White -> match b { Disc::White -> true, _ -> false }
  }

fn black() -> Disc = Disc::Black

fn white() -> Disc = Disc::White

fn empty() -> Disc = Disc::Empty

fn opposite(d: Disc) -> Disc =
  match d {
    Disc::Black -> Disc::White,
    Disc::White -> Disc::Black,
    Disc::Empty -> Disc::Empty
  }

// ── geometry ─────────────────────────────────────────────────────────────────

fn idx(r: Int, c: Int) -> Int = (r * 8) + c

fn row_of(i: Int) -> Int = i >> 3

fn col_of(i: Int) -> Int = i & 7

fn on_board(r: Int, c: Int) -> Bool =
  ((r >= 0) && (r <= 7)) && ((c >= 0) && (c <= 7))

fn diag_index(k: Int) -> Int =
  match k < 8 {
    true  -> k * 9,
    false -> ((k - 8) * 7) + 7
  }

fn in_diag(i: Int) -> Bool = {
  let mut found: Bool = false;
  let mut k: Int = 0;
  while<16> k < 16 {
    match diag_index(k) == i {
      true  -> found with mut true,
      false -> found with mut found
    }
    k with mut k + 1;
  }
  found
}

// The disjointness of the two long diagonals, COMPUTED: count the ordered pairs
// `j < k` that name the same square. Zero is the proof that the block is exactly
// 16 weights and not fewer.
fn diag_collisions() -> Int = {
  let mut c: Int = 0;
  let mut j: Int = 0;
  while<16> j < 16 {
    let mut k: Int = j + 1;
    while<16> k < 16 {
      match diag_index(j) == diag_index(k) {
        true  -> c with mut c + 1,
        false -> c with mut c
      }
      k with mut k + 1;
    }
    j with mut j + 1;
  }
  c
}

// ── the bounded-list write, twice ────────────────────────────────────────────

fn zeros() -> List<Int, 64> = {
  let mut acc: List<Int, 64> = []::List<Int, 64>;
  let mut i: Int = 0;
  while<64> i < 64 {
    let grown: List<Int, 64> = acc ++ [0];
    acc with mut grown;
    i with mut i + 1;
  }
  acc
}

fn set_at(xs: List<Int, 64>, i: Int, v: Int) -> List<Int, 64> = {
  let joined: List<Int, 64> = (xs.take(i::usize) ++ [v]) ++ xs.drop((i + 1)::usize);
  joined
}

fn set_cell(b: Board, i: Int, d: Disc) -> Board = {
  let joined: List<Disc, 64> = (b.cells.take(i::usize) ++ [d]) ++ b.cells.drop((i + 1)::usize);
  b with { cells: joined }
}

// ── boards ───────────────────────────────────────────────────────────────────

// The one place a square CODE becomes a variant. Anything not 1 or 2 is empty,
// so the doorway is total and needs no failure lane.
fn code_disc(c: Int) -> Disc =
  match c == 1 {
    true  -> Disc::Black,
    false -> match c == 2 {
      true  -> Disc::White,
      false -> Disc::Empty
    }
  }

fn from_codes(codes: List<Int, 64>) -> Board = {
  let mut acc: List<Disc, 64> = []::List<Disc, 64>;
  let mut i: Int = 0;
  while<64> i < 64 {
    let grown: List<Disc, 64> = acc ++ [code_disc(codes[i])];
    acc with mut grown;
    i with mut i + 1;
  }
  Board { cells: acc, turn: Disc::Black }
}

// The standard opening: White on d4 (27) and e5 (36), Black on e4 (28) and
// d5 (35), Black to move. Built through `set_at` on `zeros()`, so the four
// squares are named once each rather than hidden in a 64-element literal.
fn start() -> Board = {
  let c1: List<Int, 64> = set_at(zeros(), 27, 2);
  let c2: List<Int, 64> = set_at(c1, 28, 1);
  let c3: List<Int, 64> = set_at(c2, 35, 1);
  let c4: List<Int, 64> = set_at(c3, 36, 2);
  from_codes(c4)
}

fn probe(i: Int) -> Board = from_codes(set_at(zeros(), i, 1))

fn at(b: Board, i: Int) -> Disc = b.cells[i]

fn count_of(b: Board, who: Disc) -> Int = {
  let mut n: Int = 0;
  let mut i: Int = 0;
  while<64> i < 64 {
    match same(b.cells[i], who) {
      true  -> n with mut n + 1,
      false -> n with mut n
    }
    i with mut i + 1;
  }
  n
}

// ── the bracket rule ─────────────────────────────────────────────────────────

// The 3 x 3 neighbourhood minus its centre — eight directions, derived, not
// chosen.
fn directions() -> List<Step, 8> =
  [
    Step { dr: -1, dc: -1 }, Step { dr: -1, dc: 0 }, Step { dr: -1, dc: 1 },
    Step { dr:  0, dc: -1 },                         Step { dr:  0, dc: 1 },
    Step { dr:  1, dc: -1 }, Step { dr:  1, dc: 0 }, Step { dr:  1, dc: 1 }
  ]::List<Step, 8>

// One of the eight directions. Private: the caller never has to know the board
// has a neighbourhood, only that a move flips a number of discs.
record Step {
  dr: Int,
  dc: Int
}

// How many opponent discs does the ray from `(r, c)` in direction `s` bracket?
// Zero when the ray runs off the board, meets an empty square, or meets one of
// `me` with nothing between. `seen` counts the run walked so far, so the answer
// is returned at the terminal square rather than unwound.
fn rec<8> ray(b: Board, r: Int, c: Int, s: Step, me: Disc, seen: Int) -> Int =
  match on_board(r, c) {
    false -> 0,
    true -> match b.cells[idx(r, c)] {
      Disc::Empty -> 0,
      d -> match same(d, me) {
        true  -> seen,
        false -> ray(b, r + s.dr, c + s.dc, s, me, seen + 1)
      }
    }
  }

fn flips_at(b: Board, i: Int, me: Disc) -> Int = {
  let ds: List<Step, 8> = directions();
  let r: Int = row_of(i);
  let c: Int = col_of(i);
  let mut acc: Int = 0;
  let mut k: Int = 0;
  while<8> k < 8 {
    let s: Step = ds[k];
    acc with mut acc + ray(b, r + s.dr, c + s.dc, s, me, 0);
    k with mut k + 1;
  }
  acc
}

fn is_legal(b: Board, i: Int, me: Disc) -> Bool =
  match same(b.cells[i], Disc::Empty) {
    true  -> flips_at(b, i, me) > 0,
    false -> false
  }

fn legal_count(b: Board, me: Disc) -> Int = {
  let mut n: Int = 0;
  let mut i: Int = 0;
  while<64> i < 64 {
    match is_legal(b, i, me) {
      true  -> n with mut n + 1,
      false -> n with mut n
    }
    i with mut i + 1;
  }
  n
}

// Flip the bracketed run out of `i` in direction `s`. The run's LENGTH is read
// off the board first, so the walk that rewrites it is a flat `while<6>` over an
// already-known count rather than a second search.
fn flip_ray(b: Board, i: Int, s: Step, me: Disc) -> Board = {
  let r: Int = row_of(i);
  let c: Int = col_of(i);
  let n: Int = ray(b, r + s.dr, c + s.dc, s, me, 0);
  let mut acc: Board = b;
  let mut k: Int = 0;
  while<6> k < n {
    let j: Int = idx(r + (s.dr * (k + 1)), c + (s.dc * (k + 1)));
    let next: Board = set_cell(acc, j, me);
    acc with mut next;
    k with mut k + 1;
  }
  acc
}

fn apply_move(b: Board, i: Int, me: Disc) -> Board = {
  let ds: List<Step, 8> = directions();
  let mut acc: Board = set_cell(b, i, me);
  let mut k: Int = 0;
  while<8> k < 8 {
    let next: Board = flip_ray(acc, i, ds[k], me);
    acc with mut next;
    k with mut k + 1;
  }
  acc with { turn: opposite(me) }
}

fn must_pass(b: Board, me: Disc) -> Bool = legal_count(b, me) == 0

fn is_over(b: Board) -> Bool = must_pass(b, Disc::Black) && must_pass(b, Disc::White)

// ── the weighted evaluation ──────────────────────────────────────────────────

// Log-quantised: every entry is +/- a power of two. That is what makes the
// residual a power of two at every step of training, hence the halving ladder
// exact and the loss curve a closed form (see `Learn`).
fn value_table() -> List<Int, 64> =
  [
     64, -32,   8,   4,   4,   8, -32,  64,
    -32, -64,  -2,  -2,  -2,  -2, -64, -32,
      8,  -2,   2,   1,   1,   2,  -2,   8,
      4,  -2,   1,   1,   1,   1,  -2,   4,
      4,  -2,   1,   1,   1,   1,  -2,   4,
      8,  -2,   2,   1,   1,   2,  -2,   8,
    -32, -64,  -2,  -2,  -2,  -2, -64, -32,
     64, -32,   8,   4,   4,   8, -32,  64
  ]::List<Int, 64>

fn evaluate(b: Board, me: Disc, w: List<Int, 64>) -> Int = {
  let you: Disc = opposite(me);
  let mut acc: Int = 0;
  let mut i: Int = 0;
  while<64> i < 64 {
    match same(b.cells[i], me) {
      true  -> acc with mut acc + w[i],
      false -> match same(b.cells[i], you) {
        true  -> acc with mut acc - w[i],
        false -> acc with mut acc
      }
    }
    i with mut i + 1;
  }
  acc
}

// The lowest-indexed legal square, or -1. It seeds `best_move`'s incumbent, so
// the argmax never needs a "minus infinity" sentinel — which would be a magic
// constant, and magic constants prove nothing.
fn first_legal(b: Board, me: Disc) -> Int = {
  let mut found: Int = -1;
  let mut i: Int = 0;
  while<64> i < 64 {
    match (found < 0) && is_legal(b, i, me) {
      true  -> found with mut i,
      false -> found with mut found
    }
    i with mut i + 1;
  }
  found
}

fn best_move(b: Board, me: Disc, w: List<Int, 64>) -> Int = {
  let f: Int = first_legal(b, me);
  match f < 0 {
    true -> -1,
    false -> {
      let mut best_i: Int = f;
      let mut best_v: Int = evaluate(apply_move(b, f, me), me, w);
      let mut i: Int = f + 1;
      while<64> i < 64 {
        match is_legal(b, i, me) {
          true -> {
            let v: Int = evaluate(apply_move(b, i, me), me, w);
            match v > best_v {
              true  -> {
                best_i with mut i;
                best_v with mut v;
              },
              false -> best_i with mut best_i
            }
          },
          false -> best_i with mut best_i
        }
        i with mut i + 1;
      }
      best_i
    }
  }
}

fn pass_turn(b: Board) -> Board = b with { turn: opposite(b.turn) }

fn in_play(b: Board) -> Bool =
  match is_over(b) {
    true  -> false,
    false -> true
  }

fn self_play(b: Board, w: List<Int, 64>) -> Board = {
  let mut cur: Board = b;
  let mut k: Int = 0;
  while<122> in_play(cur) {
    let mv: Int = best_move(cur, cur.turn, w);
    let next: Board = match mv < 0 {
      true  -> pass_turn(cur),
      false -> apply_move(cur, mv, cur.turn)
    };
    cur with mut next;
    k with mut k + 1;
  }
  cur
}
