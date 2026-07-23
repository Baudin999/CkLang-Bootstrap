# plan_ui_native.md — the screen is an actor's value; the compositor is a peer on a wire

The CkLang native UI platform: HTML/CSS as the component language, Svelte-4
reactivity without the `$`, HTMX-style partial updates — rendered **native**,
without a browser, without a GC toolkit, without one byte of Rust in the
binary. This is the umbrella file of a three-doc family:

- **this file** — the platform: component=actor law, the parse→render
  pipeline, the native substrate survey + v0 recommendation, the frame loop,
  text, the worked sizes, build order, the gate ladder ending in the IDE;
- **`plan_ui_html.md`** — the closed HTML/CSS v0 grammars, the node model,
  the style + layout laws, the `view`/`style` desugar;
- **`plan_ui_reactivity.md`** — the reactivity law: how a `with mut` becomes
  a precise re-render through a compile-time dependency graph, and how the
  same patch rides the networking law's wire.

Owner commission (2026-07-23): *the awesomeness of HTMX combined with Svelte
4's reactivity without the `$`; NOT browser-first ("I truly hate that we spin
up 1.5GB to host a browser"); native is the point, Linux first; render like a
game — fast; first target app: an IDE for CkLang itself.*

Owner ruling (2026-07-23, subsequent — law): *"Test the HTML and the
reactivity through a browser. This way we can test if it works. If we are
reactive over http, we can be reactive over Udp when native."* The browser
is thereby the **v0 test seat** — the reference renderer that validates the
grammars and the patch law over the ratified networking wire *before* the
native renderer exists (§4c, §10) — and the patch wire is
**transport-agnostic by design**: one `NodePatch` format, N carriers (Ring /
HTTP / UDP — `plan_ui_reactivity.md` §5). This does not soften "NOT
browser-first": the browser is the test bench, never the product.

Governing law it composes (never restates): `docs/ui/reactivity.md` (the
owner's reactivity model — the actor loop IS Svelte 4; no VDOM; `reactive` as
a checked manifest label); `plan_actor_state.md` (actors are records + trait
impls; actor-scope `let mut` is the only mutable persistent state; send is
enqueue, tick is dispatch; every size is the record fold); RATIFIED
`plan_actor_networking.md` P1-P11 (the typed wire, the Ring receive model,
`ConnToken`, JSON traits — the owner: "our UI should be a consequence" of
it); `CLAUDE.md` (the floor lock — pure 1:1 syscall/opcode leaves only, the
one tick grain; bounded-everything; no GC); `docs/editor.md` (the IDE's
existing law — revised here, §12). Every new decision below is marked
**(PROPOSED — owner ratification pending)**; existing law is cited.

---

## 0. The one rule

> **The screen is a value owned by one actor, and everything that reaches it
> is a bounded typed value. A component's state changes only by `with mut`
> in a handler; the compiler knows — from the handler's manifest write-set
> and the view's manifest read-set — exactly which view nodes that change
> touches; so a frame is: drain the mailbox, patch those nodes, repaint
> their rectangles. Nothing is diffed at runtime, nothing allocates per
> frame, nothing repaints that did not change.**

Apply it and the platform falls out — no second law:

| question | answer, by the rule |
|---|---|
| what is a component? | an **actor** (state + handlers + a view) — the actor law of `plan_actor_state.md` §2a verbatim; a stateless fragment is a pure `fn`, not an actor (§2) |
| what is the view? | **data** — a bounded, typed node table (`plan_ui_html.md` §3), a projection of state, never a widget-object tree |
| what is an event? | a **typed message** on the component's Ring — `Click`, `KeyDown { code }` — enqueued by the Surface actor, drained on the tick (`plan_actor_state.md` §4) |
| what triggers a re-render? | a `with mut` on a state binding — the Svelte-4 assignment trigger, re-based on the one legal mutation path (`docs/ui/reactivity.md`) |
| which nodes re-render? | exactly the nodes whose read-set intersects the handler's write-set — a **compile-time** graph, no runtime dependency tracking (`plan_ui_reactivity.md` §3) |
| where do pixels live? | in the **Surface actor's** buffers — bounded, acquired once at spawn, over-written every frame, never grown (§5) |
| how do pixels reach the screen? | over a **wire to the compositor** — an fd in the Surface actor's own `let mut`, served on the tick: the `HttpListener` shape with a compositor instead of a browser on the far end (§4) |
| what is unbounded? | nothing — window size, node count, text runs, damage rects, the input ring: every bound declared, every size a compile-time sum (§7) |

The owner's "our UI should be a consequence of the networking law" is meant
literally: **the compositor is a peer on a wire.** The Surface actor is the
`HttpListener` of `plan_actor_networking.md` §6 with the roles turned around
— it owns an fd it never lets escape, drains a bounded wire on the serving
tick, turns wire events into typed messages for handler actors, and writes
bounded replies (buffers, damage, commits) back. Same law, same shape, same
sizes discipline. Nothing UI-shaped is invented at the transport layer.

## 1. Why this design — the mistakes it ends

Each of these is a reflex a prior doc, another language's playbook, or the
agent produced; each dies against §0.

1. **"Host a browser / webview to render the HTML."** The 1.5GB the owner
   refuses. HTML here is a *component language* — a closed, bounded grammar
   compiled to typed node tables (`plan_ui_html.md`) — not a document format
   for a foreign runtime to interpret.
