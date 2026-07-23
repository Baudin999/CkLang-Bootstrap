# Traps — fibonacci

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`fibonacci/` is a `.ckh`/`.ck` regular-module pair plus an app, and it is now
**clean both ways**: with `"""` module prose lexed, closure resolution landed,
the boolean-`match` / `for-in` / turbofish-literal surface all parsing, and the
bare `Show::show(x)` trait-call surface resolving (its type parameter inferred
from the argument, dispatched through coherence), every name in the app resolves.

The former straggler — the three `Show::show` sites that surfaced `E0301` while
the bare trait-call form was unresolved — closed when that surface landed (the
same fix counter/ and calc/ rely on). Each `.ck` file is clean, so none carries a
heading here; the harness asserts they stay clean.
