---
kind: information
subjects: [mutation-and-lists]
named-by: user
born: 2026-10-28
session: 6c088734-6d0b-4477-bf93-f49e7feb37a3
---
# A list is allocated in full with one occupancy bit per slot: len() is its slots, pos() the first empty one, xs[i] an Option

`List<Int, 6>` has 6 slots, all allocated from the start, and `xs.len()` is 6. `size_of()` is not a second name for it; one thing has one name. The list's header holds one occupancy bit per slot, packed together: 0 is empty, 1 is filled. A bit in front of each slot would cost a whole aligned word per slot.

```
let mut xs: List<Int, 6> = [1, 2, 3];
xs.len()       // 6
xs.pos()       // 3: the first empty slot, where the next append writes
mut xs {
   match xs.append([4, 5]) {   // fills from pos() and sets those bits
   | Unit => {}
   | full: CollectionFull => {} // nothing written: the items did not all fit
   }
}
xs.clear()     // clears every bit
xs.clear(2)    // clears one bit
xs[5]          // Option<Int>: None when the bit is 0, Some when it is 1
```

The same with records:

```
record Address { street: String<32>, house_number: Int }
record Person { first_name: String<16>, last_name: String<16>, age: Int, address: Address }

let mut people: List<Person, 3> = [
   Person { first_name: "Ada", last_name: "Lovelace", age: 36,
            address: Address { street: "St James's Square", house_number: 12 } },
   Person { first_name: "Alan", last_name: "Turing", age: 41,
            address: Address { street: "Adlington Road", house_number: 43 } }
];
people.len()   // 3: three Person slots, all allocated
people.pos()   // 2: slot 2 is the first empty one
people.clear(0)
people.pos()   // 0: the hole at slot 0 is now the first empty one
mut people {
   match people.append([Person { first_name: "Grace", last_name: "Hopper", age: 85,
                             address: Address { street: "Arlington", house_number: 1 } }]) {
   | Unit => {}                 // fills slot 0, the first hole; pos() is 2 again
   | full: CollectionFull => {}
   }
}

match people[1] {
   | Some(p) => p.address.street     // "Adlington Road"
   | None => "nobody here"
}
```

Each Person slot holds the whole record in place, strings included, and each of its strings carries its own occupancy bits. `people[2]` is `None` until something is written there.

A written 0 is a value, never emptiness: `[1, 2, 0]` has three filled slots. Emptiness comes only from the bits. Reading a slot checks its bit at run time; where the prover knows the bit is set, a MIR pass folds the Option away, so no tag is built and no branch runs. An index past `len()` is proven in bounds or refused, as before. Finding the first empty slot is one count-trailing-zeros per 64 slots. Strings work the same way.

Until that MIR pass exists, every `xs[i]` is an `Option<T>` the program matches; the fold is an optimisation that comes later, like the call pass.

A `for` over a list skips the holes: `for n in xs` and `for (n, i) in xs` visit the filled slots only, `n` is a plain `T` and `i` is the slot's own index. To visit every position, holes included, count over the slots: `for i in xs.len() { xs[i] ... }`, where each `xs[i]` is the slot's Option.

An append fills the list's own free slots and keeps its type; `a ++ b` is Concat, which makes a new `List<X, N + M>` and
changes neither list.

A `String<N>` is a `List<byte, N>`, not a type of its own, so a type match cannot tell them apart.

Clearing and appending are mutations. A clear is written `mut xs with xs.clear(2);`, or inside a region of the list, `mut xs { xs.clear(2); xs[3] = 26; }`; the examples above write the bare `clear` for short. An append is a call in a region that writes its receiver, and its answer, `Unit or CollectionFull`, is matched, as `append-must-fit` says. `clear()` and `clear(i)` are one name with two parameter lists.

An append works out its elements first and changes the list after, left to right: `xs.append([10, xs.pos()])` in a region of `[1, 2, 3]` writes `1, 2, 3, 10, 3`. A loop may not append to or clear the list it walks.

## Why
The user settled it through the questions: a list's length is its slots, because it is allocated in full; where we are is a position of its own; and emptiness needs a real mark, not a value that might be a written 0. In the user's words: "could we put a bit in front of the slot? 0 empty, 1 not empty ... This will help us find the first empty hole." And: "xs[5] returns an Option<Int>; at runtime it checks the bit, 0 return None, 1 return Some<Int>." And: "this is also how strings work". On loops: "`for` skips the holes, if you want to find all the holes, you use: `for i in xs.len() { xs[i] .... }` that way you iterate over all positions".

 On append and Concat: "++ is Concat", and the in-place fill is `append`.

 On clear: "no implicit clear, we are mutating the list", and "keep xs.clear(2)". The append order and the loop rule follow `left-to-right-order` and `list-shape-fixed-while-used`.

## Edges
- refines -> list-definition
- refines -> write-anywhere-in-bounds
- refines -> string-is-list
