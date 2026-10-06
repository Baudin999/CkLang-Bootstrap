// algorithms_DFS — depth-first search as CkLang writes it: the textbook
// three-colour DFS (CLRS), spelled with `data Colour`, a `record Walk` for the
// search state, and `fn rec<N>` for the recursion. There is no memory in this
// app — no `Region`, no load, no store, not one address. A DFS *is* a fold over
// a graph, and everything it carries (which nodes are discovered, which are
// finished, the order they were reached in, how many back edges closed a cycle)
// is a VALUE threaded through the recursion and handed back.
//
// Three types carry the whole algorithm:
//
//   `data Colour { White, Grey, Black }` — a node is White before the walk
//   reaches it, Grey while it is ON the current path (discovered, not yet
//   finished), Black once its whole subtree is done. Colour is not stored: it
//   is DERIVED from the two sets in the `Walk`, so it can never disagree with
//   them.
//
//   `record Walk { discovered, finished, order, back }` — the state of one
//   search. `discovered` and `finished` are node SETS; `order` is the preorder
//   digest; `back` counts the edges that found a Grey endpoint — the classic
//   result that a back edge exists exactly when the graph has a cycle, so this
//   walk detects cycles as a by-product of running.
//
//   A node set is a 12-bit set of node ids held in one `Int`, with `to`/`holds`/
//   `plus`/`size` as its whole vocabulary. The walk speaks set algebra, never
//   bits.
//
// The graph is a total function, one arm per node — `neighbours(v)` is the SET
// of nodes `v` points at, so the edge list is right there in the source and
// needs no storage at all. It is two disjoint directed components, so one graph
// proves both halves of what DFS must do:
//
//   A (reachable from 0):  0→1 0→2 1→3 1→4 2→5 3→6 4→6 5→7 6→8 7→8 8→0
//   B (reachable from 9):  9→10 10→11 11→9
//
// A carries a back edge (8→0, closing the cycle 0-1-3-6-8-0) and a diamond
// (3→6, 4→6): a DFS that ignores colour either never terminates on the cycle or
// walks the diamond's join twice. B is a second cycle that A cannot reach.
//
// `visit` explores neighbours in ASCENDING order, so the preorder is the
// textbook one, and each discovery shifts the digest one hex digit left and
// adds the node (`order * 16 + v`, base 16 because ids run to 11). The two
// walks therefore pin their whole sequences as single exact values, and any
// transposition, omission or repeat lands on a different number:
//
//   from 0:  0 1 3 6 8 4 2 5 7   → 0x13684257 = 325599831   (9 of 12 nodes)
//   from 9:  9 10 11             → 0x9AB      = 2475        (3 of 12 nodes)
//
// The `rec<13>` bound is the walk's exact arithmetic, not a guess: only a White
// node recurses deeper, so a chain of frames is a chain of distinct nodes — at
// most 12 — plus the one terminal frame that finds a Grey or Black node and
// returns. Blowing that invariant (descending into a non-White node) recurses
// forever on the cycle. Note what today's compiler does and does not do with the
// bound: `rec<N>` sizes the reservation (`frame × (N+1)`, `compile/recursion.rs`)
// but is NOT yet enforced at runtime — a probe declaring `rec<3>` and recursing
// ten deep runs to completion. Its two siblings in the bounded-everything family
// ARE enforced (`while<N>` → `IterationBound::Exceeded`, gated by
// `while_bound_exceeded`; the arena → `OutOfMemory`, gated by `arena_oom`), so
// this is an unlanded slice, not a design gap — but until it lands, this bound
// documents the walk rather than policing it.
//
// The proof chain (the primes/mailbox_ring pattern — each property on its own
// exit code, all eight holding -> exit 42):
//
//   1. `a.order == 325599831`         — walk A's preorder, exactly;
//   2. `size(a.discovered) == 9`      — over exactly its own component;
//   3. `a.discovered == a.finished`   — and every node it entered, it left
//                                       (nothing stranded Grey);
//   4. `a.back == 1`                  — one back edge: 8→0, the cycle;
//   5. `holds(a.discovered, 9)` false — it never leaked into component B;
//   6. `b.order == 2475`              — walk B's preorder, exactly;
//   7. `b.back == 1`                  — B's own cycle, 11→9;
//   8. `holds(b.discovered, 0)` false — and it never leaked back into A.
//
// Freestanding: pure value code, no libc, no `ck_rt`, no syscall at all. Gated
// by `ck_driver/tests/algorithms_dfs_run.rs`.

mod Main

// ── Node sets ───────────────────────────────────────────────────────────────
// A set of node ids, held in the low 12 bits of an `Int`. Four functions are
// its entire surface; nothing below this line touches a bit.

// The singleton set `{v}` — how an edge names its endpoint.
fn to(v: Int) -> Int {
  1 << v
}

// Is `v` in `set`?
fn holds(set: Int, v: Int) -> Bool {
  ((set >> v) & 1) == 1
}

// `set` with `v` added (idempotent, like the set it models).
fn plus(set: Int, v: Int) -> Int {
  set | (1 << v)
}

