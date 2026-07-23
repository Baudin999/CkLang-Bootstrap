# plan_ui_reactivity.md — a `with mut` is a render instruction the compiler already resolved

The reactivity half of the UI family (umbrella: `plan_ui_native.md`;
grammars: `plan_ui_html.md`). This file works the owner's reactivity model
(`docs/ui/reactivity.md` — the actor loop IS Svelte 4; `reactive` as a
checked manifest label; no VDOM; effects explicit) out to the mechanism:
**how a mutation becomes a precise re-render through a graph computed
entirely at compile time**, what that desugars to in today's CkLang, and
how the very same partial update rides `plan_actor_networking.md`'s wire
for the HTMX-style web target.

Every new decision is **(PROPOSED — owner ratification pending)**; the
model itself is `docs/ui/reactivity.md`'s and is cited, not re-decided.

---

## 0. The one rule

> **Reactivity is resolved at compile time. Every handler has a manifest
> write-set (the fields its `with mut`s name); every `reactive` member and
> every view binding has a manifest read-set (the fields its body reads);
> their intersections are constants. A handler therefore ends by emitting a
> fixed, pre-computed set of patches — there is no runtime discovery of
> "what changed": the compiler answered that before the program ran.**

Svelte 4 discovers the graph at compile time from assignments and `$:`
labels; CkLang has strictly more to work with — typed state, one mutation
operator that *names its target field*, a checked `reactive` label, and a
static node table (`plan_ui_html.md` §0) — so the graph is not merely
recoverable, it is trivial. This file's job is only to write down its
tables and their desugar.

## 1. Why this design — the mistakes it ends

1. **Runtime dependency tracking** — signal cells, observer lists,
   subscribe/notify (MobX, Vue, Svelte 5 runes). Dynamic subscription is a
   heap-shaped answer to a question whose answer is static. Rejected by
   `docs/ui/reactivity.md` (the runes table); here it is also *priced*:
   a subscriber list is unbounded state per value — a foreign problem.
2. **A virtual DOM diff** — recompute everything, compare trees, apply the
   delta. Unbounded per-frame allocation + a tree walk to rediscover what
   the write-set already said (§7).
3. **Dirty-checking loops** — Angular-1-style "re-evaluate all bindings
   until stable." Unbounded convergence; the graph below is a DAG evaluated
   once, in declaration order.
4. **Effects hidden in reactive members** — `$: if (count > 10) log(…)`.
   Not ported; effects are message-triggered and declared
   (`docs/ui/reactivity.md`, "the line"). A `reactive` member with an
   effect row is the E06xx *mislabelled* diagnostic.
5. **A second reactivity system for the wire** — "local updates via
   signals, remote via HTML swaps." One patch law; the wire carries the
   same `NodePatch` serialized (§5).
6. **Recompute storms** — a handler writing 3 fields triggering 3 separate
   render passes. The patch set is per-*handler* (the union over its whole
   write-set), computed once, emitted once, at the handler's tail (§4).

## 2. The three regions, reconciled to the actor law

`docs/ui/reactivity.md` §"three regions" is carried whole; its spellings
predate `plan_actor_state.md` (which retired `state { }`) and read as
follows — the delta table, so no agent re-invents either side:

| reactivity.md (2026-07-07) | under plan_actor_state.md (2026-07-23) | delta |
|---|---|---|
| `state { count: u32 }` | `let mut count: u32 = 0::u32` at actor scope | surface only — the region/offset model is identical (§2 of that plan retired the keyword block) |
| `self with mut { count: … }` | `count with mut (count + 1::u32)` (scalar) / `rec with mut { f: … }` (record) | the `mut_lower` law's own spelling; no `self` exists — the receiver is `c`, passed by trait receiver-first (§2a) |
| `render() -> View<Counter>` | the `view { }` block → `const` node table + patch glue (`plan_ui_html.md` §4) | render is not a fn that runs per frame; it is a table + per-handler patches — the "surgical updates" of reactivity.md made literal |
| handlers `Increment()` | `fn receive<Inc>(m: Inc)` — messages declared outside, one `impl Receive` per type | the actor law verbatim |
| `reactive doubled() -> u32 { count * 2 }` | **unchanged** — a member of the actor, desugaring to a pure fn over the receiver + a bound-value slot (§4) | the keyword + E06xx cross-check are that doc's locked model |

