// algorithms_BST_trapped — a binary search tree in the FULL INTENDED CkLang.
// The other four algorithm apps are built on `List` / `Map` / `Set`; this one
// is built on a SELF-RECURSIVE `data` SUM, which is the one shape none of them
// reach and the one that asks the hardest question about the language.
//
// THE TYPE IS COPIED VERBATIM FROM THE DOCS. docs/types.md:111 declares
//
//     data Tree<T> { Leaf, Node(Tree<T>, T, Tree<T>) }
//
// under "Generics", as an ordinary example of a `data` declaration. This app
// writes exactly that (monomorphic in `Int`, so that `Ord` is the Prelude's own
// `impl Ord<i64>` rather than the not-yet-dispatchable generic bound that
// `algorithms_MergeSort_trapped` runs into). It is the language's own example,
// not an import from another language.
//
// AND YET IT HAS NO CALCULABLE SIZE. docs/types.md · "Collections carry a
// maximum size" makes the bound mandatory *because* "a record's max size is the
// sum of its fields' max sizes … the compiler computes the arena size per actor
// by walking these bounds", and docs/stdlib.md:445 records what the calculator
// actually does with a type like this one: "`Ty::Unknown`/`Var`/`Fn`/`Error`/
// named-payload-variant/**recursive-type** all reported unbounded, never
// guessed." `rec<N>` bounds the RECURSION — how deep a call chain may go — and
// it is enforced nowhere near the type. So the flagship `data` example in the
// type documentation is a value whose size the memory model cannot compute.
//
// That is this app's finding, and it is a QUESTION FOR THE OWNER, not a
// proposal: `List` carries its bound (`List<Int, 12>`), `while` carries its
// bound (`while<128>`), recursion carries its bound (`rec<13>`) — and a
// recursive `data` carries none. Every other bounded-everything hole in the
// language is closed by a declared number in the syntax. This app does NOT
// invent a spelling for the missing one; see `trap.md` · "A recursive `data`
// has no declared bound".
//
// WHAT THE APP ITSELF SHOWS OFF, which is a lot:
//
//   * `match` ON A SUM WITH POSITIONAL PAYLOADS, three subtrees deconstructed
//     in the pattern (`Tree::Node(l, x, r)`), with `when` guards choosing the
//     branch. `insert` is four arms and reads as the definition of a BST.
//   * THE SHAPE IS THE INVARIANT. Nothing checks that the left subtree holds
//     smaller keys; `insert` is the only constructor and it cannot build a tree
//     that violates the order. `inorder` then returns the keys ascending
//     *because* of the shape, which is why property 1 below is both "the
//     traversal works" and "the tree is well-formed".
//   * DUPLICATES ARE ABSORBED BY THE FOURTH ARM, not by a membership probe
//     before inserting. `v < x` and `v > x` are the two recursive arms; what
//     remains is `v == x`, and the tree is returned unchanged. Set semantics
//     fall out of exhaustiveness.
//
// RECURSION BOUNDS, derived: the fixture inserts 8 keys, so no path can be
// longer than 8 nodes and every walk down the tree is `rec<9>`; folding
// `insert` over a `List<Int, 16>` is one activation per element, `rec<17>`.
//
// THE ANSWERS, hand-derived (no compiler ran these). Insert 5, 3, 8, 1, 4, 7,
// 9, 3 into an empty tree, in that order:
//
//                    5              5 is the root (first key in)
//                  /   \            3 < 5 → left      8 > 5 → right
//                 3     8           1 < 3 → left·left 4 > 3 → left·right
//                / \   / \          7 < 8 → right·left
//               1   4 7   9         9 > 8 → right·right
//                                   3 == 3 → absorbed, tree unchanged
//
//   inorder → left, key, right at every node:
//     left of 5  = inorder(3) = [1] ++ [3] ++ [4] = [1, 3, 4]
//     right of 5 = inorder(8) = [7] ++ [8] ++ [9] = [7, 8, 9]
//   ⇒ inorder = [1, 3, 4, 5, 7, 8, 9]        — seven keys, not eight
//   ⇒ height  = 3   (5 · {3,8} · {1,4,7,9})
//   ⇒ member 4 = true, member 6 = false
//
// Exit 42 iff all five properties hold; each carries its own exit code (1..5).

mod Main

