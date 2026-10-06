# Run — browser_emit

Carried over from the retired `browser_emit_run.rs`, which asserted this by hand.

The **`browser_emit` exploration** gate: the browser seat's WIRE FORMAT
— the owner ruling of 2026-07-23 ("Test the HTML and the reactivity
through a browser… if we are reactive over http, we can be reactive over
Udp when native") made machine-checkable today, with zero actors, zero
networking, zero new floor surface. The stone builds the Counter
component's flat node table (the `plan_ui_html.md` §4 worked example),
runs the hand-desugared reactive tail (the `reactive_dirty` law) to fill
the bound-value slots, then EMITS the two payloads the `browser_counter`
gate will serve over the ratified `plan_actor_networking.md` wire, and
asserts both BYTE-FOR-BYTE:

- the full PAGE, document order, open-element stack walk:
`<div class="counter"><button><span id="ck-0-2">3</span> x 2 =
<span id="ck-0-4">6</span></button></div>` (103 bytes, length pinned);
- the Inc handler's PATCH FRAGMENT response (the hx-swap-oob
multi-fragment shape): `<span id="ck-0-2">3</span><span
id="ck-0-4">6</span>` (52 bytes).

A binding node serializes as `<span id="ck-<instance>-<node>">v</span>`
— the stable generated patch target of `plan_ui_reactivity.md` §5a. This
is the gate's serializer itself, not a mock: `browser_counter` reuses
these emitters behind the `serve_index_http`/`counter_http` machinery
once the actor slices land.

- `browser_emit` → **exit 42**: page and fragment both matched
byte-for-byte (10 = page mismatch, 11 = fragment mismatch).

Freestanding "Done when" properties mirror `messaging_run.rs`: empty
NEEDED, empty `nm -u`, no libc/`ck_rt` symbols, low KB. Docker + host
binutils are hard requirements, so this is not `#[ignore]`d; a
process-unique work name plus a `Drop` guard keep it parallel-safe.

```run
exit: 42
```
