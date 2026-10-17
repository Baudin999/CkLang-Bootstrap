// algorithms_DFS_trapped — depth-first search as the FULL INTENDED CkLang
// writes it. This is the aspirational twin of `algorithms_DFS`: same graph,
// same algorithm, same answers, written the way the language means it to be
// written rather than the way today's lowering can already run. The gap is
// declared in `trap.md` and ratchets away as the compiler grows; the running
// sibling is the version that survived the trip through Floor IR.
//
// What the ideal buys, next to the sibling that runs today:
//
//   * The GRAPH IS DATA. `List<Node, 12>` and `List<Edge, 12>` hold it, so the
//     edge relation is a value you can pass, compare and print — not a `match`
//     arm per node, and not a bitmask. The sibling encodes the whole relation
//     into a total function because a list of RECORDS has no layout yet.
//   * The SEARCH STATE IS LISTS. `preorder` and `postorder` are the two orders
//     DFS actually produces (reverse-postorder is the topological sort), and
//     `back` holds the EDGES that closed a cycle, not a count of them. The
//     sibling packs sets of nodes into the bits of an `Int` because a bounded
//     collection cannot yet be built up value by value.
//   * The FOLD IS A PATTERN MATCH. `match pending { [e, ..rest] -> … _ -> … }`
//     is how a bounded sequence is consumed; the sibling runs a `while<12>`
//     over an index. (It used to re-state its record's four fields at each step
//     as well, because `mut w with next` — a whole-record rebind from a
//     non-brace value — had no arm; that arm landed 2026-08-17.)
//   * The ASSERTIONS ARE THE ANSWERS. `a.preorder == [0, 1, 3, 6, 8, 4, 2, 5, 7]`
//     is the property, stated. The sibling folds the same sequence into a
//     base-16 digest and compares the number, because two lists cannot yet be
//     compared for equality.
//
// The graph is two disjoint directed components — A reachable from node 0,
// carrying the back edge 8→0 and the diamond 3→6, 4→6; B the 9→10→11→9 cycle A
// cannot reach — so one fixture proves that DFS explores everything reachable,
// terminates on cycles, and crosses into nothing else.
//
// The whole algorithm is three mutually-recursive functions, each with one job:
// `visit` walks a node (discover, cross its out-edges, finish), `explore` folds
// across a node's pending edges, and `cross` decides one edge by the COLOUR of
// what it points at — White descend, Grey record a back edge and stop (this is
// what makes DFS terminate), Black ignore. Colour is derived from the two
// orders, never stored, so it cannot disagree with them. `rec<13>` bounds the
// cycle: only a White node is descended into, so a chain of activations is a
// chain of distinct nodes (at most 12) plus the one that finds a non-White.
//
// Exit 42 iff all seven properties hold; each has its own exit code (1..7).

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
  nodes: List<Node, 12>,
  edges: List<Edge, 12>
}

// The out-edges of `v` — the one place the search touches the edge list.
fn out_edges(g: Graph, v: Int) -> List<Edge, 12> =
  g.edges.filter((e: Edge) => e.src == v)

// ── The search ──────────────────────────────────────────────────────────────

// A node is White before the walk reaches it, Grey while it is ON the current
// path, Black once its whole subtree is finished. Derived, never stored.
data Colour { White, Grey, Black }

// One search, entire: the order nodes were discovered in, the order they were
// finished in, and the edges that pointed back at a node still on the path.
record Walk {
  preorder: List<Int, 12>,
  postorder: List<Int, 12>,
  back: List<Edge, 12>
}

// The empty walk — nothing discovered, nothing finished, no cycle seen.
fn nothing() -> Walk =
  Walk {
    preorder: []::List<Int, 12>,
    postorder: []::List<Int, 12>,
    back: []::List<Edge, 12>
  }

fn colour(w: Walk, v: Int) -> Colour =
  match w.preorder.contains(v) {
    false -> Colour::White
    true -> match w.postorder.contains(v) {
      false -> Colour::Grey
      true  -> Colour::Black
    }
  }

// Discover `v`: it goes Grey, and joins the preorder.
fn discover(w: Walk, v: Int) -> Walk =
  w with { preorder: w.preorder ++ [v] }

// Finish `v`: it goes Black, and joins the postorder.
fn finish(w: Walk, v: Int) -> Walk =
  w with { postorder: w.postorder ++ [v] }

// Record the edge that found a node still on the current path — a back edge is
// exactly a cycle.
fn cycle(w: Walk, e: Edge) -> Walk =
  w with { back: w.back ++ [e] }

// Walk `v`: discover it, cross every out-edge, finish it. The `rec<13>` bound
// covers the whole mutual cycle below.
fn rec<13> visit(g: Graph, w: Walk, v: Int) -> Walk =
  finish(explore::<12>(g, discover(w, v), out_edges(g, v)), v)

// Fold the search across a node's pending edges, one at a time.
//
// The arms are COMMA-separated, and that is load-bearing: without the comma an
// arm body followed by a `[`-leading arm is consumed as an INDEX on that body
// (`w [e, ..rest]`), and the match unravels. With it, the empty case can lead —
// the order `docs/syntax.md` · "List patterns" itself writes. See `trap.md` §3;
// the separator is accepted but documented nowhere, so this reads as the
// intended spelling only by accident.
fn explore<n: Size>(g: Graph, w: Walk, pending: List<Edge, n>) -> Walk =
  match pending {
    [] -> w,
    [e, ..rest] -> explore::<n - 1>(g, cross(g, w, e), rest)
  }

// One edge, decided by the colour of what it points at.
fn cross(g: Graph, w: Walk, e: Edge) -> Walk =
  match colour(w, e.dst) {
    Colour::White -> visit(g, w, e.dst)
    Colour::Grey -> cycle(w, e)
    Colour::Black -> w
  }

// ── The fixture ─────────────────────────────────────────────────────────────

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
    ],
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
    ]
  }

fn main() -> Int {
  let g = graph();
  let a = visit(g, nothing(), 0);
  let b = visit(g, nothing(), 9);

  // 1. A's discovery order, stated as itself.
  match a.preorder == [0, 1, 3, 6, 8, 4, 2, 5, 7] {
    // 2. A's finish order — read backwards, the topological order of a DAG.
    true -> match a.postorder == [8, 6, 3, 4, 1, 7, 5, 2, 0] {
      // 3. The one edge that closed a cycle, as an edge.
      true -> match a.back == [Edge { src: 8, dst: 0 }] {
        // 4. The walk indexes back into the node table: the fifth node
        //    discovered is 8, and node 8 is named "i".
        true -> match g.nodes[a.preorder[4]].name == "i"::String<8> {
          // 5..7. B is its own component, with its own cycle, and A never
          //       reached it (9 is absent from A's preorder).
          true -> match b.preorder == [9, 10, 11] {
            true -> match b.back == [Edge { src: 11, dst: 9 }] {
              true -> match a.preorder.contains(9) == false {
                true -> 42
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
