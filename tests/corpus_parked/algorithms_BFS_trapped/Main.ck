// algorithms_BFS_trapped — breadth-first search in the FULL INTENDED CkLang,
// over the SAME twelve-node graph as `algorithms_DFS_trapped`, so the two apps
// can be read side by side: same fixture, same `out_edges`, different order.
//
// WHAT THIS APP IS FOR — the FIFO question. BFS is the algorithm that is
// usually taught as "DFS, but with a queue instead of a stack", so writing it
// is the honest way to ask what a bounded FIFO is in CkLang. There are three
// candidates in the tree and only one of them is the answer:
//
//   * `stdlib/Ring.ck` and `stdlib/Mailbox.ck` are bounded FIFOs — but they are
//     `Region` machines (`Floor::load` / `Floor::store` / `Alloc::os_acquire`,
//     Ring.ck:63-72). They are the RUNTIME's memory idea, the thing a receive
//     slot and a mailbox are built from, not an application data structure.
//     Reaching for them from an app is exactly the "left the language" tell.
//   * `RingBuffer<T, size>` exists — but only in `tests/corpus/types/Bounded.ck:73`,
//     a documentation module. It is not in the live `stdlib/Types.ck` roster.
//   * `List<T, 16>` IS the queue. Dequeue is the cons pattern `[v, ..rest]`;
//     enqueue is `++`; the FIFO's bound is the list's type-level bound, so it
//     is declared in the signature and calculable like everything else. No
//     Queue type is needed and none should be added.
//
// That is the finding: the bounded FIFO an algorithm wants is a bounded list
// consumed head-first, and the language already spells it.
//
// TWO SHAPES OF BFS, because they answer different questions and the language
// makes the difference legible:
//
//   * `bfs` is the QUEUE form. Its state is `Wave { found, queue }`, and
//     `found` does two jobs at once — it is the answer (a FIFO's enqueue order
//     IS its dequeue order, so `found` is the BFS order) and it is the
//     membership test (`found.contains(v)` is "already discovered"). One list,
//     no second `Set`, no colour field.
//   * `distance` is the LEVEL-SYNCHRONOUS form. Expanding a whole frontier at
//     once makes the hop count fall out of the recursion depth instead of
//     being carried per node, so no distance map is needed at all. Its failure
//     is a RETURNED error — `Int or PathErr` (docs/errors.md: accountable
//     failures are returned, never raised) — because "these two nodes are not
//     joined" is an ordinary answer, not a defect.
//
// `only_new` is the one subtle function and it earns its place: it drops every
// already-seen node AND every repeat inside the level itself, by GROWING `seen`
// as it walks. The diamond 3→6, 4→6 offers 6 twice in one level; 6 is listed
// once. That is a fold over a shrinking list with an accumulator, written as
// three arms and no index.
//
// RECURSION BOUNDS, derived: `offer` runs once per out-edge of one node and the
// graph has 14 edges, so `rec<17>` covers it with room; `drain` runs once per
// dequeue and at most 16 nodes are ever enqueued, so `rec<17>`; `reachable` and
// `only_new` each run once per element of a `List<_, 16>`, so `rec<17>`; a
// level-synchronous walk visits each node at most once before the frontier
// empties, so `distance`'s `to` is `rec<17>`.
//
// THE ANSWERS, hand-derived (no compiler ran these).
//
//   out-edges, in edge-list order:
//     0→[1,2] 1→[3,4] 2→[5] 3→[6] 4→[6] 5→[7] 6→[8] 7→[8] 8→[0]
//     9→[10] 10→[11] 11→[9]
//
//   bfs(0): discover 0 → queue [0]
//     pop 0 → discover 1, 2       found [0,1,2]        queue [1,2]
//     pop 1 → discover 3, 4       found [0,1,2,3,4]    queue [2,3,4]
//     pop 2 → discover 5          found [0..5]         queue [3,4,5]
//     pop 3 → discover 6          found [0..6]         queue [4,5,6]
//     pop 4 → 6 already found     found [0..6]         queue [5,6]
//     pop 5 → discover 7          found [0..7]         queue [6,7]
//     pop 6 → discover 8          found [0..8]         queue [7,8]
//     pop 7 → 8 already found                          queue [8]
//     pop 8 → 0 already found                          queue []
//   ⇒ bfs(0) = [0, 1, 2, 3, 4, 5, 6, 7, 8]   (contrast DFS: [0,1,3,6,8,4,2,5,7])
//   ⇒ bfs(9) = [9, 10, 11]
//
//   distance(0, 8): levels [0] → [1,2] → [3,4,5] → [6,7] → [8]
//     level 3 offers 6 from BOTH 3 and 4; `only_new` lists it once ⇒ 4 hops
//   distance(0, 9): level 4 [8] expands to [0], which is seen, so level 5 is
//     empty and the frontier is exhausted ⇒ PathErr::NoPath
//   distance(9, 11): [9] → [10] → [11] ⇒ 2 hops
//
// Exit 42 iff all five properties hold; each carries its own exit code (1..5).

