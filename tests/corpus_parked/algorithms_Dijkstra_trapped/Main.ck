// algorithms_Dijkstra_trapped — single-source shortest paths in the FULL
// INTENDED CkLang. Of the five algorithm apps this is the DEEPEST PROBE OF THE
// COLLECTION SURFACE, because Dijkstra is the first one that genuinely needs a
// keyed table (`Map<Int, Int, 8>`) and a priority discipline, and neither can
// be faked with a list of scalars.
//
// THE PRIORITY QUEUE IS A FOLD, NOT A HEAP — deliberately. A binary heap is an
// ARRAY plus index arithmetic (`2i + 1`, `(i - 1) / 2`), and index arithmetic
// is precisely where CkLang stops reading like CkLang. `cheapest` is the
// priority discipline written as what it actually is: "the tentative node with
// the smallest known distance", one fold, three arms, no index. The heap is an
// optimisation of this line; the language makes you say which one you wrote.
// On a graph whose bound is `List<_, 8>` that is also the right engineering
// answer — a heap over eight elements is slower than the scan.
//
// THE MAP IS THE ONE PLACE THE PROGRAM CANNOT AVOID ABSENCE. A node the search
// has not reached has no entry, and `Option<T>` — declared in `stdlib/Types.ck:80`
// and described in docs/types.md · "Generics" as the ordinary "maybe a value",
// explicitly NOT an error envelope — is the right shape for it: an unreached
// node is an absence, not a failure. What the app then discovers is that
// CkLang has `Option` but no COMBINATORS over it, so every comparison of two
// lookups is a nested `match` pyramid. `closer` below is three levels deep to
// express `cost(v) < cost(b)`. That is the sharpest verbosity finding in these
// five apps and it is pure missing stdlib — see `trap.md` · "Option has no
// combinators".
//
// THE IMPOSSIBLE ARM IS A RAISE, NOT A DEFAULT. `settled_cost` asks the map for
// a node that has just been settled, so the `None` arm cannot happen. Returning
// a sentinel `0` there would be a lie the type system would happily accept;
// instead the arm is `Panic::raise(Unreachable {}, …)`, whose type is `Nothing`,
// and `Nothing` coerces into any type (docs/types.md · "The `Nothing` type",
// which shows this exact `Some(v) -> v / None -> Panic::raise` shape). The
// invariant is stated where it lives and the program cannot drift past it.
//
// RECURSION BOUNDS, derived: the graph declares `List<Int, 8>` nodes and
// `List<Arc, 16>` arcs, so `settle` runs once per settled node (≤ 8) plus the
// activation that finds nothing left — `rec<9>`; `cheapest` and the tentative
// scan run once per node — `rec<9>`; `relax_all` runs once per out-arc of one
// node — `rec<17>`.
//
// THE GRAPH (the classic six-node example, one weight changed to break a tie):
//
//     0 --7--> 1 --10--> 2 --12--> 3 --6--> 4
//     0 --9--> 2 --2-->  5 --9-->  4
//     0 --14-> 5         1 --15--> 3
//     6 is isolated: no arcs in, no arcs out.
//
// THE ANSWERS, hand-derived (no compiler ran these). Settle the cheapest
// tentative node, relax its out-arcs, repeat:
//
//   settle 0 (0)   relax  1←7   2←9   5←14        tentative {1:7, 2:9, 5:14}
//   settle 1 (7)   relax  2: 7+10=17 > 9, keep 9
//                         3←22                     tentative {2:9, 5:14, 3:22}
//   settle 2 (9)   relax  3: 9+12=21 < 22 → 21
//                         5: 9+2 =11 < 14 → 11     tentative {5:11, 3:21}
//   settle 5 (11)  relax  4←20                     tentative {3:21, 4:20}
//   settle 4 (20)  no out-arcs                     tentative {3:21}
//   settle 3 (21)  relax  4: 21+6=27 > 20, keep 20 tentative {}
//
//   ⇒ settle order = [0, 1, 2, 5, 4, 3]
//   ⇒ dist = { 0:0, 1:7, 2:9, 3:21, 4:20, 5:11 }, and 6 is absent
//
// Note that 4 settles BEFORE 3 even though 4 is further from the source in
// hops. Dijkstra orders by cost, not by structure — that is the property that
// distinguishes it from BFS, and property 3 below is exactly that assertion.
//
// Exit 42 iff all five properties hold; each carries its own exit code (1..5).