// A binary search tree over `Int`, in the shape docs/types.md:111 declares.
// `Leaf` is the empty tree; `Node` carries its left subtree, its key, and its
// right subtree, positionally.
data Tree {
  Leaf,
  Node(Tree, Int, Tree)
}

// Insert a key. The two ordering arms recurse into one side and rebuild the
// node around the result; the third arm is `v == x` and returns the tree
// untouched, which is what makes the structure a SET rather than a multiset.
// Nothing here checks the search invariant — `insert` is the only way to build
// a tree, so the invariant is a property of this function, not of the type.
fn rec<9> insert(t: Tree, v: Int) -> Tree =
  match t {
    Tree::Leaf -> Tree::Node(Tree::Leaf, v, Tree::Leaf),
    Tree::Node(l, x, r) when v < x -> Tree::Node(insert(l, v), x, r),
    Tree::Node(l, x, r) when v > x -> Tree::Node(l, x, insert(r, v)),
    Tree::Node(l, x, r) -> Tree::Node(l, x, r)
  }

// Fold `insert` over a list of keys — the whole "build a tree" operation.
fn rec<17> grow(t: Tree, keys: List<Int, 16>) -> Tree =
  match keys {
    [] -> t,
    [k, ..rest] -> grow(insert(t, k), rest)
  }

// Is `v` in the tree? The search invariant means one comparison discards half
// the remaining tree, and that is the entire reason the structure exists.
fn rec<9> member(t: Tree, v: Int) -> Bool =
  match t {
    Tree::Leaf -> false,
    Tree::Node(l, x, r) when v < x -> member(l, v),
    Tree::Node(l, x, r) when v > x -> member(r, v),
    Tree::Node(l, x, r) -> true
  }

// Left, key, right. For a search tree this is the sorted order, so `inorder`
// is simultaneously the traversal and the proof that the shape is right.
fn rec<9> inorder(t: Tree) -> List<Int, 16> =
  match t {
    Tree::Leaf -> []::List<Int, 16>,
    Tree::Node(l, x, r) -> (inorder(l) ++ [x]) ++ inorder(r)
  }

// The longest root-to-leaf path, in nodes. `Leaf` is height 0.
fn rec<9> height(t: Tree) -> Int =
  match t {
    Tree::Leaf -> 0,
    Tree::Node(l, x, r) -> 1 + taller(height(l), height(r))
  }

fn taller(a: Int, b: Int) -> Int =
  match a > b {
    true -> a,
    false -> b
  }

// ── The fixture ─────────────────────────────────────────────────────────────

// 3 appears twice on purpose: the second one must be absorbed.
fn keys() -> List<Int, 16> =
  [5, 3, 8, 1, 4, 7, 9, 3]::List<Int, 16>

fn tree() -> Tree = grow(Tree::Leaf, keys())

// ── The properties, in the language's own voice ─────────────────────────────

test fn in_order_traversal_is_the_sorted_keys() effect Assert {
  Assert::equal(inorder(tree()), [1, 3, 4, 5, 7, 8, 9]::List<Int, 16>,
    "left-key-right over a search tree IS the ascending order — the shape sorts");
}

test fn a_present_key_is_found() effect Assert {
  Assert::equal(member(tree(), 4), true,
    "4 sits at left·right of the root and one comparison per level reaches it");
}

test fn an_absent_key_is_not_invented() effect Assert {
  Assert::equal(member(tree(), 6), false,
    "6 would sit between 5 and 7; the walk reaches a Leaf and stops");
}

test fn the_tree_is_balanced_enough_to_be_three_deep() effect Assert {
  Assert::equal(height(tree()), 3,
    "five, then {3, 8}, then {1, 4, 7, 9} — the insertion order happens to balance");
}

test fn a_duplicate_key_changes_nothing() effect Assert {
  Assert::equal(inorder(insert(tree(), 3)), inorder(tree()),
    "the third arm of `insert` is `v == x`, so a repeat is absorbed, not appended");
}

// ── The same five properties, as a runtime-observable exit code ─────────────

fn main() -> Int {
  let t = tree();

  match inorder(t) == [1, 3, 4, 5, 7, 8, 9]::List<Int, 16> {
    true -> match member(t, 4) {
      true -> match member(t, 6) {
        false -> match height(t) == 3 {
          true -> match inorder(insert(t, 3)) == inorder(t) {
            true -> 42,
            false -> 5
          },
          false -> 4
        },
        true -> 3
      },
      false -> 2
    },
    false -> 1
  }
}