mod Main

// ── The graph, as data ──────────────────────────────────────────────────────

record Node composes Equals, Show {
  id: Int,
  name: String<8>
}

record Edge composes Equals, Show {
  src: Int,
  dst: Int
}

record Graph {
  nodes: List<Node, 16>,
  edges: List<Edge, 16>
}

// The out-edges of `v` — the one place either search touches the edge list.
fn out_edges(g: Graph, v: Int) -> List<Edge, 16> =
  g.edges.filter((e: Edge) => e.src == v)

// The nodes one edge out from `v`.
fn targets(g: Graph, v: Int) -> List<Int, 16> =
  out_edges(g, v).map((e: Edge) => e.dst)

// ── BFS, the queue form ─────────────────────────────────────────────────────

// The whole search state. `found` is the enqueue order — which, for a FIFO, is
// also the dequeue order, so it is the answer AND the "already discovered"
// membership test. `queue` is what is enqueued but not yet expanded.
record Wave {
  found: List<Int, 16>,
  queue: List<Int, 16>
}

// Enqueue `v` unless it has already been discovered. This is the ONLY place a
// node enters the search, so "found exactly once" is a property of one
// three-line function rather than of the whole algorithm.
fn discover(w: Wave, v: Int) -> Wave =
  match w.found.contains(v) {
    true -> w,
    false -> w with { found: w.found ++ [v], queue: w.queue ++ [v] }
  }

// Offer every out-edge of the node just dequeued to `discover`.
fn rec<17> offer(w: Wave, pending: List<Edge, 16>) -> Wave =
  match pending {
    [] -> w,
    [e, ..rest] -> offer(discover(w, e.dst), rest)
  }

// Dequeue-expand-repeat. The cons pattern IS the dequeue: `[v, ..rest]` takes
// the head and hands the tail back as the queue.
fn rec<17> drain(g: Graph, w: Wave) -> Wave =
  match w.queue {
    [] -> w,
    [v, ..rest] -> drain(g, offer(w with { queue: rest }, out_edges(g, v)))
  }

// Breadth-first order from `src`.
fn bfs(g: Graph, src: Int) -> List<Int, 16> =
  drain(g, discover(Wave { found: []::List<Int, 16>, queue: []::List<Int, 16> }, src)).found

// ── BFS, the level-synchronous form ─────────────────────────────────────────

// A directed pair with no path between them is an ACCOUNTABLE outcome — the
// caller asked a reasonable question and the answer is "there isn't one" — so
// it is a returned error, in an `or`-union. There is no `Result` to wrap it in
// (docs/types.md · "Errors are data").
//
// The variant is BARE, which is what docs/types.md · "Error variant shape"
// prescribes: "Error variants are bare by default — just the tag plus the
// `Error` header — when all they have to add is prose." There is nothing
// structured to carry here; the reason a path is missing is the same sentence
// every time. That sentence belongs in the `hint` the `Error` trait contributes
// — which does not exist yet (`trap.md` · "`composes Error` contributes no
// fields"), so for now it lives in this comment: *no directed path joins the
// two nodes*.
data PathErr composes Error {
  NoPath
}

// One BFS level: the frontier, everything seen so far, and how many hops the
// frontier is from the source. The hop count lives HERE, not per node, which
// is why the level form needs no distance map.
record Level {
  nodes: List<Int, 16>,
  seen: List<Int, 16>,
  d: Int
}

// Every node one edge out of the frontier, with repeats — `only_new` cleans up.
fn rec<17> reachable(g: Graph, vs: List<Int, 16>) -> List<Int, 16> =
  match vs {
    [] -> []::List<Int, 16>,
    [v, ..rest] -> targets(g, v) ++ reachable(g, rest)
  }

// Keep the nodes that are neither already seen nor a repeat EARLIER IN THIS
// LIST — the accumulator grows as the walk proceeds, so one function does both
// jobs. The diamond 3→6, 4→6 offers 6 twice; 6 survives once.
fn rec<17> only_new(vs: List<Int, 16>, seen: List<Int, 16>) -> List<Int, 16> =
  match vs {
    [] -> []::List<Int, 16>,
    [v, ..rest] when seen.contains(v) -> only_new(rest, seen),
    [v, ..rest] -> [v] ++ only_new(rest, seen ++ [v])
  }