**The `reactive` cross-check stays two-sided** (mislabelled / unlabelled —
reactivity.md's table): under the desugar it is checkable on the *record +
impls* form: a `reactive` member's fn must be pure (no effect row),
zero-arg beyond the receiver, and read at least one state field; any
member *used in a binding* must be a state field or a `reactive` member —
a plain helper in a binding is the unlabelled diagnostic. **(PROPOSED:
the check runs at the sugar slice; hand-written gates uphold it by
review.)**

## 3. The graph — three constant tables and their composition

All compile-time; the worked component is `Counter` from
`plan_ui_native.md` §2 (nodes/bindings from `plan_ui_html.md` §4).

**Table W — handler write-sets** (from the `with mut` targets in each
`receive` body, transitively through actor-local helpers it calls):

| handler | writes |
|---|---|
| `receive<Inc>` | `{ count }` |

**Table R — read-sets** (from field reads in each `reactive` body and each
binding expression; `reactive` members compose transitively — a reactive
reading a reactive unions the underlying fields; cycles are a compile
error, the DAG law):

| member | reads |
|---|---|
| `reactive doubled` | `{ count }` |
| binding b0 (`{count}`, node 2) | `{ count }` |
| binding b1 (`{doubled}`, node 4) | `{ count }` (through `doubled`) |

**Table P — the patch plan** (W ∘ R, materialized per handler — the only
table the runtime ever touches, and it is `const`):

| handler | recompute | patches |
|---|---|---|
| `receive<Inc>` | `doubled` | `{ node 2 ← show(count), node 4 ← show(doubled) }` |

Three properties, each load-bearing:

- **Per-handler, not per-field.** A handler writing `count` and `seen`
  emits the union patch set once — no storm (§1·6), no intermediate
  inconsistent render (the Svelte-4 batch, statically).
- **Conditional writes over-approximate, honestly.** A `with mut` under a
  `match` arm is in the write-set whether the arm runs or not; the patch
  glue may skip a patch whose recomputed bytes equal the current slot
  (a bounded byte-compare — `Bytes::byte_eq` — against the bound-value
  slot; **(PROPOSED)** this value-equality skip is the one *runtime* check
  in the whole design, and it is O(slot bound), not O(tree)).
- **The meta stream names every step.** `reactive doubled recomputed`,
  `node 4 patched` — named events (the reactivity.md grep argument), so a
  replay shows precisely why any pixel changed.

## 4. The desugar — dirty mask + recompute + patch, at the handler's tail

The hand-writable form (the gates' form; the sugar emits exactly this).
Composition with the actor desugar (`plan_actor_state.md` §2a): everything
below is ordinary fields and trait impls.

The actor record gains, per the tables: a **bound-value slot** per binding
(`s0: String<8>`, `s1: String<8>`), nothing else — no dirty flags *stored*:
because the patch plan is per-handler and handlers run to completion on the
tick (one dispatch at a time — the `uniq` soundness of the actor law),
"dirty" never needs to survive a dispatch. The mask exists only as a
compile-time index into Table P. **(PROPOSED: no persisted dirty state.)**

```ck
impl Receive<Counter, Inc> {
  fn receive(c: Counter, m: Inc) -> Unit {
    c.count with mut (c.count + 1::u8);          // the user's body
    // ── generated tail: Table P row for Inc ──
    let d = CounterOps::doubled(c);              // recompute (pure, memo slot)
    Ui::patch_int(c, 2, c.count::Int);           // node 2 ← show(count)
    Ui::patch_int(c, 4, d::Int);                 // node 4 ← show(doubled)
  }
}
```

`Ui::patch_int` (and `patch_str`, `patch_style`, `patch_visible` — the
closed patch-kind roster below) renders the value into the binding's
bound-value slot (the `Json::put_int` itoa law — landed leaves), byte-
compares against the slot's previous bytes (the §3 skip), and on change
**sends a `NodePatch` to the Surface's ring** — a send like any other
(`Supervisor::send`), carrying no pointers:

```ck
// Ui.ck (PROPOSED) — the patch message. Bounded, POD, wire-able.
record NodePatch {
  instance: ActorId,      // which component instance (the Surface maps
  node:     NodeId,       //   instance+node → its table + rect)
  kind:     u8,           // Text | Style | Visible — the CLOSED roster
  value:    String<256>,  // the rendered bytes (or the style/vis token)
}
sizeof(NodePatch) = 8 + 8 + 8 + (16 + 256) = 296
```

The closed patch-kind roster **(PROPOSED)**: `Text` (a binding's rendered
bytes), `Style` (swap to the other build-time-resolved style record — the
class-toggle of `plan_ui_html.md` §5), `Visible` (display:none toggle).
Structural patches do not exist — the node set is static
(`plan_ui_html.md` §0); "add a list row" is `Visible`/`Text` over rows
declared within the list's bound. A patch kind beyond the roster is a
ledger row, never an ad-hoc arm.

## 5. One patch, N transports — and the browser proves it first (owner, 2026-07-23)

**Owner ruling (2026-07-23, law):** *"Test the HTML and the reactivity
through a browser. This way we can test if it works. If we are reactive
over http, we can be reactive over Udp when native."*

That ruling is the transport law's shape, stated by the owner: **the
`NodePatch` is the invariant; the carrier is a per-seat choice.** The
earlier two-seat table of this section is revised into the explicit
transport abstraction — one patch format, N transports, every row the
same §4 record with a different serialization at the rim:

| seat | carrier | patch on the wire | status |
|---|---|---|---|
| **in-process native** | the Surface's Ring | the POD `NodePatch` itself, copied into a mailbox block | the actor law verbatim (§4) |
| **browser (HTTP)** | `Response<String<B>>` over the ratified networking wire | an HTML **fragment** (§5a) in the reply body, `ConnToken`-addressed | **the v0 TEST SEAT** — validates the whole pipeline first (§5b) |
| **cross-process native (UDP)** | one datagram per patch response — `Floor::sendto`/`recvfrom`, **landed leaves** (`io_udp_echo`) | the serialized `NodePatch` (≤ 296 bytes — one datagram, no fragmentation at any sane MTU) | named by the owner; the native inter-process transport **(PROPOSED elaboration)** |

**The UDP ↔ Wayland reconciliation, plainly.** The owner named UDP for
native; this plan's umbrella recommends Wayland — and there is no tension,
because they answer **different layers**: UDP is a **patch transport**
(how a `NodePatch` travels between component actors and a renderer when
they are not one process — the same seam the Ring fills in-process and
HTTP fills for the browser); Wayland is the **present layer** (how the
renderer's finished pixels reach the screen — `plan_ui_native.md` §4).
A native deployment composes them: components → *UDP (or Ring)* → the
`Surface` actor → paint → *Wayland* → glass. The browser seat has no
present layer of ours — the browser *is* its renderer and presenter, which
is exactly why it is the cheap reference seat. **(PROPOSED framing — if
the owner intended UDP to *replace* the compositor wire rather than carry
patches, that is a different design and is surfaced here rather than
guessed.)**

**What makes one format N-transport-safe (PROPOSED):** a `NodePatch`
carries the **full value** of its slot, never a delta — so patches are
idempotent and per-node last-write-wins. A lossy carrier (UDP) loses
nothing permanently: the next patch of that node restores truth; a
reordered pair within one node is resolved by a per-patch `seq: u16`
(drop stale — one compare), or by declaring per-node ordering the
transport's job (the Ring and HTTP both already order). v0 picks the
`seq` word — one honest field over hoping. Structural invariance holds on
every carrier: the node set is static (`plan_ui_html.md` §0), so no
transport ever carries "create"/"delete".

### 5a. The fragment format (the browser seat's serialization) (PROPOSED)

- **A binding node serializes as `<span id="ck-<instance>-<node>">value</span>`**
  — a stable, *generated* patch target; no author `id=` needed (an author
  `id` from `plan_ui_html.md` §1c aliases it for hand-targeted HTMX use).
- **A patch response is the handler's whole Table-P set, concatenated** —
  the multi-fragment reply, exactly HTMX's `hx-swap-oob` shape: each
  fragment carries its own target id; one response, one handler, one
  batch (§3's per-handler batching, visible on the wire).
- **The page shell is serializer-owned chrome, not component grammar:**
  the doctype, `<head>`, and the htmx `<script>` tag the *interactive*
  browser check needs are emitted by the page serializer around the
  component's node-table serialization — `<script>` stays **rejected** in
  the component grammar (`plan_ui_html.md` §1e); the shell is not authored
  markup. The htmx library itself is vendored and served as a static file
  by the same listener (the `serve_index_http` static arm) — no CDN.
- The full-page render is the node table serialized whole (the document-
  order walk with an open-element stack, depth ≤ D); the fragment path is
  the same emitters over the patch set. Both are **landed** in the
  `browser_emit` stone (§8) — byte-for-byte.

The end-to-end browser path, zero new wire machinery: the browser issues
`GET /counter` → listener routes (`RouteParser`) → full page. A button's
`hx-post="/inc"` → endpoint message with `ConnToken` → the handler runs
**the identical §4 tail** → the patch glue serializes the Table-P set as
§5a fragments into the `HttpReply` body → token-addressed send → listener
writes and closes. HTMX swaps by id. **The program never parses HTML off
the wire — fragments flow outward only** (`plan_ui_html.md` §7).

Two honest boundaries, unchanged: server-*push* (patches without a
request) rides keep-alive/SSE, deferred with `plan_actor_networking.md`
§6·7 by citation; and the browser seat tests the *pipeline*, not native
performance — frame budgets are the native gates' to prove.

### 5b. The browser as the v0 reference seat — what validates where

The ruling inverts the validation order (`plan_ui_native.md` §10): the
browser — a mature, independent implementation of HTML/CSS — renders the
v0 subsets and exercises the patch law **before any native renderer
exists**, so the grammars and the reactive precision are proven against a
reference we did not write, while the native seat is built against
formats already known good. Honesty table for what each stage can assert:

| stage | machine-assertable | needs |
|---|---|---|
| **now** (`browser_emit`, landed) | page + fragment bytes, byte-for-byte, from table + slots | nothing — pure CkLang, today's compiler |
| **`browser_counter` gate** | over real HTTP: served page bytes; a patch round-trip (request → fragment bytes); curl-level, no browser binary in CI | the actor slices + `counter_http` machinery (`plan_actor_networking.md` §8/§10) |
| **human-in-a-browser** | visual render of the subsets; live htmx swapping | a dev machine with a browser — a manual validation aid, never a CI gate; the emitted page of `browser_emit` can be opened from a file TODAY |

## 6. Two-way binding — kept as reactivity.md's sugar, over messages

`docs/ui/reactivity.md` §"Two-way binding (provisional)" carried;
mechanized: `bind:value={name}` on an `<input>` desugars to
`value={name}` **plus** a generated message + receive —

```ck
record SetName { v: String<64> }               // generated, outside the actor
impl Receive<Editor, SetName> {
  fn receive(c: Editor, m: SetName) -> Unit {
    c.name with mut (m.v);                     // the one legal path
    // …generated §4 tail for the SetName write-set…
  }
}
```

— and the Surface's key handling sends `SetName` per edit. The input's own
glyph echo is just Table P: `name`'s binding includes the input node, so
the echo is an ordinary patch. No special input state, no controlled/
uncontrolled dichotomy. **(PROPOSED — the generated-message spelling; the
sugar itself stays provisional per reactivity.md.)**

## 7. No VDOM — the refusal, priced against bounded-everything

`docs/ui/reactivity.md` refuses the VDOM on information grounds (the
compiler already knows). The bounded-everything pricing, so the refusal is
structural, not aesthetic:

| | VDOM | this design |
|---|---|---|
| per-frame memory | a fresh tree — O(view), heap-allocated | zero — patches over-write slots and rings |
| work on one mutation | render whole component + diff O(tree) | O(patch set) — the Table P row |
| worst case bound | unbounded (tree grows with data) | declared (N nodes, T bytes, ring depth) |
| what makes it correct | the diff *discovers* the change | the compiler *derived* the change |

A VDOM in CkLang would need a bounded tree arena, a diff with a declared
ceiling, and double the node tables — to compute at runtime a constant this
file writes down at compile time. **Rejected**, expectedly (the
commission's own prior).

## 8. Build order, the stones, and the ledger

This file's rows in the umbrella's §9: **2** the hand desugar + the
**`reactive_dirty`** stone (landed); **2b** the browser-seat serializer +
the **`browser_emit`** stone (landed — owner ruling 2026-07-23); the sugar
+ E06xx checks are the later reactivity compiler slice; the live
**`browser_counter`** gate lands as soon as `counter_http`'s machinery
exists (it is that gate's shape with this plan's serializer in the
handler).

- **`browser_emit`** (`tests/corpus/browser_emit`, gated by
  `ck_driver/tests/browser_emit_run.rs`): the Counter node table
  (`plan_ui_html.md` §4's worked example) + the reactive tail fill the
  bound-value slots (three `Inc`s → count=3, doubled=6); the document-
  order page walk and the Table-P fragment walk emit the §5a payloads;
  both asserted **byte-for-byte** (page: 103 bytes,
  `<div class="counter"><button><span id="ck-0-2">3</span> x 2 = <span
  id="ck-0-4">6</span></button></div>`; fragment: the 52-byte oob pair).
  This is the `browser_counter` gate's serializer itself, landed early —
  not a mock. Exit 42; freestanding-clean.

- **`browser_counter`** (target gate — spelled in `plan_ui_native.md`
  §10): the `counter_http` composition with this serializer in the
  handler: `GET /` serves the page, `POST /inc` answers the fragment; the
  in-process Tcp client asserts both byte-level (curl-level CI, no
  browser binary); the same served URL is the human browser check.

- **`reactive_dirty`** (`tests/corpus/reactive_dirty`, gated by
  `ck_driver/tests/reactive_dirty_run.rs`): the messaging-stone discipline
  (no actors — a ring, a codec, a drain) carrying this file's law: state
  `{ count, seen }`, derived `doubled = count * 2`, three "nodes" whose
  read-sets are `{count}`, `{count via doubled}`, `{seen}`; a burst of
  `Inc` and `Touch` messages drained FIFO; per-handler Table-P tails
  re-render exactly their patch sets into bound-value slots, counting
  every recompute and patch. Asserts: final values (count=3, doubled=6,
  seen=2), **patch precision** (node 3 re-rendered only by `Touch`; nodes
  1-2 only by `Inc` — the counters prove no over- or under-render), and
  the equality-skip (a `Touch` that rewrites `seen` with the same value
  patches zero nodes). Exit 42; freestanding-clean.

**Ratification ledger — all PROPOSED (owner ratification pending):**

- **UR-P1** — the compile-time graph: Tables W/R/P; transitive reactive
  composition; cycles are compile errors; conditional writes
  over-approximate (§3).
- **UR-P2** — per-handler batched patch emission at the handler tail; no
  persisted dirty state (§3, §4).
- **UR-P3** — the byte-equality patch skip as the one runtime check (§3).
- **UR-P4** — `NodePatch` shape + the closed patch-kind roster (Text /
  Style / Visible); no structural patches (§4).
- **UR-P5** *(revised by owner ruling 2026-07-23)* — the transport law:
  ONE `NodePatch` format, N transports (Ring in-process, HTTP fragments
  for the browser seat, UDP datagrams cross-process native); fragments
  flow outward only; push defers with keep-alive (§5). The ruling itself
  ("test through a browser; reactive over http → reactive over Udp when
  native") is **owner law**; the elaborations below it are PROPOSED.
- **UR-P6** — `bind:value` lowering to a generated message + receive (§6).
- **UR-P7** — the VDOM refusal as structural (§7).
- **UR-P8** — the reconciliation table of §2 (reactivity.md spellings
  under the actor law) as the canonical reading.
- **UR-P9** — the fragment format: generated `ck-<instance>-<node>` span
  targets; multi-patch responses as the `hx-swap-oob` shape; the page
  shell (doctype/head/vendored htmx script) is serializer-owned chrome,
  never component grammar (§5a).
- **UR-P10** — lossy-transport safety: patches carry full values
  (idempotent, per-node last-write-wins) + a `seq: u16` staleness word;
  no structural patches on any carrier (§5).
- **UR-P11** — the UDP/Wayland layering: UDP is a patch *transport*
  between processes, Wayland is the *present* layer; they compose, they
  do not compete (§5). **RATIFIED (owner, 2026-07-23): "yes, that's what
  I mean — a split presentation layer with a 'backend layer'."**
- **UR-P12** — the browser as v0 reference seat and the §5b
  assertability split (bytes now; HTTP round-trip at `browser_counter`;
  human-in-a-browser as manual aid only, never CI).

**References:** `docs/ui/reactivity.md` (the governing model);
`plan_ui_native.md` / `plan_ui_html.md` (the family);
`plan_actor_state.md` §2a/§4 (desugar + send law);
`plan_actor_networking.md` P1-P11 (the wire seat); `Json.ck` design
(`plan_actor_networking.md` §3 — the itoa/serializer idioms the patch glue
reuses); `Bytes.ckh` (`byte_eq` — the skip).
