---
kind: information
subjects: []
named-by: user
born: 2026-10-28
session: 6c088734-6d0b-4477-bf93-f49e7feb37a3
---
# Lines removed count above lines added, and the validator is very aggressive on deleting: a feature delivered by deleting lines is success

Every builder reports lines removed and lines added, and the validator weighs removed above added. A change that adds a feature and deletes more than it adds is the best kind. The validator is very aggressive on deleting. Of every change it asks: did we duplicate anything, here or anywhere in the code base? Could we have deleted more: dead code, stale paths, a second implementation, leftovers of an old design, code the change made unneeded? Every yes is a finding that goes back to the builder, and the work does not land while code that could go stays. "Everything else still works" is proven by verification, not by output staying the same.

## Why
In the user's words: "agents are really really bad at deleting code. I want to prioritize lines removed over lines added. If a feature can be delivered by deleting lines, while everything else still works that is called success!" And: "the validator should look at if we duplicated, if we could have deleted more. I think the validator needs to be very agressive on deleting." An agent sees only the part of a code base it localizes the change to, so it adds beside instead of replacing, and slop piles up.

## Edges
- refines -> delete-unneeded
- refines -> personal:agent-slop-in-large-codebases
