# Traps — fibonacci

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`fibonacci/` is a `.ckh`/`.ck` regular-module pair plus an app, and it is almost
all the way there: with `"""` module prose lexed, closure resolution landed, and
the boolean-`match` / `for-in` / turbofish-literal surface all parsing, the
`Fib` module is **clean both ways** and every cross-module `Fib::*` name in the
app resolves. What remains is one straggler:

- **Unresolved stdlib `Show`.** The app renders each `u64` for its log line and
  its assertion message with `Show::show`, but the single-file loader can't yet
  resolve the stdlib `Show` trait (the stdlib-unit slice is unbuilt) — the same
  gap counter/ and calc/ trap for their own `Show::show`. Each of the three call
  sites surfaces one `E0301`.

That ratchets away when stdlib resolution lands; the source itself invents
nothing (it is reference material, cited inline). `Fib.ck` and `Fib.ckh` carry no
heading here because they are already clean — a file with no diagnostics is
omitted, and the harness asserts it stays clean.

### Main.ck

```trap
E0301: 29, 30
E0301: 30, 37
E0301: 73, 58
```
