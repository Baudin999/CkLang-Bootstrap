# Brain restructure

The project graph was used as a commit train. Six cleanup rounds on 2026-10-09 took it from 581 nodes to 321:
working state, commit restatements and duplicates forgotten, the rest given one of four kinds and a phase. What
the rounds could not settle alone is below. We take it one question at a time and resolve each fully; a resolved
item folds to one line with its outcome.

## A. Tensions between decisions

1. ~~Mutation spelling~~ resolved: `mut x with 3`, old spelling forgotten everywhere, `mut { … }` blocks, `mut for`; mutation is explicit, not feared
   (mutation-spelling).
2. ~~CLI verbs~~ resolved: everyday tools and language tools, a verb comes or goes only on the owner's word (cli-frozen).
3. ~~Recursion~~ resolved: tail calls through a ring, rec<N> with a proven depth, every other kind disallowed
   (recursion-allowed).
4. ~~Async~~ resolved: between awaits a call is one single flow of data; a plex per concurrent call shares nothing;
   actor fields are a free for all (single-flow-of-data, actor-fields-free-for-all).
5. ~~Binding~~ resolved, no tension: both are catch-alls; `| n: Int =>` binds the rest, `| _ =>` cannot be read
   (binding-pattern, typed-whole-binding).

## B. Nodes left untouched: the judge would cost the owner's words

6. ~~nested-list-append~~ resolved: superseded by nested-append-spelling.
7. ~~node-roundtrip~~ resolved: equal until a formatter and a sugar resolver rewrite source (resolve-on-save).
8. ~~not-is-logical~~ resolved: a concept with its why.
9. ~~passed-fn-effects~~ resolved: an idea, the hedge kept.
10. ~~plex-wire-format~~ resolved: plex bytes plus a layout hash, MessagePack-like across versions.
11. ~~stateful-instances-split~~ forgotten: each instance owning its fields is what an instance is, nothing to decide.
12. ~~tricks-become-trivial~~ forgotten: offhand, not testable.
13. ~~value-parameters~~ resolved: a concept, the example kept.
14. ~~Lost words~~ resolved: hp-rewrites-source says the compiler writes optimized source back to the file;
    imperative-regions moot, the block is designed.

## C. Whys the judge refused (now phase idea)

15. Whys written in: effect-before-arrow, variant-binding-pattern, unused-mut-refused, mailbox-memcopy, died-envelope,
    receiver-exact-by-design, one-completeness-for-variants-and-members, convert-between-domains, cli-frozen;
    for-index-is-int forgotten. conclusive-tests rests on proof-leaves-gaps. ckc-run-report and delete-unneeded concrete with their whys. Group C done.

## D. Open questions, taken out of the graph

Compiler and language:

16. ~~append-is-not-concat~~ resolved: an append not proven to fit is a compile error, never a run-time raise
    (append-must-fit, cklang-domains). Every run-time raise goes the same way
    (no-runtime-raise); an actor is the failure boundary (actors-are-failure-boundaries). The 11 cktests pinning
    exit 101 are the code's lag, a slice for later.
17. ~~slot append~~ resolved: legal, nested-append-spelling; a refusal in code is a bug.
18. ~~dead-branch calls~~ resolved: no effects, no cycles, still type-checked (dead-branch-no-calls).
19. ~~record-shadows-stdlib~~ resolved: refused, no shadowing, period (no-shadowing).
20. ~~temporaries-in-region~~ resolved: temporaries take real homes, so ckc memory shows a line per slot
    (memory-shows-every-slot); the one-span report is a slice for later.
21. ~~unused-argument-still-runs~~ resolved: an argument passes as its expression, unread costs nothing
    (argument-is-its-expression).
22. ~~literal-as-const-open~~ dead: constants are immediates since 37784c48.
23. ~~leaf-ir-naming-gap~~ dead: every integer Floor leaf lowers as one IrLeaf since 64346a14.
24. ~~namespace-layering-gap~~ dead: foundation owns shared types, the root holds no code (compiler-layer-order).
25. ~~checker-cycle-wiring~~ dead: ExpectedTypes and the null-then-assign lambda are gone.
26. ~~lambda-glue-cycles~~ dead: a back-edge handed in as a function is the chosen way (parts-passed-in); cka is
    being reworked.
27. image-alignment: parked with actors.
28. ~~layout-report-walk-blocked~~ dead: a cka limit, cka is being reworked.

Actors and the web, parked by the owner: far away, the core is clear. Also asserts-crash (actor or application?).

29. await fan-out: `await all` / `await race` over two sends?
30. bad input: JSON or props overflowing String<N> or missing a field answer 400 before the verb runs?
31. cktest format for http request and response lines and crash scenarios?
32. config effect syntax: `Terminal { provider: Console }` or `Terminal <- Console`?
33. crash loop: are restarts counted, and what does the Supervisor do when an actor keeps crashing?
34. an opt-in handler for a flushed await, for retry or fallback?
35. ~~lost update~~ resolved: no check, actor fields are a free for all (actor-fields-free-for-all).
36. actors in different OS processes: shared memory before a mailbox memcopy works?
37. path checks: `{id}` against props, Request<U> inferred from the path, a static router table?
38. reading state: `receive<Read>` returning Int, or `Add { by: 0 }` as in the example?
39. one actor with both receive functions and web verbs?
40. replay: always on with restartOnCrash, or its own setting?
41. Request headers, and how a response sets its own?
42. send naming: `Supervisor::SendMessage<Tally>(m)` or `Message::SendMessage<Tally>(m)`?
43. event loop: ready slots in arrival order or round robin per receive?
44. an await on a slow actor that never crashes: time out, or wait forever?
45. ~~wire between servers~~ resolved by plex-wire-format.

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
