// algorithms_TopoSort_trapped — topological sort in the FULL INTENDED CkLang,
// and the only one of the five algorithm apps built from TWO MODULES.
//
// WHY TWO MODULES. A topological order is not really an algorithm of its own —
// it is one line of interpretation on top of a depth-first walk: the REVERSE of
// the finish order is a topological order, and an empty back-edge list is the
// proof that one exists. Writing it as a single file would mean pasting the
// whole DFS in beside it, which is what `algorithms_DFS_trapped` and this app
// would then both carry. So the walk is `Dfs` (`Dfs.ckh` declares the surface,
// `Dfs.ck` holds the bodies) and this file is the interpretation. The header /
// impl split (docs/modules.md) does the visibility work with no `pub` keyword:
// `visit`, `explore`, `cross` and `sweep` are private because they appear only
// in `Dfs.ck`.
//
// WHAT THIS APP STRESSES that the other four do not:
//
//   * THE RETURNED-ERROR LANE OVER A REAL PRECONDITION. A cyclic graph has no
//     topological order, and that is an ACCOUNTABLE outcome — the caller asked
//     a fair question about a graph they may not control. So `topo` returns
//     `List<Int, 12> or CycleErr` and the caller `match`es it. There is no
//     `Result` to wrap it in, no `?` to propagate it with, and no raise:
//     docs/errors.md's returned lane, in its natural habitat.
//   * A TYPED ERROR PAYLOAD. `CycleErr::Cyclic(Edge)` carries the edge that
//     closed the cycle, because that is structured data the caller computes
//     with — "which dependency is circular?" — not prose. The prose goes in the
//     `hint` (docs/types.md · "Error variant shape").
//   * THE INIT/LAST LIST PATTERN. `reverse` is `[..init, y] -> [y] ++ reverse(init)`
//     and that is the whole implementation. Nothing else in these five apps
//     needs `[..init, y]`, and no other formulation of reverse is two lines
//     without an accumulator parameter.
//   * A CROSS-MODULE RECORD BY VALUE. `Dfs::Walk` holds three lists and crosses
//     the module boundary as a return value.
//
// THE GRAPH — a build-dependency DAG, `u → v` meaning "u must come first":
//
//     6 → 0 → 1 → 3 → 4
//         0 → 2 → 3
//             2 → 5 → 4
//
// THE ANSWERS, hand-derived (no compiler ran these). `sweep` starts at node 0
// and takes out-edges in edge-table order:
//
//   visit 0 → discover 0
//     0→1: visit 1 → discover 1
//       1→3: visit 3 → discover 3
//         3→4: visit 4 → discover 4, no out-edges, finish 4
//       finish 3
//     finish 1
//     0→2: visit 2 → discover 2
//       2→3: 3 is Black, ignore
//       2→5: visit 5 → discover 5
//         5→4: 4 is Black, ignore
//       finish 5
//     finish 2
//   finish 0
//   nodes 1..5 are Black, so their starts do nothing
//   visit 6 → discover 6; 6→0 is Black, ignore; finish 6
//
//   ⇒ preorder  = [0, 1, 3, 4, 2, 5, 6]
//   ⇒ postorder = [4, 3, 1, 5, 2, 0, 6]
//   ⇒ back      = []
//   ⇒ topo      = reverse(postorder) = [6, 0, 2, 5, 1, 3, 4]
//
// Check every constraint against that order (position in brackets):
//   6[0]→0[1] ✓   0[1]→1[4] ✓   0[1]→2[2] ✓   1[4]→3[5] ✓
//   2[2]→3[5] ✓   2[2]→5[3] ✓   3[5]→4[6] ✓   5[3]→4[6] ✓
//
// The cyclic fixture is 0→1→2→0. `visit 2` crosses 2→0 and finds 0 GREY — 0 is
// still on the path — so `back = [Edge { src: 2, dst: 0 }]` and `topo` returns
// `CycleErr::Cyclic` carrying that edge.
//
// Exit 42 iff all five properties hold; each carries its own exit code (1..5).

mod Main

// A cycle is a fair answer to a fair question, so it is RETURNED. The payload
// is the edge that closed the cycle — structured data the caller computes with
// ("which dependency is circular?"), which is exactly what docs/types.md ·
// "Error variant shape" says belongs in a payload rather than in prose.
//
// The prose half — *this edge points back at a node still on the walk's current
// path, so the graph has a cycle* — belongs in the `hint` that `composes Error`
// contributes. That field does not exist yet (`trap.md` · "`composes Error`
// contributes no fields"), so the variant carries its `Edge` and nothing else.
data CycleErr composes Error {
  Cyclic(Dfs::Edge)
}

// Reverse a list. `[..init, y]` binds everything-but-the-last and the last;
// putting the last first and reversing the init is the definition, and there is
// no accumulator, no index and no length probe.
fn rec<13> reverse(xs: List<Int, 12>) -> List<Int, 12> =
  match xs {
    [] -> []::List<Int, 12>,
    [..init, y] -> [y] ++ reverse(init)
  }

