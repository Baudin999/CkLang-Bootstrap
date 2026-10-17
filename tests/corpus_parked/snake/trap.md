# Traps — snake

Declared gap between this app (full intended CkLang) and today's unfinished
front-end. One `### <File>` heading per module file; each `​```trap` block uses
the `.cktest` `# trap` grammar (`E####: line, col`, 1-based, column in Unicode
scalars). Reconciled strict-exhaustive both ways by the corpus harness
(`ck_driver/tests/corpus.rs`) — a trap that stops firing (`unfired`) or a
diagnostic with no trap (`untrapped`) fails the build. Ratchet down as the
compiler grows; an empty block means "checked, currently clean".

Generated with `ckc check --traps tests/corpus/snake` (the same `closure_load` +
`diagnostics_to_traps` the reconcile gate reads). `snake/` is the North-Star
MMO-snake server: a domain (`Snake.ckh`/`.ck`), the pure ruleset
(`Rules.ckh`/`.ck`), the game-networking effect `NetCap` (`NetCap.ckh`/`.ck`) and
the raw bidirectional transport effect `Socket` (`Socket.ckh`/`.ck`), the
production `SocketNet` provider that layers `NetCap` over `Socket`
(`SocketNet.ck`), the server `actor World` (`World.ck`), and the entry + tests
(`Main.ck`).

**Nine of the eleven module files are clean.** The ruleset, both effect contracts and
their bundled mocks, the transport, the domain and the game-server actor all
resolve and link with zero diagnostics. What is left is three constructs, each
reproduced standalone, each documented, none of them new surface.

## 1 · `Wire::encode` / `Wire::decode` — the unbuilt wire codec (SocketNet.ck — E0301 ×2)

**Gap 1 used to be `actor X provides Effect` (E0103 + E0013); it CLOSED in slice
3c-i (2026-08-13)** — the actor head now takes the same `provides` clause
production the module header does, and `todo_effect/TodoMem.ck` ratcheted away
with it, exactly as the paragraph below predicted.

`SocketNet` keeps the connected-client roster, so it is an actor provider, which
is exactly the case docs/effects.md · "Module providers vs actor providers" hands
to that form: *"`actor X provides Effect` — providers that need their own state,
mailbox, or supervision."* A module could not be one: a module-level `let mut`
is `E0013`.

What the clause does NOT yet buy is a run. The provider table is still built
from a module's top-level `fn`s, and `broadcast`/`poll` reach `c.clients`, so
the desugar emits them as `SocketNetOps` trait methods with a trailing
`c: SocketNet` — not registered as `NetCap` operations, and with no way for a
call site to obtain the `c`. That is the actor-substrate slice, and it is below
`ckc check`, which does not run provider DI at all.

(T7, 2026-08-11: was `2 × E0013` at `72, 2` — the desugar used to run over this
page's tree regardless of whether it parsed, and only the SECOND (desugared,
much-longer) parse's diagnostics survived, doubled by a since-fixed loader bug
that folded them in twice. The desugar now skips a page whose WRITTEN text does
not parse clean, so the parser's own complaint — one `E0103` ("expected `{`
after actor header") immediately followed by the `E0013` cascade token — reports
once each, at the real line the author wrote.)

Behind that formerly-unparsed body sat the two traps this section now carries:
`Wire::encode` / `Wire::decode`, the external wire codec for a NON-CkLang peer.
The module is unbuilt and the file's header flags both PROVISIONAL — the same
way `route/` flags `String.chars`. They surfaced as `E0301` the moment the
clause parsed, which is the ratchet working, not a regression — the previous
revision of this file said so in advance, and this is the promised update.

## 2 · `is T { … }` — the type test with a record pattern (Main.ck — E0078)

```
(e: MetaEvent) => e is AssertEvaluated { passed: false, .. }
```

is written verbatim in docs/compiler-level-testing.md:100
(`e is ActorSpawn { name: "Main", .. }`) — the shape every meta-stream assertion
in the design docs uses. Today the `{ … }` after the type is parsed as a record
*literal*, so the `..` is a stray token in a field list. Probed in all three
forms: `{ passed, .. }`, `{ passed: false, .. }` and even `{ .. }` all fail, so
this is the whole construct, not the literal-valued field.

## 3 · `Assert::any` (Main.ck — 1 × E0301)

Documented (docs/assert.md:65 lists it among the non-fatal combinators;
docs/compiler-level-testing.md:100 and three `docs/impl/runtime*` slices write
calls to it), absent from `stdlib/Assert.ck`, which today ships only the
`soft_check` / `outcome` / `note_failure` floor. It is a bounded fold over
`meta.events` with a closure predicate — CkLang over the `for` the compiler
already lowers, once LC8's closure lowering lands.

Gaps 2 and 3 are one test's assertion; gap 1 is the whole production transport.
When `actor … provides` lands, this app runs.

### Snake.ckh

```trap
```

### Snake.ck

```trap
```

### Rules.ckh

```trap
```

### Rules.ck

```trap
```

### NetCap.ckh

```trap
```

### NetCap.ck

```trap
```

### Socket.ckh

```trap
```

### Socket.ck

```trap
```

### SocketNet.ck

```trap
E0301: 41, 23
E0301: 47, 38
```

### World.ck

```trap
```

### Main.ck

```trap
E0078: 52, 61
E0301: 50, 11
```

## Not a compiler gap — what was stale and is now fixed

The 2026-07 parking hid ordinary rot behind those three; none of the following
is a compiler defect:

- **`Snake`'s seven types were private** — every one of them is named from
  another module, and a regular module publishes exactly what its header
  declares. `Snake.ckh` now carries the declarations (with the mandatory `"""`
  prose block); `Snake.ck` is the bodiless impl half, the domain being pure data.
  Twenty-one `E0302`s.
- **`frames = frames + [frame]`, `pending = []`, `inbox = inbox + [packet]`,
  `board = apply(board, intent)`** — there is no bare `=` reassignment in
  CkLang, by design (docs/actors.md: *"There is no bare-`=` reassignment
  carve-out"*). A mock's `state { }` and an actor-scope `let mut` are both
  `uniq`, so lists grow and empty in place (`.append` / `.clear`, as
  `corpus/mock_mutate` does) and whole-value replacement is `mut … with`.
- **`state { … }` on an actor** — the re-architecture this app was parked FOR:
  an actor's persistent state IS its actor-scope `let mut` bindings
  (`plan_actor_state.md` §1/§2). `World` and `SocketNet` both carried one; the
  mocks' `state { }` inside `test { }` are untouched, that one is still the
  surface.
- **`fn receive<Cmd>(msg)`** — a receive binder is a typed parameter,
  `(msg: Cmd)`, like every other `fn` parameter (`corpus/counter`).
- **`[]` at actor scope** needs its pin — a bare `[]` has no element to
  synthesize from (`plan_values_02.md` §2a · E0713).
