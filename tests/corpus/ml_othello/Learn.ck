// Learn — the implementation of the integer learner and of the transfer
// experiment. The closed-form argument is in `Learn.ckh`; this file is the
// arithmetic that realises it, and it is written so that every constant the
// header prints is reproduced by a loop rather than restated as a literal.
//
// THREE SHAPES, AND ONLY THREE. A MODEL is a `List<Int, 64>` — one weight per
// square. A BLOCK is a `List<Int, 16>` — the two long diagonals, disjoint on an
// even board. A CURVE is a `List<Int, 9>` — the loss before each of the 8 passes
// plus the loss after the last. Nothing here is a `Region`, a `Tensor`, a slice
// or an address; every one of those bounds is a square count, a diagonal length
// or a pass count, and every one of them is in the header's ledger.
//
// THE UPDATE, ONCE. `w[i] := w[i] - half_away(forward(i, w) - t[i])`. The forward
// value is read through `Othello::evaluate` on `Othello::probe(i)`, so the
// learner's forward pass IS the game's evaluation function rather than a second
// implementation of it — and because the probe is one-hot, that value is `w[i]`,
// which is what decouples the 64 coordinates and makes the per-coordinate ladder
// argument valid. The update is a shift and a subtraction: no divide, no
// learning-rate constant to justify, nothing to tune.
//
// WHY `half_away` AND NOT `>> 1`. Arithmetic shift floors toward -inf, so the
// naive step `e - (e >> 1)` lands exactly on a NEGATIVE residual and stalls at
// +1 on a positive one. `tensor_train` gets away with the naive step because its
// one residual is negative; this app carries both signs on 64 coordinates and
// cannot. `floor_step` is kept beside `away_step` precisely so `Probes.ck` can
// assert the difference instead of the header merely claiming it.
//
// EVERY SWEEP IS A `while<N>` WITH A `let mut` ACCUMULATOR, for the same reason
// as in `Othello`: a `rec<65>` pass would hold 65 live frames each carrying a
// 512-byte model. Every list write goes through an annotated `let` slot, because
// the concatenation's computed bound is wider than the declared one and only the
// `let` annotation narrows it (`trap.md` finding 2).
//
// NO float, NO `/`, NO `%`, NO softmax, NO exp, NO `Floor`, NO `Alloc`, NO
// `Region`.

mod Learn

// ── the numerics ─────────────────────────────────────────────────────────────

fn shr_tz(v: Int) -> Int =
  match v >= 0 {
    true  -> v >> 1,
    false -> 0 - ((0 - v) >> 1)
  }

fn sgn(v: Int) -> Int =
  match v > 0 {
    true  -> 1,
    false -> match v < 0 {
      true  -> -1,
      false -> 0
    }
  }

fn half_away(e: Int) -> Int = shr_tz(e + sgn(e))

fn away_step(e: Int) -> Int = e - half_away(e)

fn floor_step(e: Int) -> Int = e - (e >> 1)

fn residual_after(e: Int, k: Int) -> Int = {
  let mut r: Int = e;
  let mut j: Int = 0;
  while<8> j < k {
    r with mut away_step(r);
    j with mut j + 1;
  }
  r
}

fn passes() -> Int = 8

// ── forward, loss, training ──────────────────────────────────────────────────

fn forward(i: Int, w: List<Int, 64>) -> Int =
  Othello::evaluate(Othello::probe(i), Othello::black(), w)

fn loss(w: List<Int, 64>, t: List<Int, 64>) -> Int = {
  let mut acc: Int = 0;
  let mut i: Int = 0;
  while<64> i < 64 {
    let e: Int = forward(i, w) - t[i];
    acc with mut acc + (e * e);
    i with mut i + 1;
  }
  acc
}

fn pass_once(w: List<Int, 64>, t: List<Int, 64>) -> List<Int, 64> = {
  let mut acc: List<Int, 64> = w;
  let mut i: Int = 0;
  while<64> i < 64 {
    let e: Int = forward(i, acc) - t[i];
    let next: List<Int, 64> = Othello::set_at(acc, i, acc[i] - half_away(e));
    acc with mut next;
    i with mut i + 1;
  }
  acc
}

fn train(w: List<Int, 64>, t: List<Int, 64>, n: Int) -> List<Int, 64> = {
  let mut acc: List<Int, 64> = w;
  let mut k: Int = 0;
  while<8> k < n {
    let next: List<Int, 64> = pass_once(acc, t);
    acc with mut next;
    k with mut k + 1;
  }
  acc
}

