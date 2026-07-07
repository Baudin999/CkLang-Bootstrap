# `effect Net` — network access

**Status: Sketched.** Operation contracts are pending the standard-library design pass (see [../effects.md](../effects.md#standard-effect-set) and [open questions](../open-questions.md)). What's locked is the role and the rough TCP-shaped operation surface.

## Role

`Net` is the capability for network access. A function that opens sockets, sends, or receives over the network must declare `effect Net`. `Net` is distinct from `File` and from the `http` slot — see below.

## Operation surface (sketched)

Per [../effects.md](../effects.md#standard-effect-set):

```
effect Net {
  fn connect(host: String, port: u16) -> Socket or NetErr
  fn recv(s: Socket)                  -> Bytes  or NetErr
  fn send(s: Socket, b: Bytes)        -> Unit   or NetErr
  fn close(s: Socket)                 -> Unit
  // … full set pending
}
```

This is a TCP-shaped surface. The full sketch will likely include:

- DNS resolution (`resolve`),
- listening sockets (`listen`, `accept`),
- UDP / datagram operations,
- TLS handshake / wrap,
- socket options (timeouts, no-delay, reuse).

The exact shape lands in the stdlib design pass.

## `NetErr` (sketched)

The error payload type. Expected variants include `ConnectionRefused`, `ConnectionReset`, `Timeout`, `Unreachable`, `DnsFailed`, `TlsError`. Exact set pending.

## `Net` vs the `http` slot

`Net` is the **transport-layer** capability — TCP/UDP/TLS, raw sockets, byte-level I/O.

The `http` **slot** on actors (see [../actors.md](../actors.md) and [../http-routing.md](../http-routing.md)) is a **higher-level** receiver: any actor with an `http` slot and a `const path` becomes an HTTP endpoint, with routes parsed from the path pattern and request dispatch handled by the runtime. The HTTP layer is built on `Net` internally, but actor authors writing HTTP endpoints declare the `http` slot, not `effect Net`.

A function that *manually* speaks HTTP over a raw socket (e.g., an HTTP client to a third-party API) does declare `effect Net` — and likely uses a stdlib HTTP-client API layered on top of `Net`. The HTTP-client shape is pending design.

## Path-pattern matching is a library

The `{id}`-style placeholders inside `http`-slot paths are a `Path::matches` library convention, not language-level syntax. They live in the stdlib's path-pattern module (sketch — see [../actors.md](../actors.md) reference). This module is part of the stdlib design pass.

## What is locked

- **Existence.** `Net` is in the standard effect set ([../effects.md](../effects.md#standard-effect-set)).
- **Role.** Network transport; distinct from the HTTP-routing slot.
- **Operation *names*.** `connect`, `recv`, `send`, `close` — minimum surface.
- **Resource discipline.** Sockets are actor-bounded resources. Handles never cross actor boundaries; bytes do. See [../types.md](../types.md#actor-bounded-resources).

## What is pending design

- **Full operation set.** Listening, accepting, UDP, TLS, DNS, options.
- **Streaming vs request-response shape.** The sketch is request-response (one `recv` per send); streaming and back-pressure semantics need design.
- **`NetErr` variant set.**
- **Async interaction.** Almost certainly carries `effect Async` (see [effect_async.md](effect_async.md)) — `recv` blocks for input. The exact integration is pending.
- **HTTP client API.** A higher-level layer on top of `Net` — body parsing, header types, response envelopes.
- **`Socket` shape.** Whether `Socket` is a record, an opaque handle, or an actor-bounded resource with attached state.

## Production provider

`mod TcpNet provides Net` (or similar) is the expected production provider. An effect may have several implementations in the build; a function row naming the `Net` interface resolves to the sole one, or to the provider the environment's config selects when several exist (see [../effects.md](../effects.md#resolving-an-effect-to-a-provider)).

## See also

- [../effects.md](../effects.md) — effect mechanics, standard effect set.
- [../actors.md](../actors.md) — the `http` slot, which builds on `Net`.
- [../http-routing.md](../http-routing.md) — language-level HTTP routing.
- [../types.md#actor-bounded-resources](../types.md#actor-bounded-resources) — socket lifetime discipline.
- [type_strings.md#bytes](type_strings.md#bytes) — `Bytes` value type.