// The next level out.
fn advance(g: Graph, l: Level) -> Level = {
  let fresh = only_new(reachable(g, l.nodes), l.seen);
  Level { nodes: fresh, seen: l.seen ++ fresh, d: l.d + 1 }
}

// Walk levels until `dst` appears in one, or until a level comes back empty —
// which is exactly "the reachable set is exhausted and `dst` is not in it".
fn rec<17> to(g: Graph, l: Level, dst: Int) -> Int or PathErr =
  match l.nodes.contains(dst) {
    true -> l.d,
    false -> match l.nodes {
      [] -> PathErr::NoPath,
      _ -> to(g, advance(g, l), dst)
    }
  }

// Hops from `src` to `dst`, or the reason there are none.
fn distance(g: Graph, src: Int, dst: Int) -> Int or PathErr =
  to(g, Level { nodes: [src]::List<Int, 16>, seen: [src]::List<Int, 16>, d: 0 }, dst)

// ── The fixture — the `algorithms_DFS_trapped` graph, unchanged ─────────────

fn graph() -> Graph =
  Graph {
    nodes: [
      Node { id: 0, name: "a"::String<8> },
      Node { id: 1, name: "b"::String<8> },
      Node { id: 2, name: "c"::String<8> },
      Node { id: 3, name: "d"::String<8> },
      Node { id: 4, name: "e"::String<8> },
      Node { id: 5, name: "f"::String<8> },
      Node { id: 6, name: "g"::String<8> },
      Node { id: 7, name: "h"::String<8> },
      Node { id: 8, name: "i"::String<8> },
      Node { id: 9, name: "j"::String<8> },
      Node { id: 10, name: "k"::String<8> },
      Node { id: 11, name: "l"::String<8> }
    ]::List<Node, 16>,
    edges: [
      Edge { src: 0, dst: 1 },
      Edge { src: 0, dst: 2 },
      Edge { src: 1, dst: 3 },
      Edge { src: 1, dst: 4 },
      Edge { src: 2, dst: 5 },
      Edge { src: 3, dst: 6 },
      Edge { src: 4, dst: 6 },
      Edge { src: 5, dst: 7 },
      Edge { src: 6, dst: 8 },
      Edge { src: 7, dst: 8 },
      Edge { src: 8, dst: 0 },
      Edge { src: 9, dst: 10 },
      Edge { src: 10, dst: 11 },
      Edge { src: 11, dst: 9 }
    ]::List<Edge, 16>
  }

// ── The properties, in the language's own voice ─────────────────────────────

test fn visits_in_breadth_order() effect Assert {
  Assert::equal(bfs(graph(), 0), [0, 1, 2, 3, 4, 5, 6, 7, 8]::List<Int, 16>,
    "BFS lists node 2 second — DFS lists it seventh; the queue is the difference");
}

test fn crosses_the_diamond_once() effect Assert {
  Assert::equal(distance(graph(), 0, 8), 4,
    "3 and 4 both point at 6; 6 enters the level once, so 8 is four hops out");
}

test fn reports_an_unreachable_node_as_a_value() effect Assert {
  Assert::equal(distance(graph(), 0, 9), PathErr::NoPath,
    "component B is unreachable from A — a returned error, not a raise");
}

test fn measures_the_second_component() effect Assert {
  Assert::equal(distance(graph(), 9, 11), 2,
    "9 → 10 → 11 is two hops inside the cycle A cannot reach");
}

test fn the_second_component_is_its_own_walk() effect Assert {
  Assert::equal(bfs(graph(), 9), [9, 10, 11]::List<Int, 16>,
    "starting inside B reaches B entirely and A not at all");
}

// ── The same five properties, as a runtime-observable exit code ─────────────

fn main() -> Int {
  let g = graph();

  match bfs(g, 0) == [0, 1, 2, 3, 4, 5, 6, 7, 8]::List<Int, 16> {
    true -> match distance(g, 0, 8) {
      d: Int -> match d == 4 {
        true -> match distance(g, 0, 9) {
          PathErr::NoPath -> match distance(g, 9, 11) {
            far: Int -> match far == 2 {
              true -> match bfs(g, 9) == [9, 10, 11]::List<Int, 16> {
                true -> 42,
                false -> 5
              },
              false -> 4
            },
            PathErr::NoPath -> 4
          },
          _ -> 3
        },
        false -> 2
      },
      PathErr::NoPath -> 2
    },
    false -> 1
  }
}
