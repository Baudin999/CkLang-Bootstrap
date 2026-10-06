# Run — algorithms_DFS

Carried over from the retired `algorithms_dfs_run.rs`, which asserted this by hand.

The **depth-first search** gate: the first ALGORITHM stone — the textbook
three-colour DFS (CLRS) over a 12-node directed graph, written as pure VALUE
code (`data Colour`, a `record Walk`, `fn rec<N>` recursion, node sets as
`Int`s) with no `Region`, no load, no store and no syscall anywhere in it —
compiles, links freestanding, and walks both components of its fixture graph
in exactly the right order.

One fixture, exiting **42**:

- `algorithms_DFS` — the graph is a total function (`neighbours(v)` is the
SET of nodes `v` points at), two disjoint components: A, reachable from 0,
carrying a back edge (8→0) and a diamond (3→6, 4→6), and B, the
9→10→11→9 cycle A cannot reach. Each walk returns its whole state as a
`Walk` — the discovered and finished sets, a base-16 DIGEST of the
preorder (`order * 16 + v` per discovery), and the number of edges that
found a GREY endpoint (a back edge — i.e. a cycle). Exit 42 pins eight
properties (1..8 name the broken one): A's preorder is exactly
`0 1 3 6 8 4 2 5 7` (0x13684257 = 325599831) over 9 nodes with
`discovered == finished` (nothing stranded mid-walk), exactly ONE back
edge, and no leak into B; B's preorder is `9 10 11` (0x9AB = 2475) with
its own single back edge and no leak into A.

Verified by mutation, not just by passing: exploring neighbours DESCENDING
instead of ascending keeps every count intact and breaks only the preorder
digest (exit 1), and collapsing GREY into BLACK — the one step that
distinguishes "on the current path" from "already finished" — loses the
cycle and breaks only the back-edge check (exit 4).

The bounds are the walk's exact arithmetic: `rec<13>` because only a White
node recurses deeper, so a chain of frames is a chain of distinct nodes (≤12)
plus the terminal frame that finds a Grey or Black one, and `while<12>` for
the neighbour fold. The `while<12>` is policed for real (`while<N>` raises
`IterationBound::Exceeded`; `while_bound_exceeded` gates it); `rec<13>` only
SIZES the reservation today — recursion past a declared `rec<N>` is not
detected at runtime (verified: a `rec<3>` cycle recursing ten deep runs to
completion), so this gate's teeth against a descend-into-non-White
regression are the exit code, not the bound.

Freestanding "Done when" properties mirror `let_mut_run.rs`: empty NEEDED,
empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host binutils
(`readelf`, `nm`) are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe and
leak-free.

```run
exit: 42
```