2. **"A virtual DOM + runtime diff."** A VDOM is an unbounded tree allocated
   per frame and diffed by walking — twice foreign (no heap, no unbounded
   recursion), and strictly less informed than what the compiler already
   knows. `docs/ui/reactivity.md` refused it; `plan_ui_reactivity.md` §7
   prices the refusal against bounded-everything.
3. **"Runtime dependency tracking — signals, observers, subscriber lists."**
   The MobX/Svelte-5-runes shape: per-value cells, dynamic subscription
   graphs, hidden invalidation. The graph is **static** — manifest write-sets
   × manifest read-sets, computed at compile time (`plan_ui_reactivity.md`).
4. **"Bind a C/Rust toolkit — GTK, Qt, egui — over FFI."** No Rust (or C)
   runs in the binary, ever (`CLAUDE.md`). `docs/editor.md`'s egui shell is
   the bootstrap scaffold this platform supersedes (§12); the destination
   renderer is CkLang over the floor.
5. **"A retained scene graph of widget objects."** Widget-as-object needs
   identity, ownership graphs, and a heap. A view is a **table of bounded
   records** addressed by index — the Ring/RouteParser memory discipline
   applied to the screen.
6. **"Allocate per frame; grow buffers on resize."** Frame memory is two
   buffers + a patch ring + a damage list, all sized at compile time from
   declared maxima; resize beyond the declared bound is a strict crash at
   the transformer, exactly the oversize law (`plan_web_server.md` §3 as
   carried by `plan_actor_networking.md`).
7. **"A render thread / vsync callback reentrancy."** One thread, one tick
   (`Floor.tick`, the one sanctioned grain). The compositor's frame-done
   event is a *message*, drained like any other; nothing calls back into
   anything.
8. **"The DOM event model — bubbling, capture, synthetic events."** An input
   event is hit-tested to **one** node, whose declared handler names **one**
   typed message to **one** actor. No propagation machinery; a container
   that wants the click declares the handler (`plan_ui_html.md` §1).
9. **"The window/connection in a global."** The compositor fd, the buffer
   pool, the object table — all actor-scope `let mut` of the Display/Surface
   actors, addressed where they live (`plan_actor_state.md` §1).
10. **"Text is special."** A text run is a bounded value; a glyph is a row
    of bits in a bounded font table loaded by the `File` law; drawing text
    is a loop over two tables (§6). No font engine object, no shaping
    service in v0 — and when shaping comes, it is CkLang over the same
    leaves.

## 2. Components are actors — the §2a discipline applied

`docs/ui/reactivity.md` says "a UI component is an actor" — carried, with
the granularity settled **(PROPOSED)**:

> **A component is an actor iff it owns state or receives events. A
> stateless, event-free fragment is a pure `fn` returning nodes — called at
> its parent's expansion site, owning nothing.**

This is the actor law's own boundary test (an actor is a *runtime boundary*
— `CLAUDE.md`): a button-with-a-label needs no mailbox, no region, no id; a
counter does. So the IDE (§10) is a handful of actors (`EditorRoot`,
`FileTree`, `EditorBuffer`, `StatusBar`, plus the platform's `Display` and
one `Surface`), not ten thousand; the ten thousand things on screen are
**rows in node tables**, not actors.

A component actor, in full — surface per `docs/ui/reactivity.md`, state per
`plan_actor_state.md` §2 (the `state { }` block of the reactivity doc reads
as actor-scope `let mut` under the newer law — reconciliation table in
`plan_ui_reactivity.md` §2):

```ck
data CounterMsg { Inc }        // events are messages, declared OUTSIDE (the actor law)

actor Counter {
  let mut count: u8 = 0::u8

  reactive doubled() -> u8 { count * 2::u8 }

  fn receive<Inc>(m: Inc) -> Unit {
    count with mut (count + 1::u8)          // the ONLY way `count` moves
  }

  view {
    <div class="counter">
      <button onClick={Inc}>{count} × 2 = {doubled}</button>
    </div>
  }

  style {
    .counter { display: flex; padding: 8px; background: #1E1E2EFF; }
  }
}
```

`view { }` and `style { }` are **sugar** in exactly the `actor`-is-sugar
sense (`plan_actor_state.md` §2a): purely structural, hand-writable,
expanded to ordinary CkLang — a `const` node table, a `const` binding
table, a `const` dependency table, and patch-emitting glue at each
handler's tail (`plan_ui_html.md` §4, `plan_ui_reactivity.md` §4). The
gates hand-write the desugared form; the sugar is its own later compiler
slice **(PROPOSED — the §6a verb-slot pattern of the networking plan)**.

**Component composition** is by node kind: a `<FileTree/>` element in a
parent's view names a child *actor*; mounting it is `spawnActor`, its patches
route to the parent's Surface, its events route to its own ring. A
`{header(title)}` call names a pure *fragment fn*; its nodes expand inline
into the parent's table at build time. Props are the message/record types
the child declares — nothing new; the full composition law (props, children,
slots) is `docs/ui/composition.md`'s to write and is **deferred** with that
doc, not decided here.

## 3. The pipeline — parse → lower → layout → paint → present

The whole platform is five stages; each row says what runs, when, and over
what memory. The load-bearing split: **structure is compile-time, values are
run-time** — the node tables, style rules, dependency graph, and layout
*kinds* are constants baked from the component source; only the bound values
(text of `{count}`), the layout *numbers* (from the runtime window size),
and the pixels move at run time.

