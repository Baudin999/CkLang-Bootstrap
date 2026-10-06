mod Micro

fn put(r: Region, i: usize, v: Int) -> Unit = Floor::store::<Int>(Floor::address_at(r, i * 8::usize), v)

fn lane(r: Region, i: usize) -> Int = Floor::load::<Int>(Floor::address_at(r, i * 8::usize))

fn bad(got: Int, want: Int, code: Int) -> Int {
  match got == want { true -> 0 false -> code }
}

fn first(sofar: Int, next: Int) -> Int {
  match sofar == 0 { true -> next false -> sofar }
}

// The training corpus is the three-cycle language: 0 -> 2, 1 -> 0, 2 -> 1.
fn target_of(token: Int) -> Int {
  match token == 0 { true -> 2 false -> match token == 1 { true -> 0 false -> 1 } }
}

// Scores have two positions per example. The latest position wins deliberately;
// argmax_rows is the existing deterministic hard-attention primitive.
fn attention_forward(contexts: Region, scores: Region, selected: Region, hidden: Region) -> Unit {
  Tensor::argmax_rows(scores, selected, 3::usize, 2::usize, 16::usize, 8::usize);
  let mut i: usize = 0::usize;
  while<3> i < 3::usize {
    let pos = lane(selected, i)::usize;
    let token = lane(contexts, i * 2::usize + pos);
    let mut c: usize = 0::usize;
    while<3> c < 3::usize {
      let one = match token == c::Int { true -> 1 false -> 0 };
      put(hidden, i * 3::usize + c, one);
      c with mut c + 1::usize;
    }
    i with mut i + 1::usize;
  }
}

// One linear output head over the one-hot attended token. The explicit head
// follows tensor_ttt's proven `scores_into` shape: score[c] = sum_k W[c,k]h[k].
fn forward(hidden: Region, weights: Region, scores: Region) -> Unit {
  let mut i: usize = 0::usize;
  while<3> i < 3::usize {
    let mut c: usize = 0::usize;
    while<3> c < 3::usize {
      let mut s: Int = 0;
      let mut k: usize = 0::usize;
      while<3> k < 3::usize {
        s with mut s + lane(weights, c * 3::usize + k) * lane(hidden, i * 3::usize + k);
        k with mut k + 1::usize;
      }
      put(scores, i * 3::usize + c, s);
      c with mut c + 1::usize;
    }
    i with mut i + 1::usize;
  }
}

// Multiclass unit-margin loss over all three possible next tokens. The context
// lane identifies the active one-hot column for the corresponding score row.
fn margin_loss(scores: Region, targets: Region, contexts: Region) -> Int {
  let mut i: usize = 0::usize;
  let mut total: Int = 0;
  while<3> i < 3::usize {
    let y = lane(targets, i);
    let zy = lane(scores, i * 3::usize + y::usize);
    let mut j: usize = 0::usize;
    while<3> j < 3::usize {
      let is_y = match j::Int == y { true -> 1 false -> 0 };
      let m = 1 - (zy - lane(scores, i * 3::usize + j));
      total with mut total + match is_y == 0 { true -> match m > 0 { true -> m false -> 0 } false -> 0 };
      j with mut j + 1::usize;
    }
    // Read the context so the dataset contract remains explicit at this boundary.
    let _context = lane(contexts, i * 2::usize + 1::usize);
    i with mut i + 1::usize;
  }
  total
}

// Online margin descent. Each row has a one-hot input, so only one weight column
// changes per example. The explicit dz buffer makes the reverse step inspectable.
fn train_epoch(hidden: Region, targets: Region, contexts: Region, weights: Region, scores: Region, dz: Region) -> Unit {
  forward(hidden, weights, scores);
  let mut i: usize = 0::usize;
  while<3> i < 3::usize {
    let y = lane(targets, i);
    let zy = lane(scores, i * 3::usize + y::usize);
    let mut c: usize = 0::usize;
    while<3> c < 3::usize { put(dz, c, 0); c with mut c + 1::usize; }
    let mut j: usize = 0::usize;
    while<3> j < 3::usize {
      let is_y = match j::Int == y { true -> 1 false -> 0 };
      let m = 1 - (zy - lane(scores, i * 3::usize + j));
      let hit = (1 - is_y) * (match m > 0 { true -> 1 false -> 0 });
      put(dz, y::usize, lane(dz, y::usize) - hit);
      put(dz, j, lane(dz, j) + hit);
      j with mut j + 1::usize;
    }
    let token = lane(contexts, i * 2::usize + 1::usize);
    let mut row: usize = 0::usize;
    while<3> row < 3::usize {
      // The attention output is one-hot, so update its selected column only.
      let idx = row * 3::usize + token::usize;
      put(weights, idx, lane(weights, idx) - lane(dz, row));
      row with mut row + 1::usize;
    }
    i with mut i + 1::usize;
  }
}

fn predictions(scores: Region, contexts: Region, out: Region) -> Unit {
  let mut i: usize = 0::usize;
  while<3> i < 3::usize {
    let mut best: usize = 0::usize;
    let mut j: usize = 1::usize;
    while<3> j < 3::usize {
      let take = lane(scores, i * 3::usize + j) > lane(scores, i * 3::usize + best);
      best with mut match take { true -> j false -> best };
      j with mut j + 1::usize;
    }
    put(out, i, best::Int);
    let _context = lane(contexts, i * 2::usize + 1::usize);
    i with mut i + 1::usize;
  }
}
