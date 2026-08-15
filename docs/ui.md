# UI and reactivity

**Status: one decided model, three commissioned proposals.** The reactivity
*model* is decided; the HTML roster, the native substrate and the patch format
are all `PROPOSED — owner ratification pending` in their own sources, with the
handful of ratified exceptions quoted below.

There is no IST section: nothing of this is built. Probe before asserting
anything.

---

## SOLL — decided

### Three regions, and the compiler has more information than a VDOM

- `state` roots (actor-scope `let mut`), pure derived `reactive` members, and
  handlers, with a two-sided `E06xx` cross-check for a mislabelled or
  unlabelled member. — `docs/ui/reactivity.md:19-62`
- The mutation trigger is `with mut`, never a bare `=` — the one deliberate
  delta from Svelte 4's assignment-triggered reactivity.
  — `docs/ui/reactivity.md:47-49`
- **No VDOM.** The compiler has typed state, a pure render and manifest reads,
  so it computes the same surgical updates a diffing runtime would — at compile
  time. — `docs/ui/reactivity.md:87-89`
- A reactive value may be implicit and pure. An **effect** must be explicit and
  message-triggered. — `docs/ui/reactivity.md:91-106`

Under `plan_actor_state.md`, the older `state{}` / `self with mut` spellings in
that file read as actor-scope `let mut` and `x with mut (e)`.

### Owner rulings that are law

> the awesomeness of HTMX combined with Svelte 4's reactivity without the `$` …
> NOT browser-first … I truly hate that we spin up 1.5GB to host a browser …
> native is the point — owner commission, 2026-07-23, `plan_ui_native.md:17-20`

> Test the HTML and the reactivity through a browser … If we are reactive over
> http, we can be reactive over Udp when native — owner ruling, 2026-07-23,
> `plan_ui_native.md:22-24`

> one `NodePatch` format, N transports — owner ruling, 2026-07-23,
> `plan_ui_reactivity.md:177-183`

> **RATIFIED** (owner, 2026-07-23): a split presentation layer with a "backend
> layer" — UDP is the transport, Wayland presents.
> — `plan_ui_reactivity.md:376-379` (UR-P11)

The first target application is an IDE.

---

## Proposed — not ratified

Each of the following carries `(PROPOSED — owner ratification pending)` in its
source.

### Markup is data with a compile-time shape

Parsed once into a flat bounded node table. No DOM, no runtime create / append /
remove. The node model is a flat `List<Node, N>` in document order with index
links rather than pointers. The v0 HTML tag and attribute rosters are closed,
with a bounds table (N = 256 nodes, D = 12 depth, T = 256 B text).
— `plan_ui_html.md:17-32,67-116,180-227`

Those three numbers are **written as constants in the proposal, and constants
are not bounds**: magic capacities are banned, and every capacity must derive
from the program's own composed bounds (CLAUDE.md §1.3). A markup document's
node count, depth and text size are facts of the *source* — the compiler reads
them. Ratifying this proposal requires deriving N, D and T rather than picking
them; until then the table is a sketch's placeholder, not a bound.

The v0 CSS property roster is closed, one selector per rule, reusing the
`Color` literal from [world-types.md](world-types.md).
— `plan_ui_html.md:149-168`

### Reactivity is a compile-time table

Write-set × read-set intersection tables (W / R / P) resolve reactivity
entirely at compile time. Nothing is diffed per frame — and nothing is allocated
at any point, per frame or otherwise: the runtime never allocates, so every node
and every patch occupies a slot whose `(offset, size)` the compiler computed
(MANDATORY RULE, CLAUDE.md §1). — `plan_ui_reactivity.md:17-29`

`NodePatch` is a 296-byte record over a closed patch-kind roster —
`Text` / `Style` / `Visible`. There are **no structural patches**.
— `plan_ui_reactivity.md:158-174`

### The native substrate

A Wayland client over `wl_shm` software buffers. X11 and fbdev are rejected;
DRM/KMS is deferred; the GPU is out of v0.
— `plan_ui_native.md:210-249`

Floor delta: five new leaves would be needed — `sendmsg`, `recvmsg`,
`memfd_create`, `ftruncate`, and an `mmap` widening. All owner-pending, none
landed. See [floor.md](floor.md). — `plan_ui_native.md:270-292`

The worked memory ledger for the IDE — roughly 34.1 MB — is the sizes discipline
of [sizes.md](sizes.md) applied to a screen. **The plan's ledger describes that
figure as "pool-dominated"; a pool does not exist** (CLAUDE.md §1 — a pool, a
free list, a watermark arena are heap under another name). Whatever those bytes
are, they are reserved at startup and composed leaf → program, or the proposal
does not ratify. Re-deriving the ledger under the composition law is part of
ratifying this proposal. — `plan_ui_native.md:415-467`

---

## Open (owner)

- Everything above marked proposed.
- `plan_ui_native.md:630-639` proposes superseding the egui shell described in
  [tooling.md](tooling.md), tagged `(PROPOSED)`. Until ratified, the editor doc
  stands as written.
