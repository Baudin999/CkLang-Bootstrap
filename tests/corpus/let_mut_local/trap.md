# Traps — let_mut_local

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each ` ```trap ` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

`let_mut_local/` is the in-place mutable-local stone. Its source is the *full
intended* form — `let mut i: Int = 3; i with mut 6;` — and it hits **three**
bootstrap gaps, of which only the first reaches a front-end diagnostic (and so a
`trap` block); the other two are recorded here in prose because parsing dies
before they are reachable.

## Gap 1 — no `let mut` binding form (FRONT-END, trapped below)

`parse_let_stmt` (`ck_parser/src/stmt.rs`) consumes `let` and then expects a
*pattern*; `mut` is not a pattern-start (`ck_parser/src/pattern.rs` ·
`is_pattern_start` — only `Ident`/`_`/`[`/literals). So the binder `let mut i`
is rejected at the `mut` token and the parser's per-slot recovery cascades over
the rest of the binding, all anchored at line 38, col 7 (the `mut` keyword):

- `E0053` — expected pattern after `let`;
- `E0054` — expected `=` in let binding (recovery is still on `mut`, not `=`);
- `E0048` — expected expression (the initializer slot);
- `E0055` — expected `;` to terminate statement;
- `E0048` — expected expression (the trailing recovery).

The reads that follow (`i with mut 6`) are consumed inside this recovery and
emit nothing of their own yet. When the `let mut` parser slice lands, every trap
below goes `unfired` — delete them and this section, and expect the resolver's
`i`-related diagnostics (if any) to surface next; re-run the gate and declare
whatever it reports.

## Gap 2 — `with mut` on a local is `LowerError::WithMutTarget` (LOWERING, prose-only)

Not reachable while Gap 1 stands (the corpus front-end gate stops at resolve,
and parsing dies first), so it carries no `trap` line. Once `let mut` parses and
resolves, `i with mut 6` lowers through `ck_lower/src/lower/state_lower.rs`,
whose `state_field_offset(target)` returns `None` for a local and raises
`LowerError::WithMutTarget` (`ck_lower/src/lower/error.rs`): `with mut` lowers
ONLY onto an armed actor `state` field this slice — `let mut` locals and
`Buffer` builders ride the **M4 ownership-checker** slice
(`docs/impl/memory-model/M4-ownership-checker.md`). When M4 lands, this section
is struck and the app compiles + runs clean.

## Gap 3 — no Int→String formatter (OBSERVATION, prose-only)

The `// stdlog out i` lines are comments, not source, so they trap nothing. They
mark the intended observation, which needs an `Int`→`String` formatter the
freestanding path lacks (logging is `Log::info(String)`). Until it lands, the
app's eventual observable check is its return value: switch the head to
`fn main() -> Int` ending in `i` so the process exit code is the mutated `6`.

### Main.ck

```trap
E0053: 38, 7
E0054: 38, 7
E0048: 38, 7
E0055: 38, 7
E0048: 38, 7
```