// How many of the 12 nodes are in `set`.
fn size(set: Int) -> Int {
  let mut v: Int = 0;
  let mut n: Int = 0;
  while<12> v < 12 {
    let one = match holds(set, v) { true -> 1  false -> 0 };
    n with mut n + one;
    v with mut v + 1;
  }
  n
}

// ── The graph ───────────────────────────────────────────────────────────────
// The whole edge relation, as a total function from a node to the set of nodes
// it points at. A node with no outgoing edges answers the empty set; so does
// every id outside the graph, which is what makes the function total.

fn neighbours(v: Int) -> Int {
  match v {
    0 -> to(1) | to(2)
    1 -> to(3) | to(4)
    2 -> to(5)
    3 -> to(6)
    4 -> to(6)
    5 -> to(7)
    6 -> to(8)
    7 -> to(8)
    8 -> to(0)
    9 -> to(10)
    10 -> to(11)
    11 -> to(9)
    _ -> 0
  }
}

// ── The walk ────────────────────────────────────────────────────────────────

// A node's state in the search. Not stored anywhere — derived from the two
// sets, so it cannot drift out of step with them.
data Colour { White, Grey, Black }

// One search, entire: the two sets that colour the graph, the preorder digest
// each discovery extends, and the back-edge count that answers "is there a
// cycle?".
record Walk {
  discovered: Int,
  finished: Int,
  order: Int,
  back: Int
}

// The empty walk — nothing discovered, nothing finished, nothing seen.
fn fresh() -> Walk {
  Walk { discovered: 0, finished: 0, order: 0, back: 0 }
}

// White: not yet reached. Grey: reached, still on the current path — its
// subtree is being walked right now. Black: reached and finished.
fn colour(w: Walk, v: Int) -> Colour {
  match holds(w.discovered, v) {
    false -> Colour::White
    true -> match holds(w.finished, v) {
      false -> Colour::Grey
      true  -> Colour::Black
    }
  }
}

// Discover `v`: paint it Grey and append it to the preorder digest.
fn discover(w: Walk, v: Int) -> Walk {
  Walk {
    discovered: plus(w.discovered, v),
    finished: w.finished,
    order: w.order * 16 + v,
    back: w.back
  }
}

// Finish `v`: paint it Black. Its whole subtree has been walked.
fn finish(w: Walk, v: Int) -> Walk {
  Walk {
    discovered: w.discovered,
    finished: plus(w.finished, v),
    order: w.order,
    back: w.back
  }
}

// Record the edge that just found a Grey endpoint — an edge back to a node on
// the current path, which is exactly a cycle.
fn cycle(w: Walk) -> Walk {
  Walk {
    discovered: w.discovered,
    finished: w.finished,
    order: w.order,
    back: w.back + 1
  }
}

// Walk `v`, returning the state of the search afterwards. This is the whole
// algorithm: what happens at a node is decided by its colour, and only a White
// node is walked — which is what terminates the search on a cyclic graph, and
// what bounds the recursion.
//
// The neighbour fold is a loop rather than a second, mutually-recursive
// function because the edges of ONE node are a bounded sequence, not a nested
// structure: recursion is for going deeper, iteration for going across. That
// also keeps the reservation honest — `rec<N>` reserves a frame per activation
// of the cycle, and a `visit`-only cycle is bounded by the path length.
fn rec<13> visit(w0: Walk, v: Int) -> Walk {
  match colour(w0, v) {
    // Already on the current path: this edge closes a cycle. Count it, and do
    // NOT descend — that is the step that makes DFS terminate.
    Colour::Grey -> cycle(w0)
    // Already finished: a forward or cross edge into a subtree that is done.
    Colour::Black -> w0
    // Unseen: discover it, fold the search across its neighbours in ascending
    // order, then finish it.
    Colour::White -> {
      // `w` is a `let mut` RECORD local — a frame the record machinery builds,
      // mutated in place over the loop (the one `let mut` record law: an actor's
      // `state` block is the same thing). The fold carries the whole `Walk`, not
      // its words.
      let mut w = discover(w0, v);
      let mut u: Int = 0;
      while<12> u < 12 {
        let next = match holds(neighbours(v), u) {
          true  -> visit(w, u)
          false -> w
        };
        w with mut {
          discovered: next.discovered,
          finished: next.finished,
          order: next.order,
          back: next.back
        };
        u with mut u + 1;
      }
      finish(w, v)
    }
  }
}

fn main() -> Int {
  let a = visit(fresh(), 0);
  let b = visit(fresh(), 9);

  match a.order == 325599831 {
    true -> match size(a.discovered) == 9 {
      true -> match a.discovered == a.finished {
        true -> match a.back == 1 {
          true -> match holds(a.discovered, 9) == false {
            true -> match b.order == 2475 {
              true -> match b.back == 1 {
                true -> match holds(b.discovered, 0) == false {
                  true  -> 42
                  false -> 8
                }
                false -> 7
              }
              false -> 6
            }
            false -> 5
          }
          false -> 4
        }
        false -> 3
      }
      false -> 2
    }
    false -> 1
  }
}