mod Main

// ── The graph, as data ──────────────────────────────────────────────────────

// A weighted directed edge. `cost` is a plain `Int` and not a world value type
// (`Money`, `TimeSpan`) because an abstract edge weight is genuinely
// dimensionless; a real routing graph would use `TimeSpan` here and the
// arithmetic would still be `+` and `<` through its own `Add` / `Ord` impls.
record Arc composes Equals, Show {
  src: Int,
  dst: Int,
  cost: Int
}

record Graph {
  nodes: List<Int, 8>,
  arcs: List<Arc, 16>
}

fn out_arcs(g: Graph, v: Int) -> List<Arc, 16> =
  g.arcs.filter((a: Arc) => a.src == v)

// ── The search state ────────────────────────────────────────────────────────

// `settled` is the nodes whose distance is final, IN THE ORDER THEY WERE
// SETTLED — which is ascending distance, and therefore an answer in its own
// right. `dist` is the best distance known so far for every node the search has
// touched; a node with no entry has not been reached.
record Search {
  settled: List<Int, 8>,
  dist: Map<Int, Int, 8>
}

// The touched-but-not-final nodes — Dijkstra's frontier, derived rather than
// maintained. Keeping it as a separate field would be a second source of truth
// that could disagree with `dist` and `settled`; deriving it cannot.
fn frontier(s: Search) -> List<Int, 8> =
  s.dist.keys().filter((v: Int) => !s.settled.contains(v))

// Is `v` strictly closer than the best candidate so far? Three levels of
// `match` to say `cost(v) < cost(b)`, because `Option` carries no combinators.
// The shape this WANTS to be is one line; see `trap.md`.
fn closer(s: Search, v: Int, best: Option<Int>) -> Bool =
  match best {
    Option::None -> true,
    Option::Some(b) -> match s.dist.get(v) {
      Option::None -> false,
      Option::Some(cv) -> match s.dist.get(b) {
        Option::None -> true,
        Option::Some(cb) -> cv < cb
      }
    }
  }

// The cheapest node of the frontier — the whole priority discipline, as a fold
// with an accumulator. `Option::None` in, and `Option::None` out only when the
// frontier is empty, which is exactly the search's termination condition.
fn rec<9> cheapest(s: Search, pending: List<Int, 8>, best: Option<Int>) -> Option<Int> =
  match pending {
    [] -> best,
    [v, ..rest] when closer(s, v, best) -> cheapest(s, rest, Option::Some(v)),
    [v, ..rest] -> cheapest(s, rest, best)
  }

// The distance to a node that HAS been settled. The `None` arm cannot happen —
// settling a node is what puts it in the map — so it raises rather than
// inventing a sentinel. `Nothing` coerces to `Int`, so the match still types.
fn settled_cost(s: Search, v: Int) effect Panic -> Int =
  match s.dist.get(v) {
    Option::Some(d) -> d,
    Option::None -> Panic::raise(Unreachable {},
      "a settled node always carries a distance; reaching this arm means `settle` published a node it had no cost for")
  }

// ── Relaxation ──────────────────────────────────────────────────────────────

// Would going through `from` beat what we already know about `v`?
fn improves(s: Search, v: Int, through: Int) -> Bool =
  match s.dist.get(v) {
    Option::None -> true,
    Option::Some(known) -> through < known
  }

// Relax one out-arc of the node just settled.
fn relax(s: Search, from: Int, a: Arc) -> Search = {
  let through = settled_cost(s, from) + a.cost;
  match improves(s, a.dst, through) {
    true -> s with { dist: s.dist.set(a.dst, through) },
    false -> s
  }
}

