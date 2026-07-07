# The Editor

## What it is

CkLang ships with its editor. There is one canonical editor, maintained alongside the compiler and the runtime, distributed in the same toolchain as `ck edit`.

The editor exists because CkLang's primary author is an AI agent (see [principles.md](principles.md#designed-for-ai-not-for-human-comfort)). The AI generates the code; the AI consumes the meta substrate; the AI proposes patches. The human needs a window into all of that. The editor is that window: source editor, diagnostics, actor tree, endpoint inspector, replay scrubber, supervision-tree visualizer. One artifact, one process, one place the human goes — and crucially, an artifact built from the same primitives as the program it is inspecting. The load-bearing reason for that last constraint is **observability**: an editor built from the same actors, effects, and meta-stream as the program lets you inspect the editor with the same tools you inspect any program. The Smalltalk inspiration is observability, not image-based persistence; "everything is an actor, including the editor" is how we get there on the file-based side of the axis. The corollary that the editor is therefore a CkLang program — same actors, same effects, same supervision — is downstream of that.

## Present and destination

This doc describes both the **destination architecture** (the editor as a CkLang program producing UI-as-data, rendered by egui) and the **present scaffold** (a Rust+egui binary that already exists). They are the same artifact at two points on its evolution path, not two artifacts.

The present scaffold lives at [`~/Projects/CkEditor`](../../CkEditor) — a sibling repo today, bundled into the toolchain at ship time. It is **the editor**, not a placeholder for one. It is the base from which work proceeds: when we need to host or run CkLang code interactively, the host is CkEditor; when we extend the editor's behaviour, we extend CkEditor. The fact that CkEditor's UI is currently driven by Rust code, not by CkLang actors emitting UI-as-data, is a bootstrap reality — the same shape as "the v0 compiler is in Rust" — not a disqualification. The destination is hosting CkLang programs inside CkEditor; the bridge is the `ck-highlight` binary today, more boundaries as the language grows the surfaces the editor consumes.

Do **not** build parallel editor scaffolding (small egui demos, ad-hoc `scripts/run.sh` UIs, fresh CkLang-host harnesses) as a separate substrate. Every such artifact is one more thing to retire later. The growth path is CkEditor → CkEditor hosting more of itself in CkLang → eventually the renderer is the only Rust piece, then that goes too.

## Lineage

The editor borrows from five traditions, taking a different thing from each, and explicitly rejects one piece of one of them:

| Borrowed from | What we take |
|---|---|
| **Delphi / Turbo Pascal** | Single bundled toolchain. Compiler + editor + run + build under one `ck` binary. File-based source of truth. |
| **Erlang Observer** | Side-car inspection over the same actor protocol the program uses. Read mostly; *send message* is the principled write. |
| **Erlang / BEAM** | Hot code reload at message boundaries. Supervisor-aware. The actor model is the reload unit. |
| **rr / Pernosco** | Deterministic replay debugging via recorded effect streams; re-run against alternate providers to verify proposed patches. |
| **Smalltalk** | **Observability of every action.** Every assert, send, receive, spawn, despawn, effect call, error raise — *observable through one structured stream*. The Smalltalk discipline is "everything in the system is inspectable through one substrate"; we borrow that, applied to actions and events. The image model — persistence-by-snapshotting, direct mutation of live objects — is rejected: files remain source of truth. |

The defining axis between *Smalltalk borrowed* and *Smalltalk rejected* is **image vs files as source of truth.** Smalltalk's living image *is* its artifact; saving means dumping the image. The observability discipline that made the image *useful* — that any object's state and history is reachable by one uniform inspection mechanism — is independent of how persistence works, and it is what we borrow. Erlang has had this since the 90s on the file side without ever being Smalltalk. We follow that path: file-based source, Smalltalk-grade observability.

## The editor is a CkLang program (destination)

