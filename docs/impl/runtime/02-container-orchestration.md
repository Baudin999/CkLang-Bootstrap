# 02 — Container orchestration: landed mechanics

What the **`ck` container scaffold** actually is in the Rust bootstrap, updated as
each execution slice lands. The design rationale lives in [README.md](README.md)
and [F3-container-scaffold.md](F3-container-scaffold.md); this file records the
shipped shape. The sibling [01-cranelift-emit.md](../lowering/01-cranelift-emit.md)
records the binary this slice runs.

## F3 — container scaffold (landed)

F3 takes the statically-linked binary the compile path produces and runs it inside
a long-lived Alpine container the `ckc` driver orchestrates over the `docker` CLI.
The chain `ckc run <file>.ck` is one coupled vertical — *source becomes an
observed exit code* — split across three driver modules by the 2026-05-28
"running belongs to running" directive:

| Module (`crates/ck_driver/src/`) | Responsibility |
|---|---|
| `compile.rs` | source → object bytes for `main` (drives the front-end + F1/F2; *calls* `ck_types`, does not modify it) |
| `link.rs` | object → statically-linked native binary, dropped into the bind-mount |
| `container.rs` | detect-or-start the Alpine container, `docker exec` the binary, propagate the exit code |
| `run.rs` | ties the three together: `run_file(path, container_name) -> RunOutcome` |

`docker` on `$PATH` is a **hard requirement** — there is no fallback runtime at
F3. A missing `docker` is the fatal `ContainerError::DockerNotFound`.

## The container lifecycle

`ckc run` calls `container::ensure(name, work_dir)`:

1. **Detect.** `docker ps --filter name=^<name>$ --format {{.Names}}` — the
   `^…$` anchors the otherwise-substring name filter to an exact match. A match
   means the container is up: reuse it (`Attach::Reused`).
2. **Start.** Otherwise `docker run -d --name <name> --rm -v <work>:/work
   alpine:3.21 sleep infinity`. Detached, `--rm` (it vanishes when stopped), and
   `sleep infinity` so it stays alive across many `docker exec`s in one session
   (`Attach::Started`).

`ckc stop` (`container::stop`) tears it down with `docker rm -f <name>`. The
container is **dumb**: stock Alpine, no CkLang tooling inside, no package installs
— all interpretation is host-side (2026-05-28 lock).

The default container name is `ckc`. There is **one container per session** by
default; the `--container <name>` flag overrides it.

## The bind-mount layout

A single bind-mount is the only channel between host and container (no `docker
cp`, no volumes, no stdin piping — 2026-05-28 lock):

```
<host>  $TMPDIR/ck-work/<container-name>/        ⇄  /work   <container>
            main          (the linked binary)            /work/main
            main.o        (the intermediate object)
            meta.stream   (F4 — not yet emitted)
```

The host work dir is keyed by **container name**, not by invocation. Docker fixes
a container's mounts at creation time, so every `ckc run` against the same
container must reuse the same host directory — otherwise a second run's
freshly-linked binary would sit in a directory the running container never
mounted. `run::work_dir_for(name)` is the single source of that path.

The compiler links the binary straight into this directory
(`link::link_executable_at`), so it appears at `/work/<stem>` inside the container
with no copy step. `ckc run main.ck` ⇒ `/work/main`; the exit code of
`docker exec <name> /work/main` is propagated out as `ck`'s own exit status (low
8 bits, per OS convention).

## The `--container` flag

`ckc --container <name> run main.ck` runs in container `<name>` instead of `ckc`.
The flag is parsed as a leading global option, before the subcommand. It exists
for isolation: parallel runs, hostile-binary inspection, deliberate experiment
separation (user directive 2026-05-28: *"if we just run `ck` we get a container
named `ckc`. We will extend the flags with a container name if we need multiple
containers."*). Each named container has its own work dir, so two differently
-named runs are fully independent.

## The static-link decision

F2's linker produced a **dynamically-linked glibc** binary
(`cc obj floor -o bin -lm`). The container image is **Alpine**, which uses **musl
libc** and ships **no glibc dynamic loader** — so a dynamic glibc binary cannot
start there: `docker exec` fails with a loader/"not found" error. The image is
locked to Alpine (the container is meant to ratchet *smaller* — Distroless,
`scratch` — not toward a glibc base to dodge this).

The fix is to **statically link**: `link.rs` adds `-static` to the `cc`
invocation. A static glibc binary carries its libc in the executable and has no
loader to find, so it runs unchanged on musl Alpine — and host-side too, so F2's
host fixtures keep a single link path. This was verified by actually running the
binary via `docker exec` and observing the exit code, not assumed:
`fn main() -> Int { 7 + 35 }` exits **42** out of the container.

The image tag is pinned to **`alpine:3.21`** (the constant
`ck_driver::container::ALPINE_IMAGE`) — a concrete stable tag. A digest pin is a
deferred nice-to-have.

## What F3 does *not* own

F3 owns the mount and the execution orchestration. It does **not** own
meta-stream emission: the `/work/meta.stream` file's shape and the floor's
`emit_meta_event` primitive are [F4](F4-meta-stream-wire.md)'s job. F3 only stands
up the mount that file will later live in.

## Parallel-safe test strategy

The gating fixtures (`crates/ck_driver/tests/execution.rs`) drive Docker for real
(they are **not** `#[ignore]`d — Docker is a hard F3 requirement). cargo runs
tests concurrently, so the suite must not contend on one shared container:

- **Unique names.** Each test derives a process-unique container name
  (`<prefix>-<pid>-<seq>`) and never touches the product default `ckc`. Two tests
  can run Docker simultaneously without colliding.
- **Guaranteed teardown.** A `Drop` guard runs `docker rm -f <name>` (and removes
  the host work dir) for every container the test created — firing even when an
  assert panics, so a failing test leaks nothing.
- **Real assertions.** `hello_container` asserts the propagated exit code is 0,
  the container is running, the binary is visible in `/work` through the host side
  of the mount, and a second `ckc run` reuses the same container (identical
  `docker ps` id — no second `docker run`). `named_container` asserts two
  differently-named runs are independent (both up, distinct ids).
