# Brain restructure

The project graph was used as a commit train. Six cleanup rounds on 2026-10-09 took it from 581 nodes to 321:
working state, commit restatements and duplicates forgotten, the rest given one of four kinds and a phase. What
the rounds could not settle alone is below. We take it one question at a time and resolve each fully; a resolved
item folds to one line with its outcome.

## A. Tensions between decisions

1. **Mutation spelling.** Built and in every test: `x with mut v`, `l[0][1] with mut l[0][1] ++ [2]`
   (append-spelling, nested-append-spelling). Wished: `mut l with 12`, opening `mut { … }` (mut-first-syntax,
   mut-with-survives, part of imperative-regions). nested-list-append still spells `l with mut l[0][1] ++ [2]`.
2. **CLI verbs.** cli-frozen ("no new verbs unless the user says so") and cli-three-verbs stand beside ckc-memory
   (asked for) and ckc-flow-verb (asked for?).
3. **Recursion.** recursion-refused is in place (E0901 on every cycle); recursion-allowed plans rec<N> and tail rings.
   Nothing says when one ends and the other starts.
4. **Async.** single-flow-of-data says no sharing and no async until actors land; the full actor and await design
   sits beside it.
5. **Binding.** binding-pattern (`| n =>` binds the whole value) against typed-whole-binding (a whole binding needs a
   type).

## B. Nodes left untouched: the judge would cost the owner's words

6. nested-list-append: still needed beside nested-append-spelling?
7. node-roundtrip: "for now they must be equal"; does it still hold?
8. not-is-logical: "we do not need not in guards ... but it exists".
9. passed-fn-effects: "try that first, larger examples may change it later".
10. plex-wire-format: a ruling to make our own wire format, or a belief?
11. stateful-instances-split: a ruling against a compiler check?
12. tricks-become-trivial: a lasting principle, or a remark?
13. value-parameters: three wordings keeping the `greet<N>` example refused.
14. Words already lost to the judge in round 3: imperative-regions dropped "we should really think about it";
    hp-rewrites-source dropped "the knife cuts both ways". Put back?

## C. Whys the judge refused (now phase idea)

15. ckc-run-report, cli-frozen, convert-between-domains, died-envelope, delete-unneeded, conclusive-tests,
    effect-before-arrow, for-index-is-int, mailbox-memcopy, one-completeness-for-variants-and-members,
    receiver-exact-by-design, unused-mut-refused ("because the compiler checks which variables are marked mut but
    never changed"), variant-binding-pattern ("because we have no shadowing"). The owner's why, or a judge too
    strict on rulings?

## D. Open questions, taken out of the graph

Compiler and language:

16. append-is-not-concat: a `with mut` append keeps the list's bound and raises when full, Concat adds the bounds;
    conflicts with types-hard-values-soft?
17. ckc-append-to-slot-refused: is `rows[0] with mut rows[0] ++ [v]` legal? Refused today.
18. dead-branch-effects-cycles: calls in a known-dead branch no longer count toward effect rows and cycle refusal.
    Right?
19. record-shadows-stdlib: refuse a record named like a stdlib type? It used to be allowed as shadowing.
20. temporaries-in-region: do temporaries get region slots after the named locals, reported as one span?
21. unused-argument-still-runs: does an argument whose parameter is never read still take a slot, so it can raise,
    unless it is an integer literal?
22. literal-as-const-open: should an immediate operand remove one word from call_inlines_a_leaf?
23. leaf-ir-naming-gap: only iadd, slt and ult lower; the other Floor leaves need an IR naming decision.
24. namespace-layering-gap: who owns the shared root types?
25. checker-cycle-wiring: the ExpectedTypes/RecordLiterals cycle is wired with a null-then-assign lambda.
26. lambda-glue-cycles: forward-referenced lambdas hide cycles from cka; acceptable?
27. image-alignment: is the 64-byte actor-line alignment needed?
28. layout-report-walk-blocked: probably dead with shotgun-dispatch folded.

Actors and the web:

29. await fan-out: `await all` / `await race` over two sends?
30. bad input: JSON or props overflowing String<N> or missing a field answer 400 before the verb runs?
31. cktest format for http request and response lines and crash scenarios?
32. config effect syntax: `Terminal { provider: Console }` or `Terminal <- Console`?
33. crash loop: are restarts counted, and what does the Supervisor do when an actor keeps crashing?
34. an opt-in handler for a flushed await, for retry or fallback?
35. lost update: a field read before an await and written after it, a compile error?
36. actors in different OS processes: shared memory before a mailbox memcopy works?
37. path checks: `{id}` against props, Request<U> inferred from the path, a static router table?
38. reading state: `receive<Read>` returning Int, or `Add { by: 0 }` as in the example?
39. one actor with both receive functions and web verbs?
40. replay: always on with restartOnCrash, or its own setting?
41. Request headers, and how a response sets its own?
42. send naming: `Supervisor::SendMessage<Tally>(m)` or `Message::SendMessage<Tally>(m)`?
43. event loop: ready slots in arrival order or round robin per receive?
44. an await on a slow actor that never crashes: time out, or wait forever?
45. wire between servers of one release: plex bytes plus a layout hash, MessagePack-like only across versions?

## E. Owner-named nodes forgotten (veto any)

46. book-scares-agents, delete-book-move-examples, drop-outcome (done in d4dfb74c); catch-all-on-data (answered by
    typed-whole-binding); cka-fix-lcom4, cka-violations-are-ours (cka work); keep-pushing-dlm, next-reading-files,
    next-traits, order-control-data, traits-split, real-solution-over-interfaces (done work orders);
    non-tail-recursion-open (answered by recursion-allowed); stored-path-hard-part (answered by stored-path-rule);
    more-actors, no-reply-plumbing, value-vs-type-operators, effects-zero-cost (folded into the node they repeated);
    compiler-layout (superseded by compiler-layer-order).

## F. Beyond this project

47. Global and personal still hold 93 nodes on old kinds and 35 decisions without a phase.
48. The brain's own gate is red: the rebuilt cka refuses its architecture.toml (owner reworking cka).
