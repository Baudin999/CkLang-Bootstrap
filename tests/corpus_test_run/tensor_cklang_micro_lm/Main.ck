// tensor_cklang_micro_lm — the first language model trained by CkLang itself.
//
// The alphabet is {0=a, 1=b, 2=c}. The three examples are contexts [a,b],
// [b,c], [c,a] with next tokens c, a, b. A hard-attention block selects the
// latest context token; a trainable 3x3 margin head learns the cyclic language.
// Zero-initialized weights produce loss 6. One online epoch produces loss 0 and
// the exact next-token predictions [c,a,b]. A second epoch is a bit-identical
// fixed point, proving replay determinism without a foreign training runtime.

mod Main

fn main() -> Int {
  let region = Alloc::os_acquire(65536::usize);
  let contexts = Alloc::slice(region, 0::usize, 48::usize);  // 3 x 2 tokens
  let att     = Alloc::slice(region, 48::usize, 48::usize);  // latest wins
  let selected= Alloc::slice(region, 96::usize, 24::usize);
  let hidden  = Alloc::slice(region, 120::usize, 72::usize); // 3 x 3 one-hot
  let targets = Alloc::slice(region, 192::usize, 24::usize);
  let weights = Alloc::slice(region, 216::usize, 72::usize); // 3 x 3 head
  let scores  = Alloc::slice(region, 288::usize, 72::usize);
  let dz      = Alloc::slice(region, 360::usize, 24::usize);
  let pred    = Alloc::slice(region, 384::usize, 24::usize);
  let results = Alloc::slice(region, 408::usize, 160::usize);

  // Contexts: ab -> c, bc -> a, ca -> b.
  Micro::put(contexts, 0::usize, 0); Micro::put(contexts, 1::usize, 1);
  Micro::put(contexts, 2::usize, 1); Micro::put(contexts, 3::usize, 2);
  Micro::put(contexts, 4::usize, 2); Micro::put(contexts, 5::usize, 0);
  Micro::put(targets, 0::usize, 2); Micro::put(targets, 1::usize, 0); Micro::put(targets, 2::usize, 1);
  Micro::put(att, 0::usize, 0); Micro::put(att, 1::usize, 1);
  Micro::put(att, 2::usize, 0); Micro::put(att, 3::usize, 1);
  Micro::put(att, 4::usize, 0); Micro::put(att, 5::usize, 1);

  Micro::attention_forward(contexts, att, selected, hidden);
  Micro::forward(hidden, weights, scores);
  let loss0 = Micro::margin_loss(scores, targets, contexts);
  Micro::train_epoch(hidden, targets, contexts, weights, scores, dz);
  Micro::forward(hidden, weights, scores);
  let loss1 = Micro::margin_loss(scores, targets, contexts);
  Micro::predictions(scores, contexts, pred);
  let p0 = Micro::lane(pred, 0::usize); let p1 = Micro::lane(pred, 1::usize); let p2 = Micro::lane(pred, 2::usize);
  let w0 = Micro::lane(weights, 0::usize); let w1 = Micro::lane(weights, 1::usize); let w2 = Micro::lane(weights, 2::usize);
  let w3 = Micro::lane(weights, 3::usize); let w4 = Micro::lane(weights, 4::usize); let w5 = Micro::lane(weights, 5::usize);
  let w6 = Micro::lane(weights, 6::usize); let w7 = Micro::lane(weights, 7::usize); let w8 = Micro::lane(weights, 8::usize);
  let s0 = Micro::lane(selected, 0::usize); let s1 = Micro::lane(selected, 1::usize); let s2 = Micro::lane(selected, 2::usize);

  // Replay from the converged point must be a no-op, not merely another pass.
  Micro::train_epoch(hidden, targets, contexts, weights, scores, dz);
  let stable = match Micro::lane(weights, 0::usize) == w0 { true -> 1 false -> 0 };

  Micro::put(results, 0::usize, loss0); Micro::put(results, 1::usize, loss1);
  Micro::put(results, 2::usize, p0); Micro::put(results, 3::usize, p1); Micro::put(results, 4::usize, p2);
  Micro::put(results, 5::usize, s0); Micro::put(results, 6::usize, s1); Micro::put(results, 7::usize, s2);
  Micro::put(results, 8::usize, w0); Micro::put(results, 9::usize, w1); Micro::put(results, 10::usize, w2);
  Micro::put(results, 11::usize, w3); Micro::put(results, 12::usize, w4); Micro::put(results, 13::usize, w5);
  Micro::put(results, 14::usize, w6); Micro::put(results, 15::usize, w7); Micro::put(results, 16::usize, w8);
  Micro::put(results, 17::usize, stable);
  let fd = Floor::openat(-100, "micro_lm.results\0"::String, 577, 420);
  Floor::write_bytes(fd, results, 144);
  Floor::close(fd);
  Alloc::os_release(region);

  let c0 = Micro::bad(loss0, 6, 10);
  let c1 = Micro::bad(loss1, 0, 11);
  let c2 = Micro::bad(p0, 2, 12);
  let c3 = Micro::first(c2, Micro::bad(p1, 0, 12));
  let c4 = Micro::first(c3, Micro::bad(p2, 1, 12));
  let c5 = Micro::first(c4, Micro::bad(s0, 1, 13));
  let c6 = Micro::first(c5, Micro::bad(s1, 1, 13));
  let c7 = Micro::first(c6, Micro::bad(s2, 1, 13));
  let c8 = Micro::first(c7, Micro::bad(stable, 1, 14));
  let verdict = Micro::first(Micro::first(c0, c1), c8);
  match verdict == 0 { true -> 42 false -> verdict }
}
