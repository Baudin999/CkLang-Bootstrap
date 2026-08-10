mod Dfs

// The bodies. Everything not named in `Dfs.ckh` is private by location — there
// is no `pub` keyword, so `visit` / `explore` / `cross` / `discover` / `finish`
// / `cycle` / `sweep` / `start` / `nothing` are module-private simply by being
// declared only here (docs/modules.md · "Visibility is structural").
//
// The whole search is four mutually-recursive functions, each with one job:
// `visit` walks a node (discover, cross its out-edges, finish), `explore` folds
// across a node's pending edges, `cross` decides ONE edge by the COLOUR of what
// it points at, and `sweep` restarts the walk at every node the previous starts
// did not reach. `rec<13>` bounds the cycle: only a White node is descended
// into, so a chain of activations is a chain of DISTINCT nodes (at most 12)
// plus the one that finds a non-White.

fn out_edges(g: Graph, v: Int) -> List<Edge, 12> =
  g.edges.filter((e: Edge) => e.src == v)

// White before the walk reaches it, Grey while it is ON the current path,
// Black once its whole subtree is finished. Two membership probes, no state.
fn colour(w: Walk, v: Int) -> Colour =
  match w.preorder.contains(v) {
    false -> Colour::White,
    true -> match w.postorder.contains(v) {
      false -> Colour::Grey,
      true -> Colour::Black
    }
  }

// The empty walk — nothing discovered, nothing finished, no cycle seen.
fn nothing() -> Walk =
  Walk {
    preorder: []::List<Int, 12>,
    postorder: []::List<Int, 12>,
    back: []::List<Edge, 12>
  }

// Discover `v`: it goes Grey, and joins the preorder.
fn discover(w: Walk, v: Int) -> Walk =
  w with { preorder: w.preorder ++ [v] }

// Finish `v`: it goes Black, and joins the postorder.
fn finish(w: Walk, v: Int) -> Walk =
  w with { postorder: w.postorder ++ [v] }

// Record the edge that found a node still on the current path.
fn cycle(w: Walk, e: Edge) -> Walk =
  w with { back: w.back ++ [e] }

// Walk `v`: discover it, cross every out-edge, finish it.
fn rec<13> visit(g: Graph, w: Walk, v: Int) -> Walk =
  finish(explore(g, discover(w, v), out_edges(g, v)), v)

// Fold the search across a node's pending edges, one at a time.
fn explore(g: Graph, w: Walk, pending: List<Edge, 12>) -> Walk =
  match pending {
    [] -> w,
    [e, ..rest] -> explore(g, cross(g, w, e), rest)
  }

// One edge, decided by the colour of what it points at. White descend, Grey
// record a back edge and stop — this is what makes the walk terminate on a
// cycle — Black ignore.
fn cross(g: Graph, w: Walk, e: Edge) -> Walk =
  match colour(w, e.dst) {
    Colour::White -> visit(g, w, e.dst),
    Colour::Grey -> cycle(w, e),
    Colour::Black -> w
  }

// Start a walk at `v` unless a previous start already reached it.
fn start(g: Graph, w: Walk, v: Int) -> Walk =
  match colour(w, v) {
    Colour::White -> visit(g, w, v),
    Colour::Grey -> w,
    Colour::Black -> w
  }

// Restart at every node of the table, in order, so a graph with several roots
// or several components is covered in ONE call.
fn rec<13> sweep(g: Graph, w: Walk, pending: List<Node, 12>) -> Walk =
  match pending {
    [] -> w,
    [n, ..rest] -> sweep(g, start(g, w, n.id), rest)
  }

fn walk(g: Graph) -> Walk = sweep(g, nothing(), g.nodes)
