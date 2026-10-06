# Handoff: the rewrite of ckc, 2026-10-06

Branch `rewrite`. master still holds the Rust ckc and cuts pins; leave it.
64+ commits today. The compiler is ~8,450 lines (`src/CkLang.Compiler`, `src/CkLang.CLI`), 97+ cktests green.
The graph (`docs/brain`) holds every ruling in the owner's words: `brain walk project:finish-line`, `project:four-pillars`.

## Why this session was so productive

1. **We deleted instead of mutating.** Claude writes well and mutates badly, so the old compiler went, whole.
   The CkLang (cktests, examples, the stdlib) stayed as the spec; old material was parked, never lost.
2. **The owner designs, the workers build.** Every design question was settled in conversation, in the owner's words,
   written to the graph at once. Workers got narrow prompts carrying that past, and stopped and handed back on any
   design question instead of guessing. No worker decided the language.
3. **Vertical slices, one worker at a time.** Each slice ran end to end, was pinned by cktests, and kept every other
   output byte-identical. Every claim was checked by the brain before it reached the owner.
4. **The routine: a fresh reviewer after every slice.** "Is anything implemented twice, and what can go?" Its findings
   became the next slice, before any new feature. It caught every seed of the old horror (two grammars, a second
   parser, binding three times, a dead-branch bug) while it was still a few lines. Now in CLAUDE.md.
5. **Machines hold the rules, not promises.** cka with architecture.toml, check-layers.sh (one direction),
   check-owners.sh (one owner per concept, proven by planted violations), the exact round trip, `catch` only in the
   driver. "One concept, one owner, one path" became a red gate, not a hope.
6. **The language made it easy.** Static memory, no heap, no async, effects resolved at compile time: aliasing,
   escape analysis, inlining and DI became trivial. Calls substitute, inline or wrap; effects cost nothing at run time.
7. **Small honest numbers.** Net lines reported every slice; when they grew, a review asked what could go.

## Where we stopped

A worker was finishing the review fixes of the `for` slice (b830d073): the E0772 index-place hole, the comprehension
filter reusing BranchLowering, the dead `for` guard, one element-address helper, one E0715. Check its commits first
(`git log --oneline b830d073..HEAD`), run `scripts/test.sh`, and if its work is half done, finish or revert it.

## Delivered

Records, `List<T, N>`, `String<N>` = `List<byte, N>` inline; a static image, no stack (`ckc memory`).
Calls: substitute / inline / wrap with reasons (`ckc flow`), aggregates by place, recursion E0901.
Effects and DI: `effect`, `provides`, `config.dev.ck`, direct rows (E0413/E0509). Traits: `trait`/`impl`,
`Trait<T>::m(x)`, `x.m()`, coherence E0709, ambiguity E0729. Every integer Floor op. `if`/`else if`/`else`.
`for n in l`, `for i in N`, `for (n, i) in l`, comprehensions `[for n in l if c => e]`, the `with mut` append.
Known values fold (literals, immutable lets); known raises are refused at compile time (E0764, E0771).
`ckc run <file.cktest>` runs a single test.

## Open questions for the owner (decide before building on them)

1. **The append vs "types are hard":** `even ++ [i]` has bound 13 and can't fit 12.
   Brain recommends: strict, made legal by the integrity check counting the loop; never a run-time raise.
2. Does a raising branch fit any type (`if fd < 0 { Panic::raise(…) }`)? Brain: yes.
3. Should dead-branch calls still count for effect rows and recursion? Brain: yes, rows and cycles read the source.
4. cka: literals in format strings, visitor interfaces over 10 members, LCOM4 and private helpers; three times a
   gate pushed the code worse. Brain: fix cka itself.
5. The three remaining aggregate copies (`let b = a`, `let mut b = a`, `xs with mut f(xs)`).

## Next, in the owner's order

`data` (a union of records; `data Option<T> = | Some<T> | None`, more params written out) with `Option` in the
stdlib, then `match`, then generic guards (`where T is …`), then the integrity check. Then `reading_files`.

## House rules that bind every worker

No new CLI verbs or flags (frozen). Never edit `src/architecture.toml` to pass. Never edit `tests/stdlib_parked`.
One build at a time through `scripts/dotnet-guard.sh` or `scripts/test.sh` (dying CPU). Stage only your own paths.
The owner owns the language; workers stop on design questions.
