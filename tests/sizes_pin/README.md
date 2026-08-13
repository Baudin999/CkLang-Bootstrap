# The sizes pin — `plan_sizes.md` Stage 0

One `<app>.pin` per directory under [`../corpus/`](../corpus/), holding what the
compiler computes for it **today**:

- the `ckc sizes` tree (stdout) and its exit code;
- the `ckc run --mem` arena report and the run's exit code.

The gate is `src/rust/crates/ck_driver/tests/sizes_pin.rs`, and the comparison
is **byte for byte**. Its module docs are the full statement of scope; this file
is the reviewer's summary.

## What it is for

`plan_sizes` deletes the Rust size law and rewrites it in `.ck` source, in five
stages. Stage 3 changes the numbers every corpus binary is built from. This pin
is the acceptance baseline all of that is measured against: after it, **a line
that moves in a `.pin` is a size the compiler computes differently than it did.**

Nothing here asserts a number is *right*. `+ unbounded` markers are pinned
exactly as they appear — and as of `plan_determinism.md` Stage U1-pre **no app
under `../corpus/` carries one**: `ml_tictactoe` was the last, and its String
frames now price by the bound `type String = String<64>` denotes (`fn say`,
`16 B + unbounded` → `80 B`). Turning a *remaining* unbounded report into a
refusal is still DET-2's work, not this gate's.

## The unbounded inventory — a second, narrower pin

`unbounded_inventory.txt` sits beside the `.pin` files and is gated separately,
by `src/rust/crates/ck_driver/tests/unbounded_inventory.rs`. It exists because
this gate's `../corpus/` scope is too narrow for DET-2: the Stage U0 sweep found
**32** apps carrying unbounded components, and 31 of them live in
`../corpus_test_run/`, which no size gate covered. It pins every
`(app, fn, component)` the size analysis cannot bound, over **both** corpus
roots — front-end only, no containers, no byte counts — and the inventory may
only **shrink**. It already has: U1-pre retired the whole `bare String content`
family in one step (375 → 0), taking it from 396 components to **21**. That file's gate carries the full reasoning; re-pin it with
`CK_UNBOUNDED_PIN_BLESS=1`, not with this gate's variable.

## Re-pinning

```sh
CK_SIZES_PIN_BLESS=1 cargo test -p ck_driver --test sizes_pin
```

Then **read the diff**, and commit the moved pin in the same commit as the change
that moved it. Blessing is how you accept a moved number; it is not how you get
a red test to go green.

## Membership

Every directory under `tests/corpus/` is pinned — `stdlib` and `types`
included, even though neither is a runnable app. Both pin as refused, which is
itself worth freezing: the day the stdlib compiles, its pin says so. There is no
exemption list, because an exemption list is the silent cap that
[`../corpus/README.md`](../corpus/README.md) and `corpus_run.rs` both refuse. The
gate asserts the pin set equals the app set in both directions.

## What is deliberately *not* pinned

| left out | why |
|---|---|
| rendered diagnostics | already reconciled by code and position against each app's `trap.md` (`corpus.rs`). A second, prose-shaped copy would move on every reword. |
| run narration (`compiled in`, `container round-trip`, `app execution`) | wall-clock; the app-execution line changes *variant* under load, not just value. |
| `binary size: N bytes` | the link phase's number, not a `--mem` number. Emit determinism is `reproducible_emit.rs`'s gate. Leaving it out is what makes a diff here mean "a size moved" and nothing else. |
| the program's own stdout | not a size — and see below. |

## The one nondeterminism the pin found

The eight `primes_actor_garage*` apps are wall-clock drag-race benchmarks: each
runs for five seconds and prints how many passes it completed. Two consecutive
sweeps produced

```
cklang;2848;5.001567904;1;algorithm=base,faithful=yes,bits=8
cklang;2846;5.001327316;1;algorithm=base,faithful=yes,bits=8
```

Their **exit codes are stable and are pinned**; their stdout is not pinnable by
construction. This is the benchmark's own design (it measures the host), not a
determinism-law violation in the language — but it is recorded here rather than
quietly filtered, and it is the reason program stdout is out of scope for the
whole pin instead of for eight named apps.

Everything else observed reproduced byte-identically across two consecutive
sweeps: all 36 `ckc sizes` trees, all 36 pairs of exit codes, and every arena
report.