| stage | in → out | when | mechanism | memory |
|---|---|---|---|---|
| **parse** | `view`/`style` text → node table + style rules | **build** (target: the sugar slice; bootstrap: spawn-time by the pure-CkLang `Html.ck`/`Css.ck` parsers — §8, honesty note) | span walk, `RouteParser` discipline | caller-owned tables, bounds in `plan_ui_html.md` |
| **lower** | node table + bindings → dependency graph + patch plan | **build** (hand-written `const` tables in the gates) | write-set × read-set intersection | `const` — zero runtime bytes |
| **layout** | node table + styles + window size → rects | run, **only for damaged subtrees** | the one-pass bounded flex subset (`plan_ui_html.md` §6) | a `Rect` per node — one bounded table, in the Surface's region |
| **paint** | damaged nodes + rects + font → pixels | run, per frame with damage | fill + glyph blit loops over the back buffer | the two frame buffers, acquired once |
| **present** | back buffer + damage rects → compositor | run, per frame with damage | attach/damage/commit messages on the wire (§4) | the bounded outbound wire buffer |

No stage allocates: parse writes into caller-owned tables, layout and paint
over-write per-frame tables and buffers acquired once at spawn, present
writes a bounded wire buffer. A frame with no dirty node runs **zero**
stages — the tick sees an empty mailbox and an empty patch ring and does
nothing (§5).

## 4. The native substrate — survey and v0 recommendation

The honest survey, under the floor lock: any new intrinsic must be a pure
1:1 syscall leaf, named and owner-pending; everything else is CkLang over
leaves that exist.

| substrate | how it works | leaves needed | verdict |
|---|---|---|---|
| **terminal (ANSI)** | escape sequences over stdout/stdin | **none** — `write_bytes`/`read_bytes` landed | **v0 stepping stone** — the renderer that runs TODAY; proves renderer-agnosticism (§10 `tui_counter`) |
| **fbdev `/dev/fb0`** | open, `ioctl` for geometry, `mmap` the framebuffer, write pixels | `ioctl` + file-backed `mmap` | **rejected for v0**: deprecated kernel API, unavailable while a Wayland session holds the VT — dead on the owner's own desktop |
| **DRM/KMS dumb buffers** | `/dev/dri/card0`, mode-set + page-flip via `ioctl`, `mmap` | `ioctl` + file-backed `mmap` | **deferred, not rejected**: the right kiosk/embedded substrate (no display server at all), but needs DRM master — cannot run beside the owner's compositor; wrong dev loop for v0 |
| **X11 client** | wire protocol over a unix socket | none beyond sockets | **rejected**: legacy protocol on the way out; MIT-SHM wants sysv shm machinery; no future |
| **Wayland client** | wire protocol over a unix socket; pixels in shared memory (`wl_shm`); events on the same wire | `sendmsg`/`recvmsg` (fd passing), `memfd_create`, `ftruncate`, file-backed `mmap` widening | **RECOMMENDED v0** — see below |

**The v0 recommendation: a Wayland client rendering into `wl_shm` software
buffers.** **(PROPOSED)** The rationale, in the design's own terms:

1. **It is the networking law again.** A Wayland connection is an `AF_UNIX`
   stream socket (`$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY`) speaking a bounded
   little-endian binary protocol: every message is an 8-byte header (object
   id `u32`, then size `u16` ⋅ opcode `u16`) plus word-aligned arguments,
   **max message 4096 bytes** (the reference implementation's own bound —
   we declare the same). Framing it is the `Http.ck` span walk; draining it
   is the Wayward window; serving it is the `HttpListener` tick. The
   protocol roster we speak is **closed** (§4a). The socket leaves needed
   are **already landed** (`Floor.ckh` — `socket`/`connect`/…, the nine-leaf
   family), and the serving tick rides the same `epoll` trio the networking
   plan already sanctioned.
2. **It runs where the owner lives.** Arch + a Wayland compositor is the
   dev machine; a CkLang window opens beside the terminal that built it. No
   VT switching, no root, no display-server takeover.
3. **Software rendering is the game-loop answer at v0 scale.** An IDE frame
   is fills + glyph blits over a CPU buffer — memory-bandwidth work a
   single core does in well under a frame budget (§5). GPU (`linux-dmabuf`,
   Vulkan) is a later substrate behind the same `Surface` actor, not a v0
   need. **(PROPOSED: GPU explicitly out of v0 scope.)**
4. **DRM/KMS stays reachable.** The `Surface`'s contract is "bounded pixel
   buffer + damage rects + present". A DRM backend presents the same
   contract with `ioctl` instead of wire messages — the two-renderers-one-
   `UI`-type promise of `docs/editor.md`, kept at the pixel layer too.

### 4a. The closed v0 protocol roster **(PROPOSED)**

Exactly the interfaces a first window needs, nothing speculative: 
`wl_display` (sync, get_registry; error/delete_id), `wl_registry` (bind;
global/global_remove), `wl_callback` (done), `wl_compositor`
(create_surface), `wl_shm` (create_pool; format), `wl_shm_pool`
(create_buffer, destroy), `wl_buffer` (destroy; release), `wl_surface`
(attach, damage, frame, commit), `xdg_wm_base` (get_xdg_surface, pong;
ping), `xdg_surface` (get_toplevel, ack_configure; configure),
`xdg_toplevel` (set_title; configure, close), `wl_seat` (get_pointer,
get_keyboard; capabilities), `wl_pointer` (enter/leave/motion/button/axis),
`wl_keyboard` (keymap/enter/leave/key/modifiers). Fourteen interfaces; the
object table is `List<ObjectSlot, 64>` (id → interface tag); anything the
compositor advertises beyond the roster is ignored by construction (an
unbound global costs nothing). Message bounds: header 8 bytes, message ≤
4096 bytes, inbound window = the connection's Wayward, outbound = one
bounded build region — the `Conn` shape of `plan_actor_networking.md` §6
with exactly one connection.