fn curve(w0: List<Int, 64>, t: List<Int, 64>) -> List<Int, 9> = {
  let mut w: List<Int, 64> = w0;
  let mut cs: List<Int, 9> = []::List<Int, 9>;
  let mut k: Int = 0;
  while<8> k < 8 {
    let grown: List<Int, 9> = cs ++ [loss(w, t)];
    cs with mut grown;
    let stepped: List<Int, 64> = pass_once(w, t);
    w with mut stepped;
    k with mut k + 1;
  }
  let done: List<Int, 9> = cs ++ [loss(w, t)];
  done
}

// ── the block ────────────────────────────────────────────────────────────────

fn extract_diag(w: List<Int, 64>) -> List<Int, 16> = {
  let mut acc: List<Int, 16> = []::List<Int, 16>;
  let mut k: Int = 0;
  while<16> k < 16 {
    let grown: List<Int, 16> = acc ++ [w[Othello::diag_index(k)]];
    acc with mut grown;
    k with mut k + 1;
  }
  acc
}

fn inject_diag(w: List<Int, 64>, blk: List<Int, 16>) -> List<Int, 64> = {
  let mut acc: List<Int, 64> = w;
  let mut k: Int = 0;
  while<16> k < 16 {
    let next: List<Int, 64> = Othello::set_at(acc, Othello::diag_index(k), blk[k]);
    acc with mut next;
    k with mut k + 1;
  }
  acc
}

fn double_block(blk: List<Int, 16>) -> List<Int, 16> = {
  let mut acc: List<Int, 16> = []::List<Int, 16>;
  let mut k: Int = 0;
  while<16> k < 16 {
    let grown: List<Int, 16> = acc ++ [blk[k] * 2];
    acc with mut grown;
    k with mut k + 1;
  }
  acc
}

fn negate_block(blk: List<Int, 16>) -> List<Int, 16> = {
  let mut acc: List<Int, 16> = []::List<Int, 16>;
  let mut k: Int = 0;
  while<16> k < 16 {
    let grown: List<Int, 16> = acc ++ [0 - blk[k]];
    acc with mut grown;
    k with mut k + 1;
  }
  acc
}

fn diag_target(v: List<Int, 64>) -> List<Int, 64> =
  inject_diag(Othello::zeros(), double_block(extract_diag(v)))

// ── the witnesses ────────────────────────────────────────────────────────────

fn block_matches(blk: List<Int, 16>, w: List<Int, 64>) -> Int = {
  let mut n: Int = 0;
  let mut k: Int = 0;
  while<16> k < 16 {
    match blk[k] == w[Othello::diag_index(k)] {
      true  -> n with mut n + 1,
      false -> n with mut n
    }
    k with mut k + 1;
  }
  n
}

fn blocks_match(a: List<Int, 16>, b: List<Int, 16>) -> Int = {
  let mut n: Int = 0;
  let mut k: Int = 0;
  while<16> k < 16 {
    match a[k] == b[k] {
      true  -> n with mut n + 1,
      false -> n with mut n
    }
    k with mut k + 1;
  }
  n
}

fn off_diag_zeros(w: List<Int, 64>) -> Int = {
  let mut n: Int = 0;
  let mut i: Int = 0;
  while<64> i < 64 {
    match Othello::in_diag(i) {
      true  -> n with mut n,
      false -> match w[i] == 0 {
        true  -> n with mut n + 1,
        false -> n with mut n
      }
    }
    i with mut i + 1;
  }
  n
}

fn strictly_decreasing(c: List<Int, 9>, n: Int) -> Int = {
  let mut m: Int = 0;
  let mut k: Int = 0;
  while<8> k < n {
    match c[k] > c[k + 1] {
      true  -> m with mut m + 1,
      false -> m with mut m
    }
    k with mut k + 1;
  }
  m
}

fn dominates(lo: List<Int, 9>, hi: List<Int, 9>, n: Int) -> Int = {
  let mut m: Int = 0;
  let mut k: Int = 0;
  while<9> k < n {
    match lo[k] < hi[k] {
      true  -> m with mut m + 1,
      false -> m with mut m
    }
    k with mut k + 1;
  }
  m
}

fn shifted_equal(a: List<Int, 9>, b: List<Int, 9>, n: Int) -> Int = {
  let mut m: Int = 0;
  let mut k: Int = 1;
  while<8> k <= n {
    match a[k] == b[k - 1] {
      true  -> m with mut m + 1,
      false -> m with mut m
    }
    k with mut k + 1;
  }
  m
}