The destination architecture. The corollary of the observability decision above: if the editor is built from the same primitives as any other CkLang program, the editor can be observed, hot-reloaded, replayed, and supervised the same way. The present scaffold ([above](#present-and-destination)) is the file-system-level realisation of this; the architecture below is what it becomes once CkLang is doing the work the Rust shell does today.

The editor binary is `ck edit`. What `ck edit` actually does is launch a CkLang runtime, instantiate the canonical editor actor (shipped as part of the toolchain), wire in a small set of host providers (egui, file I/O, network, the compiler-as-effect), and run. The actors do the work. egui paints. The editor's behaviour, layout, refactor logic, replay UI, supervision visualizer, AI-patch review pane — at the destination, all of it is actors; the renderer is dumb, painting whatever those actors emit as `UI` values and routing user input back as typed messages.

```
        ck edit                            
   ┌─────────────────────────────────┐    
   │                                 │    
   │  CkLang runtime                 │    
   │  ┌───────────────────────────┐  │    
   │  │ actor EditorRoot          │  │    
   │  │   ├─ actor SourcePanel    │  │    
   │  │   ├─ actor DiagPanel      │  │    
   │  │   ├─ actor ActorTree      │  │    
   │  │   ├─ actor Replay         │  │    
   │  │   └─ actor PatchReview    │  │    
   │  └───────────────────────────┘  │    
   │                                 │    
   │  Providers (Rust FFI boundary): │    
   │    Render ←  egui shell         │    
   │    File   ←  posix              │    
   │    Net    ←  tokio              │    
   │    Compiler ←  ck_analysis lib  │    
   │    Inspect ←  runtime protocol  │    
   │                                 │    
   └─────────────────────────────────┘    
                  ↕                       
        Inspected program (another        
        CkLang runtime, local or remote)  
```

### Consequences

1. **No separate "editor protocol."** Earlier drafts of this doc had a wire protocol between editor and runtime. There is no such protocol distinct from the rest of the language. The editor's `Inspect` effect provider talks to a running program over the meta-substrate channel; the protocol *is* the meta substrate plus a control channel (see [meta-substrate.md](meta-substrate.md)). Any actor — editor, AI client, dashboard — uses the same channel.
2. **The Rust→CkLang boundary is at providers.** Providers are where host-system code (egui, tokio, file I/O, the compiler library) becomes a CkLang effect. The editor knows nothing about Rust. It knows about effects and messages.
3. **Self-hosting the editor is not a separate concern.** The editor is in CkLang from day 1 architecturally. The bootstrap reality is that the canonical editor's `.ck` source files live in the toolchain and compile against the v0 runtime; before self-hosting, the compiler that builds them is in Rust, but the editor itself is CkLang the whole time.

## Internal architecture

Two patterns shape how the editor's actors compose. Neither is a lineage borrow — they are architectural patterns inside the editor, named here so the design is legible.

### TEA-with-actors

The Elm Architecture (model / view / update) maps onto the actor model directly:

- **Model** = an actor's `state` slots.
- **Update** = the actor's `receive<T>(msg)` handlers, returning new state.
- **View** = a `view` slot the actor declares: `view() -> UI`, called by the runtime whenever the actor's state changes and the editor needs to re-render.

Each editor panel is an actor; the panel's view is a pure function of its state; user input is delivered as typed messages; supervision-tree composition gives nested panels for free. The whole editor is a tree of TEA components rendered by one egui frame loop.

### HTMX-style rendering

HTMX's insight: the server knows the UI, the client renders fragments. Here: the actor knows the UI, the renderer paints fragments. egui is the renderer. The actor produces a `UI` value; the renderer diffs against the previous frame's value and applies. The renderer holds no logic — it has no opinions about what the editor *is*, only how to paint the data it is given.

This means a parallel renderer for HTML is structural, not aspirational. Any actor that produces a `UI` value can be served by an HTML renderer over `http`; the same actor that paints the editor's diagnostics panel can serve a browser's `/diagnostics` page with no port. **Two renderers, one set of actors, one `UI` type.**

## UI as data

`UI` is a standard-library type. Sketch — exact shape deferred to its own doc, but the shape constraints are clear:

- A pure data ADT (a `data UI { ... }` sum type with variants for primitives — text, button, list, panel, input — plus structural composition).
- Serializable (falls under the editor's serializability requirement; see [Constraints](#constraints-this-places-on-the-language)).
- Diff-friendly (the renderer's job is to compare new `UI` against last frame and emit minimal egui draw calls).
- Renderer-agnostic (no egui types leak into it; HTML renderer, JSON-for-mobile renderer, terminal renderer all consume the same shape).

User input flows back as typed messages. A `Button { label, on_click: MsgT }` says "if clicked, emit `MsgT` into the producing actor's mailbox." The renderer's only outbound responsibility is routing input events to message sends. No event handler logic lives renderer-side.

Open: whether `view` is its own actor slot, or unified with `http` under content negotiation (so the same slot serves egui by returning `UI`, and a browser by returning HTML). The content-negotiation framing is tempting because it is uniform; the separate-slot framing is tempting because it makes the editor's actors structurally distinct from web-serving actors. Decision deferred.

## Actor-driven mutations

Every mutation the editor performs is a message to an actor that returns a structured changeset. The editor's "save," the AI's "apply patch," and a future user's "rename symbol" all go through the same mechanism.

Concretely: when the user clicks save, the source-panel actor sends a `WriteFile { path, contents }` message to a `FileActor`. The `FileActor` performs the manipulation — possibly formatter, possibly validation, possibly compiler refresh — and returns a `Changeset { applied: bool, diff: Diff, errors: List<Err> }`. The editor renders the changeset in a diff pane. The save is observable, replayable, auditable, and — critically — the *same actor message* that the AI uses when proposing a patch.

This unifies two things I had as separate in earlier drafts:

- **Editor mutations and AI patches use one channel.** The "AI integration UI" question stops being a separate feature surface. The AI sends `ProposePatch { file, diff }` to a `PatchActor`; the editor's review pane reads the actor's state; the human clicks accept; the editor sends `ApplyPatch { id }`. Same shape as a save.
- **The meta substrate observes mutations the same way it observes everything else.** A save emits the same kind of meta events as any other actor message. Mutations are first-class observable.

## What ships in v0

Minimum viable editor. Anything past this list is v1+.

- **Source editor**: per-file tabs, syntax highlighting, error squiggles, hover for type and docstring, jump-to-definition. No refactor / rename.
- **Diagnostics panel**: project-wide errors and warnings, click to navigate. Errors render with stable error codes.
- **Actor tree**: live view of running actors under supervision. Click an actor → state slots, mailbox depth, supervision policy, last N messages.
- **Endpoint inspector**: list of actors with `http` slots, derived at compile time from `const path` declarations. Click → form for the request body, send, see response. History of past calls.
- **Endpoint fuzzer**: generate inputs from the endpoint's declared request type; replay failing inputs; shrink. Requires `Arbitrary`-style derivation in the type system.
- **Meta event stream**: live log of meta events (effect calls, assert outcomes, panics, supervisor decisions), filterable by actor and event type.
- **Patch review pane**: AI- and tool-generated changesets, with accept / reject. Same actor as the editor's own saves.
- **Run / stop / rebuild**: launch the program from the editor, signal stop, rebuild and hot-reload changed modules.

## What v0 explicitly does not ship

Naming this list keeps scope honest.

- Refactor (rename, extract function, move module).
- Multi-cursor or VSCode-style editing primitives.
- Themes beyond one canonical light + one canonical dark.
- Plugin system. The editor is closed-surface, same as language modules ([principles.md](principles.md#closed-modules)). If the editor needs a feature, it gets added upstream.
- Smalltalk-style direct mutation of live state. The editor talks to running actors via messages and effect-provider swaps — never by writing into their state.
- A standalone debugger window. Stepping is replay-based, scrubbed from inside the editor's replay panel.
- Source-of-truth in anything other than files on disk.
- A separate "editor protocol." Editor ↔ runtime is the meta substrate plus the actor-message control channel; nothing more.

## Communication with inspected programs

The editor's `Inspect` effect provider talks to a running CkLang program over the meta substrate. Same channel for local-process and remote-process inspection.

### Events out — extension of the meta substrate

Today's meta substrate carries: assert outcomes, panic raises, effect operations, actor lifecycle, supervisor decisions. The editor consumes all of them. Format is the existing `MetaEvent` variants — no new emission types introduced for the editor.

### Commands in — new control channel

The control channel is added to the meta substrate (today the substrate is emit-only). Commands:

| Command | Effect |
|---|---|
| `send(actor_id, message)` | Place a message in the actor's mailbox. Subject to the actor's typed mailbox; rejected if the message type doesn't match a declared `receive<T>`. |
| `call_endpoint(actor_path, request)` | Synchronously hit an actor's `http` slot. Returns the response. |
| `change_supervision(actor_id, policy)` | Live update of an actor's supervision policy. Applies on next failure; does not retroactively undo crashes. |
| `reload_module(module_name)` | Trigger hot reload of a module the compiler has just rebuilt. Returns *applied*, *deferred until next safe point*, or *rejected with migration required*. |
| `start_recording(filter)` | Begin a deterministic-replay recording with the given filter. Returns a recording id. |
| `stop_recording(id)` | Close a recording. Returns the captured stream. |
| `replay(recording_id, providers)` | Replay a recording against an alternate provider set. Returns a divergence report. |

Authentication: a local Unix socket inherits filesystem permissions, which is the auth boundary in v0. TCP exposes the substrate to the network and requires explicit auth — deferred to the remote-inspection design. Until then, the runtime refuses to bind TCP unless the operator opts in with an explicit flag.

Versioning: the meta substrate's wire format is semver'd independently of the language. Editor and runtime negotiate at connect. Older editors talking to newer runtimes within the same major work; newer editors talking to older runtimes downgrade visibly.

The control channel additions belong in [meta-substrate.md](meta-substrate.md) once written there; this doc is the *consumer's* view, the substrate doc is the *producer's* view.

## Hot code reload

The save → recompile → reload loop is what makes editing-while-running coherent. The rules apply equally to the user's program and to the editor itself:

- **Reload unit is the module.** A single `.ck` file plus its `.ckh` header form a reloadable unit.
- **Impl-only changes reload automatically.** The runtime swaps the new compiled module at the next safe point.
- **Header changes refuse to reload without a stated migration.** If `Name.ckh` changed, the compiler emits a diff; the editor offers: stop-and-restart, or apply a user-written `migrate` block.
- **Actor state migration is explicit.** Changes to an actor's `state` shape across reload require a `migrate(old_state) -> new_state` slot on the actor. Reload without migration is a compile error.
- **Safe points are message boundaries.** An actor finishes its current message, then swaps code. In-flight effects complete on the old code; the next message runs on the new code.
- **Failure during reload is a supervised event.** A panicked migration is an actor crash; the supervision policy applies.
- **The supervisor tree itself is reloadable.** A reloaded supervision policy applies to future failures, never retroactively.

Because the editor is itself a CkLang program, **editing the editor reloads the editor live.** The source-panel actor edits its own `.ck` file, sends a save to the file actor, the toolchain recompiles, the runtime hot-loads the new editor module, the editor's UI updates without losing its mailbox, open tabs, or replay state. This is the closest experience to Smalltalk that the file-based axis allows.

## Deterministic replay

Replay is what makes the AI's verification loop concrete. The AI proposes a patch; the runtime replays a captured trace against the patched impl; the meta-event divergence is the verification signal. Without replay, "AI verifies its patch" is static analysis. With replay, it is empirical.

### How it works

The runtime is configured per binary with **recording providers** that wrap the production providers for each effect. A recording provider logs every operation's input and output to a trace file *while* delegating to the real provider. The trace, plus the message-scheduling order, plus the source-code version, is sufficient to deterministically re-run the program.

Replay swaps the recording providers for **trace-bound providers** that, instead of doing real work, replay the trace's recorded responses. Effects the patched code calls but the original didn't either fall through to a real provider (configurable) or are flagged as divergence points.

### What this requires of the language

The architecture is mostly there. The remaining requirements:

- **Effect operation args and returns must be serializable.** Today there is no such rule; replay adds it. Every type crossing an effect boundary must implement a structural `Serialize` trait, derived automatically by the compiler for `data`, `record`, primitives, and `List<T>` / `Map<K,V>` of serializable elements. Functions, actor handles, and non-serializable types may not appear in effect signatures. Compile error if violated.
- **Message scheduling must be deterministic given a trace.** The runtime scheduler records and replays the order in which actors process messages.
- **Time, rand, and panic are effects.** All three are already designed as effects; replay providers wrap them.
- **`UI` is serializable.** Falls out of the general rule, but worth naming — the editor's renderer-to-actor channel is itself replayable, so a UI bug can be reproduced from a recorded user-input trace.

### What this does not give us

- Replay is not free time-travel debugging. It re-runs from the trace's start; it does not let you go backward inside a single run.
- Replay is not a substitute for tests. Tests verify behavior under specified inputs; replay verifies behavior under *observed* inputs. Both are needed.
- Replay does not work across major language versions. A trace recorded by CkLang 1.x is not guaranteed to replay under CkLang 2.x; that's an explicit tooling-compatibility boundary.

## The compiler as a library — and as an effect

The editor's existence forces an architectural decision on the compiler that is worth naming explicitly: **the compiler is a library first, a CLI second.** The editor needs incremental name resolution, on-the-fly type checking, diagnostic streaming, and module-level hot reload — query-based, memoized (salsa-style), incremental. Not a batch pipeline.

The library is exposed to the editor as an effect:

```
effect Compiler {
  fn analyze(path: Path)                       -> AnalysisResult
  fn hover(path: Path, pos: Position)          -> HoverInfo or NoHover
  fn diagnostics(path: Path)                   -> List<Diagnostic>
  fn jump_to_def(path: Path, pos: Position)    -> SourceLoc or NoDefinition
  fn rebuild_module(module: ModulePath)        -> RebuildResult
}
```

A Rust-side provider (`mod RustCompiler provides Compiler`) wraps the actual compiler library. The editor's actors call `Compiler::hover(path, pos)` exactly the way they call `File::read(path)`. The compiler is not special; it is a service like any other, with a typed contract, swappable provider, and a bundled test mock.

The implication for `ck` subcommands: every operation (`ck build`, `ckc run`, `ck edit`, `ck inspect`, `ck replay`) is a thin shell over the same compiler library. The CLI is one client; the editor is another via the `Compiler` effect; the LSP server (below) is a third.

## LSP

The bundled editor is the first-party editing surface. But many humans will keep using VSCode or Neovim regardless. We provide an LSP server as a thin adapter over the same compiler library — same name resolution, same type checker, same diagnostics. Feature parity with the bundled editor's source-editing slice (highlight, hover, jump, diagnostics) is the target; runtime inspection and replay stay editor-only because they need the meta-substrate control channel and a richer UI than LSP can express.

This is the Delphi move, not the Smalltalk move. Delphi shipped an IDE *and* its compiler was usable as a backend by other tools. CkLang's compiler library does the same.

## Constraints this places on the language

The editor's existence is not free. Five constraints get tightened by it:

1. **Effect operation signatures must be serializable.** Required for replay. New compile-error class.
2. **Actor state migration is a module-level concern.** Changes to actor `state` shape across module reloads require a `migrate` slot or fail the reload type-check.
3. **No state injection from the editor.** The editor controls the runtime via messages, endpoint calls, supervision policy, and provider swaps — never by writing into an actor's `state` field directly. This is a *design* refusal, not a missing feature.
4. **Meta substrate is load-bearing for the runtime, not optional telemetry.** Three clients (editor, AI, replay) consume the stream; the runtime must emit it reliably under the declared mode. The mode flag (`release` / `dev` / `debug`) still gates emission volume, but the *protocol* for what gets emitted is contractual.
5. **`UI` is a stdlib type with a guaranteed-stable shape.** Because two renderers (egui, HTML, and eventually more) and arbitrarily many actor authors depend on it, changes to `UI` are versioned at language-major granularity. New variants are additive within a major.

These are stated in passing in [meta-substrate.md](meta-substrate.md) and [effects.md](effects.md); they get pulled forward to load-bearing once the editor depends on them.

## Re-opened decisions

The editor's commitment changes the weight of two previously open items in [open questions](open-questions.md):

- **Item 1 (long-lived vs short-lived actors).** The editor visualizes the actor tree; the three kinds need to be distinguishable. The slot-driven implicit version still works for the compiler, but explicit `actor` vs `task` keywords improve editor visualization and AI-comprehension of declarations at a glance. Worth re-deciding under the editor lens.
- **Item 8 (HTTP route templating).** The editor lists endpoints and lets you call them; knowing routes at compile time (= language-level templating) lets the editor render forms without runtime introspection. The same argument applies to the parallel HTML renderer: language-level routes mean the HTML side gets path-binding for free. Language-level wins under the editor lens.

Neither is settled by the editor's existence — both are now design decisions made with the editor as a consumer in mind.

## Open questions on the editor itself

Separate from what is undecided about the language the editor consumes.

- **`UI` ADT shape.** Concrete variants, composition primitives, event-routing convention. Needs its own doc (`docs/ui.md`?) once sketched.
- **`view` slot vs unified `http` slot.** Whether actors declare a separate `view() -> UI` slot or whether the `http` slot under content negotiation serves both renderers. Trade-off above.
- **Diff strategy in the renderer.** Retained-mode (renderer keeps last `UI`, diffs, emits minimal egui draws) vs immediate-mode-passthrough (renderer translates `UI` to egui calls every frame). Probably retained-mode for performance and HTMX-fidelity; deferred.
- **Source-editor implementation.** egui has no rich text editor at the level of CodeMirror or Monaco. Options: `egui_code_editor`, wrap a syntect-style highlighter over a custom buffer, or fork an existing editor crate. Deferred.
- **Project model.** What does the editor open? A workspace with one root `actor Main`? Multiple package roots? Tied to the package-spec story.
- **Remote inspection UX.** v0 connects to a local runtime; the protocol is socket-shaped from day one so remote works "for free." UX for connecting to a remote prod runtime (auth, audit, read-only mode) is its own design surface. Deferred.
- **Editor-actor source location.** The canonical editor's `.ck` source files live somewhere in the toolchain repo. Stdlib? A sibling `editor/` directory? Affects how user-overridable the editor is (closed-surface answer: not overridable, but the source is open).