### 4b. The floor delta — four leaves + one widening, all owner-pending

Every entry is a pure 1:1 emission (one syscall, zero translation, `Region`
for every pointer parameter — the `plan_net.md` §0 signature law). None is
landed by this plan; each is **(PROPOSED — owner ratification pending)**,
the `fstat` discipline of `plan_actor_networking.md` §4:

| leaf | x86-64 nr | signature | first consumer |
|---|---|---|---|
| `Floor::sendmsg` | 46 | `(fd: i64, msg: Region, flags: i64) -> i64` | passing the `wl_shm` pool fd (`SCM_RIGHTS`) |
| `Floor::recvmsg` | 47 | `(fd: i64, msg: Region, flags: i64) -> i64` | receiving the keymap fd |
| `Floor::memfd_create` | 319 | `(name: String, flags: i64) -> i64` | the pixel pool |
| `Floor::ftruncate` | 77 | `(fd: i64, len: i64) -> i64` | sizing the pool |
| `Floor::mmap` **widening** | 9 | `(addr: usize, len: usize, prot: i64, flags: i64, fd: i64, off: i64) -> usize` | mapping the pool |

The `mmap` widening is the precedent already set: today's
`mmap(bytes: usize)` is a *narrowed spelling* of syscall 9 (anonymous,
RW-only), exactly as the 2026-07-19 "IO widening" owner decision widened the
file/socket family — same syscall, the full argument surface exposed, still
one instruction, zero translation. The narrow spelling can remain as
`Alloc`'s convenience over the wide leaf. **No `ioctl` is requested** — it
is only needed by the deferred DRM backend, and it is parked with it (the
`fstat` pattern: named, justified, not in this plan's build order).

**Until the leaves land**, everything above the present stage is buildable
and provable: the parsers, the graph, layout, paint-into-a-region, and the
**terminal renderer** (`write_bytes` of ANSI into a tty — zero new leaves)
carry the gate ladder to a real interactive program before the first
Wayland gate (§10).

### 4c. The browser — the v0 REFERENCE SEAT (owner ruling, 2026-07-23)

Before either native renderer runs, the whole pipeline is validated
through a **real browser** served over the **ratified networking law** —
the owner's ruling, and the cheapest possible reference: a mature
HTML/CSS implementation we did not write renders the v0 subsets, and
HTMX-style fragment responses exercise the patch law end to end
("reactive over http" first; the same patches ride UDP/Ring "when
native" — the transport law, `plan_ui_reactivity.md` §5).

- **Zero new machinery:** the browser seat is `serve_index_http` +
  `counter_http` (`plan_actor_networking.md` §10) with this plan's
  serializer in the handler — a parallel test server is *rejected* (§11).
- **Zero new floor surface:** it needs no §4b leaf — it front-runs them.
- **What it proves / what it can't:** grammar validity, patch precision,
  the fragment format, the wire path — yes; native frame budgets, damage
  rects, text rendering — no (the native gates' job, unchanged).
- The serializer itself is **landed today** as the `browser_emit` stone
  (§10); the live gate `browser_counter` rides the actor slices.

The judgment on ordering (**PROPOSED**): the browser seat comes **first
in the validation order** — the grammars and patch law are proven against
the reference renderer before the native seat consumes them — while the
native ladder (leaves, Wayland codec, Surface) proceeds **alongside**, as
its dependencies are owner-gated anyway. Nothing native waits on the
browser except the formats it would otherwise have guessed.

### 4d. Input — the honest v0 keyboard note **(PROPOSED)**

`wl_keyboard` delivers keycodes plus a keymap **fd** in xkb text format;
full xkb parsing is a large grammar this plan refuses to smuggle in. v0:
decode evdev keycodes through a **built-in bounded table** (us-layout,
`List<KeyRow, 128>`: keycode → unshifted/shifted `Char`), track modifiers
from `wl_keyboard::modifiers` — enough for the IDE gate to edit text. The
keymap fd is received and closed. Full xkb is a **deferred consumer-driven
slice** over the same `File`/parse machinery, exactly the JSON-escapes
deferral shape (`plan_actor_networking.md` §3b). International input (IME)
is out of v0 scope, named honestly.

## 5. The frame loop — render like a game, on the tick

There is no render thread and no vsync callback: the **serving tick**
(`Clock::tick`, the one grain) drives everything, and the compositor's
`wl_callback::done` (frame pacing) arrives as a wire event like any other.
One tick pass of the `Display` actor, in order — each step bounded, the
`HttpListener` serving-pass anatomy:

```
tick:
  1. drain the wire         epoll(0) → recvmsg/read into the Wayward window
                            → decode events → typed messages → Supervisor::send
                            (pointer/key → the hit component's ring; configure,
                             buffer-release, frame-done → the Surface's ring)
  2. (dispatch)             the same tick drains component rings: handlers run,
                            `with mut` fires, patch glue enqueues NodePatch
                            messages on the Surface's ring (plan_ui_reactivity §4)
  3. drain patches          Surface: for each NodePatch — update bound value,
                            re-layout the damaged subtree, paint into the back
                            buffer, accumulate the damage rect
  4. present                any damage? attach + damage(rects) + commit on the
                            wire; swap back/front; else: nothing — an idle
                            frame costs an epoll(0) and two empty ring probes
```

**The no-per-frame-allocation inventory** — everything below is acquired
once at spawn and over-written forever (the Ring discipline):

| buffer | size | policy |
|---|---|---|
| front + back pixel buffers | `2 × MaxW × MaxH × 4` bytes, one `wl_shm` pool | over-write; a configure beyond `MaxW×MaxH` clamps to the declared max **(PROPOSED — clamp, not crash: the compositor's suggestion is environment, not program state — the §3a error-law split)** |
| damage list | `List<Rect, 64>` | reset each frame; overflow → one full-window rect (coarsen, never grow) |
| patch ring | the Surface's `NodePatch` ring, `concurrency × block_size` | the mailbox law verbatim |
| layout rects | one `Rect` per node, per component table | over-written on re-layout |
| wire windows | inbound Wayward + outbound build region | the `Conn` law |

**The budget, worked (the game-render honesty check).** 1920×1080×4 =
8.3 MB per full repaint; at ~10 GB/s single-core fill bandwidth that is
~0.8 ms — a full-window worst case fits a 120 Hz frame with 7× headroom,
and the *typical* IDE frame (a keystroke) damages one glyph cell and one
status-bar span: ~2 KB painted, ~50 glyph blits, microseconds. The design
never *needs* the worst case: damage is precise because the dependency
graph is precise — that is the whole point of compile-time reactivity
(`plan_ui_reactivity.md` §0). Tick rate for interactive gates: 1 ms
(`Clock::tick(serve, 1)` — the networking listener's rate); the frame-done
event gates presents so a busy compositor is never flooded (commit only
after the previous `done` — one in flight, a bounded depth of 1).

## 6. Text — a bounded font, because the IDE is monospace anyway

**v0 renders text from a PSF2 bitmap font.** **(PROPOSED)** PSF2 (the Linux
console font format, `/usr/share/kbd/consolefonts/*.psfu`) is a 32-byte
header + a flat glyph array — a format so small its parser is a page of the
`Http.ck` span idiom over the landed `File` law. A monospace 8×16 (or
16×32 for hi-dpi) bitmap font gives the IDE real, crisp text with:

```
sizeof(Font)  = header(32) + 512 glyphs × 32 bytes (16×32 ÷ 8)   = 16 416
glyph blit    = h × w bit-tests + stores — while<32> over while<16>
text run      = n × glyph blits, n ≤ the run's declared String<N> bound
```

- **Why this is honest, not a cop-out:** the target app is a code editor —
  monospace is the *correct* typography, not a compromise; cell-grid layout
  makes hit-testing and damage rects exact (a keystroke damages one cell);
  and the Unicode coverage of a PSF2 (512 glyphs) bounds the v0 text law
  the same way the JSON v0 subset bounds the wire (`plan_actor_networking`
  §3b): codepoints outside the font render the replacement glyph, never
  crash.
- **TrueType/shaping is a deferred slice, not a rejected one** — outline
  parsing, hinting, and shaping are pure CkLang over `File` + arithmetic
  when a consumer (proportional UI text) demands them; nothing in the
  `Surface` contract assumes cells. **UTF-8 decode** rides the landed byte
  walks (a `while<4>` accumulate); v0 text storage is bytes with UTF-8
  decoded at paint (the editor buffer law, §10).

## 7. Every size is a sum — the worked IDE ledger

The `plan_actor_state.md` §3 discipline over the whole program (bounds are
v0 declarations, **(PROPOSED)**; `String<N>` counts `16 + N`, scalars
word-round to 8 — the networking plan's §2a convention):

```
── the platform actors ──────────────────────────────────────────────
Node                     = kind 8 + parent 8 + span (16+8) + class (16+8) = 64   (plan_ui_html §3)
component node table     = 8 (len) + N × 64          N = 256   →   16 392
layout rects             = 256 × 32 (x,y,w,h)                  =    8 192
NodePatch                = target 8 + kind 8 + value String<256> (16+256) = 288

Display (the wire owner, 1 instance)
  lfd/epfd/ticks/serial  = 4 × 8                               =       32
  object table           = 8 + 64 × 16 (iface tag, version)    =    1 032
  inbound Wayward        = 4 ways × 4 096                      =   16 384
  outbound build region  = 4 096                               =    4 096
  ring(WireEvent)        = 40 + 16 × (8 + 32)                  =      680
  sizeof(Display)        ≈                                          22 264

Surface (pixels + patches, 1 instance)
  pool (2 × 2560 × 1600 × 4)                                   = 32 768 000
  damage list            = 8 + 64 × 32                         =    2 056
  ring(NodePatch)        = 40 + 16 × (8 + 288)                 =    4 776
  font                   =                                         16 416
  sizeof(Surface)        ≈                                     32 791 296

── the IDE component actors ────────────────────────────────────────
EditorBuffer
  lines                  = 8 + 4 096 × (16 + 256)              = 1 114 120
  cursor/sel/scroll      = 6 × 8                               =       48
  ring(KeyDown)          = 40 + 32 × (8 + 16)                  =      808
  node table + rects     ≈ 16 392 + 8 192                      =   24 584
  sizeof(EditorBuffer)   ≈                                      1 139 560

FileTree
  entries                = 8 + 512 × (16+64 + 8 + 8)           =   49 160
  ring(Click/KeyDown)    ≈                                          1 000
  node table + rects     ≈                                         24 584
  sizeof(FileTree)       ≈                                         74 744

StatusBar + EditorRoot   ≈                                         30 000

program_size ≈ 22 264 + 32 791 296 + 1 139 560 + 74 744 + 30 000
             ≈ 34.1 MB   — of which 32.8 MB is the declared max pixel pool
```

Every term derives from a declaration; the compiler can print the number
before the program runs (`CLAUDE.md`). The pool dominates by three orders
of magnitude — which is the argument *for* this design: the whole UI
machine (parse tables, graphs, patches, fonts, text buffers) costs ~1.3 MB;
the pixels cost what pixels cost; and there is no browser to add 1.5 GB.

## 8. Compiler & floor dependencies — what this plan rides on

The honest table, the networking plan's §8 discipline. **This plan adds
zero compiler mechanisms of its own**; the stones prove the leaf-free
stages on today's compiler.

| dependency | owned by | without it |
|---|---|---|
| actor slices §8·1-8 (region-as-record, registry, send layering, `ActorRef`, `Receive` coherence, tick + `Clock::tick`) | `plan_actor_state.md` §8 | no component/Display/Surface actors; the leaf-free stones still run (they are actor-free by design) |
| the `epoll` trio leaves | sanctioned, landing in `plan_actor_networking.md` §9·4 | the Display serving tick would blind-poll |
| `List<T, N>` / String-in-record layout | values slice (`plan.md` slice 8) | node/entry/line tables can't rest in records; stones use flat-region tables instead (the bootstrap spelling, exactly RouteParser's captures) |
| `sendmsg`/`recvmsg`/`memfd_create`/`ftruncate`/`mmap`-widening | **this plan, §4b — owner-pending** | no Wayland present stage; the ladder stops at the terminal renderer |
| `view`/`style` block sugar + build-time template parse | its own later slice **(PROPOSED)** | gates hand-write the desugared `const` tables — nothing blocked |
| `reactive` member + the E06xx cross-check | the reactivity slice (`docs/ui/reactivity.md`) | gates hand-write recomputes in the patch glue — nothing blocked |
| `Html.ck`/`Css.ck` parse units | **this plan** — pure CkLang over landed leaves | — (stone `html_parse` proves the first, today) |
| or-union returns, effects framing | their own slices | bootstrap spellings (negative codes, plain modules) — the §3a/§4 networking pattern |

**Bootstrap honesty on parse timing:** the *target* is the sugar slice
parsing `view`/`style` at build and emitting the `const` tables. Until it
lands, a component's tables are either hand-written (the gates) or parsed
at **spawn** by `Html.ck`/`Css.ck` (one bounded parse into the actor's own
tables at init — spawn-time cost, zero steady-state cost). Both are the
same tables; the sugar changes *when*, never *what*. (`plan_ui_html.md` §7.)

## 9. The change, in build order

Pure-CkLang, leaf-free steps front-run every dependency (the networking
§9 discipline); each lands with its witness.

1. **`Html.ck` v0 parser** + stone **`html_parse`** — the closed grammar to
   a flat node table, on today's compiler, no actors (§10). *(landed with this
   plan — see the stone.)*
2. **The reactivity desugar, by hand** + stone **`reactive_dirty`** — dirty
   mask, const dep table, precise recompute, message-driven, no actors
   (`plan_ui_reactivity.md` §4/§8). *(landed with this plan.)*
2b. **The browser-seat serializer** + stone **`browser_emit`** — the page
   walk + the patch-fragment walk emitting the §4c seat's exact bytes
   (`plan_ui_reactivity.md` §5a), byte-for-byte asserted; no actors, no
   networking. *(landed — owner ruling 2026-07-23.)*
2c. **Gate `browser_counter`** — the browser seat LIVE over the ratified
   wire (§10); rides the actor slices + `counter_http` machinery, so it
   lands the moment they do — ahead of every native-renderer gate.
3. **`Css.ck` v0 parser** + a `css_parse` stone — the property roster to a
   flat rule table (`plan_ui_html.md` §2).
4. **The layout law** + a `layout_flex` stone — node table + rules + a
   window size → rects, asserted numerically (`plan_ui_html.md` §6).
5. **`Font.ck`** (PSF2 parse over `File`) + a `glyph_psf2` stone — parse,
   blit one glyph into a region, assert the bits (§6).
6. **The terminal renderer** + gate **`tui_counter`** — the full pipeline
   (template → graph → layout → paint → ANSI present) as one interactive
   program; rides the actor slices; zero new leaves (§10).
7. **The §4b leaves land** (owner ratification first) — five `PassThrough`
   rows, the socket-family pattern.
8. **`Wayland.ck`** (the wire codec: framing, the roster, the object
   table) + gate **`wl_handshake`** — connect, bind globals, assert the
   roster; needs a headless compositor in the test container (a dependency
   of the gate, noted, not of the design).
9. **The `Display`/`Surface` actors** + gate **`frame_clear`** — first
   pixels: a window, one fill color, damage, commit.
10. **Gate `counter_native`** — the `Counter` component, clickable, on
    screen: the full §0 rule live.
11. **Gate `ide_shell`** — the end-boss (§10).
12. *(their own later slices)* the `view`/`style` sugar; TrueType; xkb;
    DRM/KMS backend; GPU present; `docs/ui/composition.md`'s props/slots.

## 10. The corpus gates — the ladder to the IDE

The IDE drives this plan the way `counter`/`counter_http` drive the actor
plans (owner commission: *first target app is an IDE for CkLang itself*).
The ladder, each gate naming what it proves; the first two are **landed
stones** (this plan's run), the rest are named targets:

- **`html_parse`** *(landed, `ck_driver/tests/html_parse_run.rs`)* — the
  closed HTML subset parses to a flat, bounded node table in pure CkLang on
  today's compiler: element nesting, one attribute, text nodes; shape and
  spans asserted byte-for-byte; malformed input → negative code. No actors,
  no new leaves, freestanding-clean.
- **`reactive_dirty`** *(landed, `ck_driver/tests/reactive_dirty_run.rs`)*
  — the hand-desugared reactive component: messages drained from a ring,
  `with mut` + dirty mask, a `const` write-set×read-set table, and the
  assertion that **exactly** the dependent "nodes" recompute — Svelte-4
  semantics, zero runtime tracking, no actors.
- **`browser_emit`** *(landed, `ck_driver/tests/browser_emit_run.rs` —
  owner ruling 2026-07-23)* — the browser seat's wire format proven today:
  the Counter node table + reactive slots emit the full page (103 bytes)
  and the Inc patch-fragment response (52 bytes, the `hx-swap-oob` shape),
  both asserted byte-for-byte; document-order walk with the open-element
  stack; generated `ck-<instance>-<node>` patch targets. This is the
  `browser_counter` gate's serializer, landed early — not a mock.
- **`browser_counter`** *(target — FIRST live gate in the validation
  order, §4c)* — the `counter_http` composition with the `browser_emit`
  serializer in the handler: `Main` spawns the Counter component + the
  listener; `GET /` serves the page shell + component (initial render);
  `POST /inc` dispatches `Inc` and answers the §5a fragment; the
  in-process Tcp client (the `serve_index_http` client shape) asserts
  **initial page bytes** and **a patch round-trip** byte-for-byte —
  curl-level CI, no browser binary required. What CI cannot assert —
  the browser actually *rendering* the subset and htmx actually
  *swapping* — is the human-in-a-browser check on the same served URL
  (and, today, on `browser_emit`'s page written to a file): a manual
  validation aid, never a gate. Rides: the actor slices +
  `plan_actor_networking.md` §8/§10 machinery; nothing else.
- **`css_parse`**, **`layout_flex`**, **`glyph_psf2`** — steps 3-5 above,
  each a freestanding numeric assertion.
- **`tui_counter`** — the counter component live in a terminal: keys in
  (`read_bytes` on stdin), typed messages, precise patches, ANSI paint of
  only the damaged cells. The full reactive pipeline with zero new floor
  surface — the platform's `messaging`-moment.
- **`wl_handshake`**, **`frame_clear`**, **`counter_native`** — steps
  8-10: the wire, the first pixels, the first native interaction.
- **`ide_shell`** — the end-boss. One program: `EditorRoot` hosting
  `FileTree` (a real directory listed via `File`), `EditorBuffer` (a
  `.ck` file loaded into the bounded line table; cursor, insert, delete,
  save via `File`; visible-lines syntax highlight from a bounded CkLang
  token scan at paint time — no highlight cache, the §6 discipline),
  `StatusBar` (line:col, dirty flag — reactive members over the buffer's
  state). Keystroke → message → `with mut` → patch → one damaged cell
  painted → commit. Asserts: edit round-trip (load, edit, save,
  byte-compare), patch precision (the meta stream carries which nodes
  repainted — a keystroke never repaints the tree), and the §7 sizes
  (the binary's declared `program_size` matches the ledger). This gate is
  `docs/editor.md`'s v0 source-editor slice, delivered on the native
  substrate instead of egui.

## 11. Rejected realizations

Each is §1 again; any interim states its honesty and dies into this design.

- **A browser/webview host, a WebGL/canvas target as the primary** — the
  web is *a* renderer target for the same components (the HTMX wire path,
  `plan_ui_reactivity.md` §5), never the platform.
- **A VDOM, a runtime diff, runtime dependency tracking** — the graph is
  compile-time; the refusal is priced in `plan_ui_reactivity.md` §7.
- **egui/GTK/Qt FFI, or any Rust in the binary** — the editor's egui shell
  is bootstrap scaffolding, superseded (§12).
- **A widget object tree, per-frame allocation, growable buffers, an
  unbounded scene graph** — tables, rings, declared maxima, the crash law.
- **`ioctl` landed "while we're here"** — it belongs to the deferred DRM
  backend and parks with it (the `fstat` discipline).
- **A generic Wayland binding generator** (parse the XML protocol files
  into stubs) — the roster is closed and hand-written; a generator is
  tooling that emits CkLang into the repo *later*, never compiler behavior
  (the JSON-impl-generator note, `plan_actor_networking.md` §3c).
- **Full xkb, IME, TrueType, shaping, GPU in v0** — each named, each
  deferred to a consumer-driven slice, none blocking the ladder.
- **A second reactivity model for the web target** — one graph, one patch
  law; the wire carries the same patches as the Surface ring.
- **A parallel test server for the browser seat** — `browser_counter` is
  `counter_http`'s machinery with this plan's serializer in the handler;
  a bespoke test listener would be a second wire law (owner ruling
  2026-07-23 folded in via §4c; the networking gates are REUSED, never
  duplicated).

## 12. Relationship to prior docs

- **`docs/ui/reactivity.md`** — the entry law, carried whole: the model
  (actor-loop reactivity, `reactive`, effects-explicit, no VDOM) governs
  `plan_ui_reactivity.md`; its `state { }`/`self with mut` spellings read
  under `plan_actor_state.md` §2 (actor-scope `let mut`; `x with mut (e)`),
  per that plan's own revision of `plan_actor.md`. Delta table:
  `plan_ui_reactivity.md` §2.
- **`docs/editor.md`** — thesis carried: the editor is a CkLang program,
  built of actors, observable through the meta stream; TEA-with-actors and
  HTMX-style rendering are this plan's §2/§5 made concrete. **Revised**
  **(PROPOSED)**: the egui shell + Rust `Render` provider path is
  superseded by the native `Display`/`Surface` substrate (§4); "UI as
  data"'s `data UI {}` ADT sketch is realized as the bounded node table
  (`plan_ui_html.md` §3 — same intent, sized shape); the `view() -> UI`
  slot question resolves to the `view { }` template block (§2); "two
  renderers, one set of actors" survives literally — terminal, Wayland,
  and the HTMX wire are three presenters of one patch law.
- **`plan_actor_networking.md`** — consumed as-is (RATIFIED): the wire
  discipline, `Conn`/Wayward/tick anatomy (§4-§5 here), and the entire
  web-target patch path (`plan_ui_reactivity.md` §5) are its machinery.
- **`plan_actor_state.md` / `CLAUDE.md` actor model** — governing,
  untouched: components are its actors; every size here is its record fold.

---

**Ratification ledger — all PROPOSED (owner ratification pending), none
ratified by this run:**

- **UI-P1** — component granularity: stateful/evented component = actor;
  stateless fragment = pure fn (§2).
- **UI-P2** — `view { }` / `style { }` as structural sugar over `const`
  tables + patch glue; gates hand-write the desugar (§2, §8).
- **UI-P3** — the five-stage pipeline and its compile-time/run-time split
  (§3).
- **UI-P4** — native substrate v0: Wayland client over `wl_shm` software
  buffers; terminal renderer as the zero-leaf stepping stone; DRM/KMS
  deferred (not rejected); X11/fbdev rejected; GPU out of v0 (§4).
- **UI-P5** — the closed 14-interface Wayland roster + wire bounds (§4a).
- **UI-P6** — the floor delta: `sendmsg`, `recvmsg`, `memfd_create`,
  `ftruncate`, and the `mmap` widening — five pure 1:1 rows, owner-pending;
  no `ioctl` (§4b).
- **UI-P7** — v0 keyboard: built-in us-layout keycode table; xkb/IME
  deferred (§4d).
- **UI-P8** — the frame loop on the serving tick; the no-per-frame-
  allocation inventory; configure-clamp (not crash) at the declared max;
  damage-coarsen (not grow) on rect overflow (§5).
- **UI-P9** — v0 text: PSF2 bitmap font, cell grid, replacement glyph;
  TrueType/shaping deferred (§6).
- **UI-P10** — the v0 bounds ledger of §7 (N=256 nodes, 4096 lines,
  512 entries, 2560×1600 max surface, …).
- **UI-P11** — the build order (§9) and the gate ladder culminating in
  `ide_shell` (§10).
- **UI-P12** — `docs/editor.md` revision: egui shell superseded by the
  native substrate; node table realizes the `UI` ADT (§12).
- **UI-P13** *(under the owner ruling 2026-07-23 — the ruling is law, the
  elaboration PROPOSED)* — the browser as the v0 REFERENCE SEAT: validated
  over the ratified networking machinery (no parallel server), first in
  the validation order with the native ladder proceeding alongside; the
  `browser_emit` stone (landed) + `browser_counter` gate and its
  §10/§5b assertability split (curl-level CI now; human-in-a-browser as a
  manual aid only) (§4c, §9·2b-2c, §10).
- **UI-P14** *(same ruling)* — the transport-agnostic patch wire: one
  `NodePatch` format over Ring / HTTP-fragment / UDP-datagram carriers;
  UDP is the native *transport* layer and Wayland the *present* layer —
  composed, not competing (the full law and its open option:
  `plan_ui_reactivity.md` §5, UR-P10/P11).

Grammar-level decisions (HTML/CSS subsets, node model, layout law) are
ledgered in `plan_ui_html.md`; reactivity-law decisions in
`plan_ui_reactivity.md`.

**References:** `docs/ui/reactivity.md`; `docs/editor.md`;
`plan_actor_state.md`; `plan_actor_networking.md` (P1-P11, ratified);
`plan_net.md` / `plan_wayward.md` / `plan_file.md` (landed substrate);
`Floor.ckh` (leaf inventory — verified: sockets landed; no
`sendmsg`/`recvmsg`/`memfd_create`/`ftruncate`/wide-`mmap`/`ioctl`/`epoll`
as of this writing); `Ring.ck` / `RouteParser.ck` / `Http.ck` /
`LiteralDSL.ck` (the memory + parsing precedents).
