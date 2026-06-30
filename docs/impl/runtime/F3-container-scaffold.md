# F3 — Container scaffold

| | |
|---|---|
| **Phase** | Foundation — execution |
| **Order** | 3 |
| **Status** | ✅ landed |
| **Depends on** | [F2 — Cranelift backend](../lowering/F2-cranelift-backend.md) (produces the binary this slice runs) |
| **Front-end prerequisite** | — (driver / orchestration layer) |
| **Landed-mechanics doc** | [`02-container-orchestration.md`](02-container-orchestration.md) |

The third foundation slice and the first execution slice: stand up the long-lived `ck` container, bind-mount a work directory, and ship binaries from F2 into it via the mount. Part of the [runtime slice cascade](README.md).

## Goal

1. **The named container.** First `ck` invocation in a session checks for a running container named `ckc`. If absent, `ck` starts one: `docker run -d --name ck --rm -v <host-work>:/work alpine:<pinned> sleep infinity`. If present, reuse it. Subsequent `ck` invocations attach to the same container. `ckc stop` (or normal session exit handling) tears it down.
2. **The `--container <name>` flag.** Override the default name when multiple isolated containers are wanted (parallel test runs, hostile-binary inspection, deliberate experiment isolation). User directive 2026-05-28: *"if we just run `ck` we get a container named `ckc`. We will extend the flags with a container name if we need multiple containers."*
3. **The bind-mount.** `<host-work>` is a per-session host temp dir (`$XDG_RUNTIME_DIR/ck/<session-id>/` or `/tmp/ck-<session-id>/` fallback). It maps to `/work` inside the container. The compiler drops binaries here; the meta-stream file (F4) lives here; the host reads everything through this single mount.
4. **`ckc run <file>.ck`.** Lowers via F1+F2, drops the binary into the bind-mount at `/work/<binary-name>`, executes it via `docker exec ckc /work/<binary-name>`, streams stdout/stderr back to the host terminal. Exit code propagates.
5. **Container lifecycle hygiene.** `--rm` so the container vanishes when stopped. The bind-mount dir is cleaned up at host session exit (best-effort; tests must not depend on host cleanup).

## Gating fixture

`hello_container.cktest` — a `fn main() -> Unit { print("hello from the container") }` (using a stub `print` provided by the F4 floor library, or just an `exit(0)` if `print` isn't yet wired) compiles via F1+F2, runs in the `ckc` container, host sees the output and a zero exit code. The fixture also asserts:

- The `ck` container is running before the test starts (or starts during it).
- The binary appears in `/work/` (the bind-mount visible from host).
- A second invocation reuses the same container (no second `docker run`).

A second fixture, `named_container.cktest`, exercises `ckc --container experiment run main.ck` — the container `experiment` is used instead of `ckc`. After the test, both containers continue running independently.

Goldens under `tests/execution/`.

## Scope

- **In:** `ckc` driver gains container management: detect-or-start the named container, bind-mount setup, `--container` flag, binary delivery via mount, `docker exec` invocation, stdout/stderr streaming, exit code propagation. Two gating fixtures.
- **Out:** anything to do with meta-stream emission — F4 owns the `/work/meta.stream` file shape; F3 only owns the mount that file will live in.
- **Out:** floor library content beyond F2's stub — supervisor, arenas, mailbox, real `emit_meta_event` all land in F4 (wire) or R1 (substrate).
- **Out:** non-Alpine images — user directive: *"Start with Alpine, go lower later."* `scratch` + static-only binary is a follow-up after the floor library's static-link story is settled.
- **Out:** cross-architecture (qemu-emulated) containers — host-native arch only at F3.

## Blocked on

- **Docker available on the host.** The driver assumes `docker` on `$PATH`. Podman or other OCI runtimes are a follow-up; document as a hard requirement at F3.
- Nothing else on the design — container orchestration is well-understood mechanics.

## Locked stance

- **One container per `ck` session** (user lock, 2026-05-28). Default name `ck`; `--container <name>` overrides. No per-test spin-up.
- **Alpine** as the F3 image (user lock, 2026-05-28). Ratchet to smaller images (Distroless, scratch) once the floor library's link profile is stable.
- **Bind mount** as the binary delivery + meta-stream transport (user lock, 2026-05-28). No `docker cp`, no volumes, no piping over stdin. The mount is the channel.
- **The container is dumb.** No CkLang-aware tooling inside. Alpine + the binary is enough. All interpretation happens host-side.

## Resolved at landing

- **Container image pin.** `alpine:3.21` — a concrete, stable tag (resolved the
  "which Alpine tag" open question). A digest pin is a deferred nice-to-have; the
  tag is the canonical constant `ck_driver::container::ALPINE_IMAGE`.
- **Static linking forced by Alpine.** The F2 link was a *dynamically*-linked
  glibc binary, which cannot start on musl Alpine (no glibc dynamic loader). The
  fix was to statically link (`cc -static`), so the binary has no loader to find
  and runs unchanged on Alpine and host-side. Recorded in
  [`02-container-orchestration.md`](02-container-orchestration.md#the-static-link-decision).
- **Per-container work dir.** Docker fixes a container's mounts at creation, so
  all `ckc run` invocations against one container share a single host work dir
  keyed by the container name (`<temp>/ck-work/<name>`); a second run reuses both
  the dir and the container.

## Still open

- **Bind-mount cleanup on crash.** If `ck` dies hard, the mount dir leaks. A
  startup scan + GC pass? Or accept the leak and let `/tmp` cleanup handle it?
  Skip until it bites. (`ckc stop` cleans the container; the host dir is
  best-effort.)
- **`docker` permission model.** Rootless docker on the user's host?
  `sudo`-required socket? Documented as a hard requirement; revisit if it
  surprises a user.
