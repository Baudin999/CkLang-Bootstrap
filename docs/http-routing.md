# HTTP routing

This document describes how external HTTP requests dispatch to internal actors in CkLang. It covers the route grammar, the standalone route parser, the per-method slot model, static analysis (collision and dead-route detection), OpenAPI emission, and the runtime dispatch path from incoming socket to actor-returned `Response`.

It is the home for what `actors.md` currently sketches under [HTTP actors and auto-routing](actors.md#http-actors-and-auto-routing). When this doc lands, that section in `actors.md` collapses to a stub pointing here.

## Why language-level

A route — `/api/users/{id: Int}` — is structured data, not a string. Four consumers need its structure:

| Consumer | Needs |
|---|---|
| The compiler | Validate placeholders bind to slot parameters with matching names and types; detect collisions between actors' routes |
| The OpenAPI emitter | Typed path parameters, methods, response shapes per route — at build time, from the source |
| The editor's endpoint inspector and HTML renderer (see [editor.md](editor.md)) | Structured route info to list endpoints and render forms |
| AI tooling | Generate routes with compile-time-checked placeholder bindings |

The library-only alternative — `Path::matches(p, "/api/users/{id}")` parsed at runtime — forces each of the four to parse the string themselves and stay in sync. Language-level routing makes the route a typed AST that all four consume. The same argument that makes effects a language feature applies here: structure that several tools need deserves a typed contract, not a string convention.

This is the prepared-statement analogue: URL routes are typed-parameter templates, not interpolated strings.

## The route grammar

A route is a path made of segments. Each segment is a literal, a placeholder, or a wildcard.

```
route       = "/" (segment ("/" segment)*)?
segment     = literal | placeholder | wildcard
literal     = literal-char+
placeholder = "{" name (":" type)? modifier? "}"
modifier    = "?" | "*" | "+"
wildcard    = "*" | "**"
name        = ckLang-identifier
type        = type-ref            // any CkLang type with a FromPathSegment impl
literal-char = url-segment-char except "{", "}", "/"
```

| Form | Meaning | Example |
|---|---|---|
| `/api/users` | Literal path | matches exactly `/api/users` |
| `/api/users/{id}` | Named placeholder, defaults to `String` | matches `/api/users/anything` |
| `/api/users/{id: Int}` | Typed placeholder | matches `/api/users/42`; `id` is `Int` |
| `/api/users/{id: Int}/projects/{slug}` | Multiple placeholders | both bound |
| `/api/users/{id?}` | Optional placeholder | matches `/api/users` and `/api/users/foo` |
| `/api/files/{path: String+}` | One-or-more capture | `path` is `List<String>`; matches `/api/files/a/b/c` |
| `/api/files/{path: String*}` | Zero-or-more capture | matches `/api/files` and `/api/files/a/b` |
| `/api/users/*` | Anonymous single-segment wildcard | sugar for `{_: String}` |
| `/api/files/**` | Anonymous greedy wildcard | sugar for `{_: String+}` |

### Modifiers

| Modifier | Meaning | Type adjustment |
|---|---|---|
| (none) | Exactly one segment | `T` |
| `?` | Zero or one segment | `T or None` |
| `+` | One or more segments | `List<T>` (non-empty) |
| `*` | Zero or more segments | `List<T>` (possibly empty) |

Greedy modifiers (`+`, `*`) consume the remainder of the path and may only appear in the last segment. Mixing greedy and trailing literals is a parse error.

### Literal braces and escapes

`{` and `}` are reserved structural characters in the route grammar. Literal braces in paths are not supported at the source level — use URL-encoding (`%7B` / `%7D`) at the URL layer if absolutely needed; the route parser does not see them.

### Typed segments — the `FromPathSegment` trait

Typed placeholders use a trait to convert URL segments into typed values:

```
trait FromPathSegment<Self> {
  fn from_path_segment(s: String) -> Self or PathSegmentErr
}
```

Built-in impls in the standard set: `String` (identity), `Int`, `Bool`, `UUID`, plus any other primitive that has an unambiguous parse. User types may add their own impls subject to the strict orphan rule (see [traits.md](traits.md)).

A typed placeholder whose `from_path_segment` returns `PathSegmentErr` produces a runtime `400 Bad Request` (see [Error paths](#error-paths)).

## The route parser

Routes are parsed by a standalone parser, not as part of CkLang's main grammar. The parser produces a typed `Route` AST that the compiler, the OpenAPI emitter, the editor inspector, and the runtime dispatcher all consume.

```
record Route {
  segments: List<Segment>,
}

data Segment {
  Literal     { value: String },
  Placeholder { name: String, ty: TypeRef, modifier: Modifier },
}

data Modifier { One, Optional, OneOrMore, ZeroOrMore }
```

The parser is invoked once per `const path` declaration at compile time. Parse errors are first-class compiler diagnostics with stable error codes (`E0701` malformed route, `E0702` greedy modifier not in final segment, `E0703` unknown type in placeholder, etc. — full registry in [impl/diagnostics.md](impl/README.md)).

The parser is exposed as a library so the OpenAPI emitter, the editor inspector, and any tooling can reuse it without re-implementing the grammar.

## Method binding — per-method slots

Each HTTP verb is its own slot on the actor. The slot's name is the lowercase verb (`get`, `post`, `put`, `patch`, `delete`, `head`, `options`). Each slot is independently declared.

```
actor UsersApi {
  const path = "/api/users/{id: Int}"

  get(req: Request, id: Int) -> Response effect Db {
    user = Db::find_by_id(id)
    Response::ok_json(user)
  }

  delete(req: Request, id: Int) -> Response effect Db {
    Db::delete_by_id(id)
    Response::no_content()
  }
}
```

The previous single-slot `http(path, req) -> Response` shape (in `actors.md`) is replaced by per-method slots. The compiler aggregates which verbs each actor handles; verbs not declared produce automatic `405 Method Not Allowed`.

### Why per-method slots, not one slot with method-matching inside

- **Static analysis.** The compiler knows which methods each route handles. OpenAPI emission gets methods directly from slot declarations, not from a runtime `match req.method`.
- **Editor visibility.** The endpoint inspector lists `GET /api/users/{id}`, `DELETE /api/users/{id}` as separate entries — one slot, one entry.
- **Different signatures per verb.** `post` may take a body parameter; `get` doesn't. Per-method slots can have per-method signatures cleanly; a single-slot model forces all verbs through the same parameter list.
- **AI clarity.** "Add a POST handler" maps to "add a `post` slot," not "extend the `match` inside `http`." Generation is more local.

### Multi-method per slot

The rare case where two verbs share a body is expressible with a list of verbs in the slot signature:

```
get_or_head(req: Request, id: Int) -> Response { ... }
```

Pending: the exact form for this (a `methods: [Get, Head]` annotation on a single slot, or always require one slot per verb) is one of the [open sub-questions](#open-sub-questions).

## Placeholder destructuring into slot signatures

Every `{name}` in the route appears as a slot parameter with matching name and type. The compiler verifies the mapping at compile time:

```
const path = "/api/users/{id: Int}/projects/{slug}"

get(req: Request, id: Int, slug: String) -> Response { ... }
//                ^^^^^^^^  ^^^^^^^^^^^^
//                placeholder bindings, name-matched, type-checked
```

Rules:

- Every placeholder in the path must appear as a slot parameter with the matching name. Missing → compile error.
- Every slot parameter beyond `req: Request` must correspond to a placeholder. Extra → compile error.
- Types must match exactly. A placeholder declared `{id: Int}` and bound to a parameter `id: String` is a compile error.
- The order of slot parameters does not need to match the order of placeholders in the path — binding is by name.

Sample diagnostic:

> error[E0704]: route placeholder `{slug}` not bound in `get`
>   route declared at users_api.ck:3
>   slot declared at users_api.ck:7
>   add `slug: String` to the `get` slot's parameter list, or remove the placeholder from the route

## Static analysis

### Collision detection

Two actors whose routes can match the same path are a compile error. Examples:

| Actor A path | Actor B path | Status |
|---|---|---|
| `/api/users/{id}` | `/api/users/me` | **collision** — `me` matches both |
| `/api/users/{id: Int}` | `/api/users/me` | OK — `me` is not an `Int`, types disambiguate |
| `/api/files/**` | `/api/files/{id}` | **collision** — both match `/api/files/foo` |
| `/api/a/{x}` | `/api/{y}/b` | **collision** — both match `/api/a/b` |

Resolution today: **always a compile error**, naming both source locations. Explicit-precedence syntax (e.g., `const priority`) is intentionally deferred — silent precedence rules invite the wrong handler to fire and are hard to debug.

> error[E0710]: route `/api/users/{id}` overlaps with route `/api/users/me`
>   declared at users_api.ck:3
>   declared at me_handler.ck:3
>   both routes can match the request path `/api/users/me`
>   either constrain one (e.g., `{id: Int}` excludes `me`), or merge the handlers into one actor

### Dead route detection

A `const path` declared without any HTTP-method slot is a compile error — the route can never fire. (`E0712`.)

### Completeness

The compiler does **not** require all HTTP methods to be handled. Routes without a slot for a given verb produce automatic `405 Method Not Allowed` at runtime. App-level requirements (e.g., "this resource must support GET") are enforced by app-level conventions or lints, not by the language.

## OpenAPI emission

At compile time, the compiler aggregates every route across all HTTP-handling actors and emits an **OpenAPI 3.1** document as a build artifact at `target/openapi.yaml` (default; configurable via project config when packaging lands — see [project_future_directions](principles.md)).

The emitter consumes the same `Route` AST the runtime uses. There is no separate annotation file, no DSL on top, no `// @openapi(...)` comments. The spec is the source, mechanically projected.

What gets emitted per route:

- `path` — with OpenAPI-style `{name}` placeholders
- `method` — one entry per declared slot
- `parameters` — typed path parameters from the `Route` AST
- `responses` — derived from each slot's return type (`Response`, plus typed-error payloads from the slot's `or` surface)
- `summary` / `description` — from the slot's mandatory docstring (see [principles.md](principles.md))
- `tags` — derived from the actor's module path (`UsersApi` in module `api/users` tags as `api`)

Response body schemas come from the `Response` type's structural fields — `Response::ok_json(user)` carries `user: User` in the schema. The exact emission rules for response bodies, content negotiation, and security schemes are deferred to the standard-library design pass and tracked in [standard effect contracts](effects.md) (the `Http` effect contract).

## Runtime dispatch

The HTTP listener is itself an actor: `actor RuntimeHttp provides Http` (in the runtime). It owns the listening socket. Per the [actor-bounded resources](types.md#actor-bounded-resources) rule, the socket never leaves `RuntimeHttp` — handler actors return `Response` (data); `RuntimeHttp` writes it back over the connection.

Dispatch for one incoming request:

1. **Accept and parse.** The runtime reads the request line, headers, and body bytes off the socket. Produces a `Request` record.
2. **Route lookup.** A routing table — built at compile time, embedded in the binary — maps `(method, path-pattern)` to an `ActorId<_>` plus the slot name. Lookup is a prefix-trie walk; complexity is O(path-length).
3. **Placeholder extraction.** The matched `Route` AST is applied to the actual path; each placeholder's segment is parsed via `FromPathSegment::from_path_segment`. Failures produce `400 Bad Request` with the offending placeholder named in the response body.
4. **Slot invocation.** `RuntimeHttp` sends a message to the matching actor's method-slot. The message carries `Request` plus the parsed placeholder values.
5. **Response.** The slot returns a `Response`. `RuntimeHttp` serializes it (status, headers, body bytes) and writes back over the original socket.
6. **Meta emission.** Every step emits a `MetaEvent` per the [meta-substrate](meta-substrate.md) emission table — `HttpRequestReceived`, `RouteMatched`, `SlotInvoked`, `HttpRequestCompleted` — with timing and status fields.

The slot invocation crosses an actor boundary, so it uses whatever transport is configured (`Mailbox` in v1 — see [Inter-actor transport](actors.md#inter-actor-transport)). The handler actor never sees the socket; it sees a `Request` and returns a `Response`. This is what makes handler actors mobile across cluster nodes without sockets having to be portable.

## Error paths

| Condition | Status | Behavior |
|---|---|---|
| No route matches the request path | `404 Not Found` | Standard body; `MetaEvent::RouteNotFound` emitted |
| Route matches but no slot for the method | `405 Method Not Allowed` | `Allow` header lists supported verbs; `MetaEvent::MethodNotAllowed` emitted |
| Typed-placeholder `FromPathSegment::from_path_segment` raises | `400 Bad Request` | Body names the placeholder and the parse error; `MetaEvent::PathParseError` emitted |
| Slot raises an uncaught panic | `500 Internal Server Error` | The raised error value is logged + emitted as `MetaEvent::PanicRaised`; the response body is its `hint` by default (configurable). An accountable failure should be a *returned* error the slot handles — a 500 means a raise escaped (see [errors.md](errors.md)) |
| Slot returns a `Response` whose body type doesn't match the OpenAPI-emitted schema | (compile-time error, not runtime) | Caught at build time; `E0713` |

All five conditions are observable through the meta substrate so the AI verify-and-adapt loop can react to them without log scraping.

## Future protocols

WebSocket and gRPC are explicitly out of scope for this doc:

- **WebSocket** likely reuses the `Route` grammar for connection-establishment paths but adds a session-state model on top of `Request` / `Response`. Future `docs/websocket.md` will reference the parts of this doc it reuses.
- **gRPC** uses service-and-method dispatch (`service.method`), not URL paths. It does not share the route grammar. Future `docs/grpc.md` will describe its own dispatch model.

The shared concept across all three is "external protocol dispatches to actor"; the path-based dispatch in this doc is one instance of that pattern.

## What's not in this document

Deferred to later passes:

- **Full `Http` effect / `Request` / `Response` contracts.** Operation surface, body parsing, content-type negotiation, header conventions, status-code helpers. Part of standard-library design — [standard effect contracts](effects.md).
- **Middleware / interceptors.** Cross-cutting concerns (auth, logging, rate-limiting). The actor + effect model can express them, but the conventional shape needs a design pass.
- **Streaming responses.** Chunked transfer, Server-Sent Events, long-polling. Requires the async-iterator design ([async-as-effect design](stdlib/effect_async.md)) to land first.
- **CORS, security schemes, OpenAPI security blocks.** Part of the `Http` effect design.
- **The exact OpenAPI emission rules for response bodies.** Mentioned above; tracked with item 7.
- **Multi-route per actor (a `routes { ... }` block).** Currently one `const path` per actor; multi-route per actor is one of the open sub-questions.

## Open sub-questions

These are real design calls that need resolving before the framework is fully locked. Tracked in [open questions](open-questions.md) once this doc supersedes it.

- **Multi-route per actor.** Today: one `const path` per actor; multiple related routes (e.g., `/api/users` and `/api/users/{id}`) split into multiple actors. Alternative: a `routes { ... }` block declaring multiple paths, each with its own method slots. The first keeps the slot model simple; the second avoids actor proliferation for single logical resources.
- **Multi-method per slot.** Whether `get_or_head(req, id)` style is permitted, and if so its exact form (method-list annotation vs always one-slot-per-verb).
- **Collision-resolution escape hatch.** Today: collisions are always compile errors. Whether to add explicit-precedence syntax (`const priority`) for the rare case where overlap is intentional, or hold the line.
- **Project-config-file integration.** The OpenAPI output path (`target/openapi.yaml`) is hard-coded; making it configurable requires the project-packaging design ([project_future_directions](principles.md)) to land.

## Cross-references that change when this doc lands

- `actors.md`'s "HTTP actors and auto-routing" section collapses to a stub pointing here.
- `editor.md`'s endpoint-inspector and HTML-renderer sections reference the `Route` AST defined here.
- `meta-substrate.md`'s HTTP-related event variants reference the dispatch steps documented here.
- [open questions](open-questions.md) item 8 collapses entirely.