fn rec<17> relax_all(s: Search, from: Int, pending: List<Arc, 16>) -> Search =
  match pending {
    [] -> s,
    [a, ..rest] -> relax_all(relax(s, from, a), from, rest)
  }

// ── The search ──────────────────────────────────────────────────────────────

// Settle the cheapest frontier node, relax it, repeat. An empty frontier ends
// the search — and because `frontier` is derived from `dist`, "empty" means
// "everything reachable has been settled", with no separate done-flag.
fn rec<9> settle(g: Graph, s: Search) -> Search =
  match cheapest(s, frontier(s), Option::None) {
    Option::None -> s,
    Option::Some(v) -> settle(g, relax_all(s with { settled: s.settled ++ [v] }, v, out_arcs(g, v)))
  }

fn dijkstra(g: Graph, src: Int) -> Search =
  settle(g, Search { settled: []::List<Int, 8>, dist: Map::new().set(src, 0) })

// ── The fixture ─────────────────────────────────────────────────────────────

fn graph() -> Graph =
  Graph {
    nodes: [0, 1, 2, 3, 4, 5, 6]::List<Int, 8>,
    arcs: [
      Arc { src: 0, dst: 1, cost: 7 },
      Arc { src: 0, dst: 2, cost: 9 },
      Arc { src: 0, dst: 5, cost: 14 },
      Arc { src: 1, dst: 2, cost: 10 },
      Arc { src: 1, dst: 3, cost: 15 },
      Arc { src: 2, dst: 3, cost: 12 },
      Arc { src: 2, dst: 5, cost: 2 },
      Arc { src: 3, dst: 4, cost: 6 },
      Arc { src: 5, dst: 4, cost: 9 }
    ]::List<Arc, 16>
  }

// ── The properties, in the language's own voice ─────────────────────────────

test fn finds_the_cheapest_route_not_the_shortest_one() effect Assert {
  Assert::equal(dijkstra(graph(), 0).dist.get(4), Option::Some(20),
    "0→2→5→4 costs 20 over three hops; 0→5→4 costs 23 over two");
}

test fn prefers_the_longer_path_when_it_is_cheaper() effect Assert {
  Assert::equal(dijkstra(graph(), 0).dist.get(3), Option::Some(21),
    "0→2→3 costs 21; the shorter-looking 0→1→3 costs 22");
}

test fn settles_in_cost_order_not_hop_order() effect Assert {
  Assert::equal(dijkstra(graph(), 0).settled, [0, 1, 2, 5, 4, 3]::List<Int, 8>,
    "4 settles before 3 although 4 is further out — Dijkstra orders by cost");
}

test fn an_unreached_node_has_no_entry() effect Assert {
  Assert::equal(dijkstra(graph(), 0).dist.get(6), Option::None,
    "node 6 has no arcs; absence is `None`, not a sentinel distance");
}

test fn a_sink_settles_only_itself() effect Assert {
  Assert::equal(dijkstra(graph(), 4).settled, [4]::List<Int, 8>,
    "node 4 has no out-arcs, so the frontier is empty after one settle");
}

// ── The same five properties, as a runtime-observable exit code ─────────────

fn main() -> Int {
  let s = dijkstra(graph(), 0);

  match s.dist.get(4) {
    Option::Some(to4) -> match to4 == 20 {
      true -> match s.dist.get(3) {
        Option::Some(to3) -> match to3 == 21 {
          true -> match s.settled == [0, 1, 2, 5, 4, 3]::List<Int, 8> {
            true -> match s.dist.get(6) {
              Option::None -> match dijkstra(graph(), 4).settled == [4]::List<Int, 8> {
                true -> 42,
                false -> 5
              },
              Option::Some(_) -> 4
            },
            false -> 3
          },
          false -> 2
        },
        Option::None -> 2
      },
      false -> 1
    },
    Option::None -> 1
  }
}