// A topological order, or the edge that proves there is none.
//
// The whole algorithm is these four lines: walk the graph once, and if no edge
// pointed back at a node still on the path, the reverse of the finish order is
// a topological order. Both halves of that sentence are read off ONE `Dfs::Walk`.
fn topo(g: Dfs::Graph) -> List<Int, 12> or CycleErr = {
  let w = Dfs::walk(g);
  match w.back {
    [] -> reverse(w.postorder),
    [e, ..rest] -> CycleErr::Cyclic(e)
  }
}

// ── The fixtures ────────────────────────────────────────────────────────────

fn dag() -> Dfs::Graph =
  Dfs::Graph {
    nodes: [
      Dfs::Node { id: 0, name: "parse"::String<8> },
      Dfs::Node { id: 1, name: "check"::String<8> },
      Dfs::Node { id: 2, name: "lower"::String<8> },
      Dfs::Node { id: 3, name: "codegen"::String<8> },
      Dfs::Node { id: 4, name: "link"::String<8> },
      Dfs::Node { id: 5, name: "layout"::String<8> },
      Dfs::Node { id: 6, name: "lex"::String<8> }
    ]::List<Dfs::Node, 12>,
    edges: [
      Dfs::Edge { src: 0, dst: 1 },
      Dfs::Edge { src: 0, dst: 2 },
      Dfs::Edge { src: 1, dst: 3 },
      Dfs::Edge { src: 2, dst: 3 },
      Dfs::Edge { src: 2, dst: 5 },
      Dfs::Edge { src: 3, dst: 4 },
      Dfs::Edge { src: 5, dst: 4 },
      Dfs::Edge { src: 6, dst: 0 }
    ]::List<Dfs::Edge, 12>
  }

// Three tasks that wait on each other. No order can satisfy all three.
fn cyclic() -> Dfs::Graph =
  Dfs::Graph {
    nodes: [
      Dfs::Node { id: 0, name: "a"::String<8> },
      Dfs::Node { id: 1, name: "b"::String<8> },
      Dfs::Node { id: 2, name: "c"::String<8> }
    ]::List<Dfs::Node, 12>,
    edges: [
      Dfs::Edge { src: 0, dst: 1 },
      Dfs::Edge { src: 1, dst: 2 },
      Dfs::Edge { src: 2, dst: 0 }
    ]::List<Dfs::Edge, 12>
  }

// ── The properties, in the language's own voice ─────────────────────────────

test fn orders_the_build() effect Assert {
  Assert::equal(topo(dag()), [6, 0, 2, 5, 1, 3, 4]::List<Int, 12>,
    "every edge u→v places u before v; lex leads because nothing depends on it");
}

test fn the_order_is_the_reverse_finish_order() effect Assert {
  Assert::equal(Dfs::walk(dag()).postorder, [4, 3, 1, 5, 2, 0, 6]::List<Int, 12>,
    "topological order is not a separate algorithm — it is this list, reversed");
}

test fn discovery_order_is_not_the_answer() effect Assert {
  Assert::equal(Dfs::walk(dag()).preorder, [0, 1, 3, 4, 2, 5, 6]::List<Int, 12>,
    "preorder puts 1 before 2, but 2 must come first — only postorder is sound");
}

test fn a_dag_closes_no_cycle() effect Assert {
  Assert::equal(Dfs::walk(dag()).back, []::List<Dfs::Edge, 12>,
    "an empty back-edge list is the proof that a topological order exists");
}

test fn a_cycle_is_returned_not_raised() effect Assert {
  Assert::equal(topo(cyclic()), CycleErr::Cyclic(Dfs::Edge { src: 2, dst: 0 }),
    "2→0 points back at a node still on the path; the caller matches the value");
}

// ── The same five properties, as a runtime-observable exit code ─────────────

fn main() -> Int {
  let w = Dfs::walk(dag());
  // Bound out of the scrutinee on purpose: a record literal directly in
  // `match <expr> {` is read as the match body's opening brace. See `trap.md` ·
  // "A record literal cannot stand in a match scrutinee".
  let closing = Dfs::Edge { src: 2, dst: 0 };

  match topo(dag()) {
    CycleErr::Cyclic(_) -> 1,
    order: List<Int, 12> -> match order == [6, 0, 2, 5, 1, 3, 4]::List<Int, 12> {
      true -> match w.postorder == [4, 3, 1, 5, 2, 0, 6]::List<Int, 12> {
        true -> match w.preorder == [0, 1, 3, 4, 2, 5, 6]::List<Int, 12> {
          true -> match w.back == []::List<Dfs::Edge, 12> {
            true -> match topo(cyclic()) {
              CycleErr::Cyclic(e) -> match e == closing {
                true -> 42,
                false -> 5
              },
              _ -> 5
            },
            false -> 4
          },
          false -> 3
        },
        false -> 2
      },
      false -> 1
    }
  }
}
