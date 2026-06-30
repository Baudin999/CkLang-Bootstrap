# Configuration

**Status: Locked surface** for the layered model and the `.env` runtime-values
layer (added 2026-05-26). The reserved-key set is closed; how a *provider*
receives an injected value (the DSN/credential case) is the one piece still
**Pending** — see [What is pending design](#what-is-pending-design).

A CkLang program is configured in **three layers**, each answering a different
question and each with its own home. They never overlap: a value never selects
an implementation, and a binding never carries a value.

| Layer | Question it answers | Where it lives | Shape |
|---|---|---|---|
| **Effect surface** | *what capability is this?* | the `effect Foo { ... }` declaration | typed contract, no tuning values ([effects.md](effects.md)) |
| **Resolution** | *which implementation runs?* | `config.{env}.ck` | typed, structural — `Effect <- Provider` ([effects.md](effects.md#resolving-an-effect-to-a-provider)) |
| **Values** | *how is it tuned, and with what secrets?* | the `.env` layer (this doc) | flat `KEY=VALUE` strings |

The split is the point. `config.{env}.ck` is the language deciding *structure*
— it is type-checked CkLang, and the only thing it expresses is "in this
environment, this interface resolves to this provider." It is **not** a
grab-bag for runtime knobs. Tuning values (`LOG_LEVEL`), credentials, and
connection strings live in the **`.env` layer** instead, because those are
operational data the deployment owns, not structural decisions the program
makes.

This doc specifies the values layer. The resolution layer is documented in full
under [effects.md](effects.md#resolving-an-effect-to-a-provider); this doc only
draws the boundary with it.

## The `.env` values layer

### Role

The `.env` layer holds an environment's **runtime values**: tuning knobs and
secrets. It is the home for the things every other doc deferred as "a runtime
value, not a source decision" — the `Log` minimum level
([stdlib/effect_log.md](stdlib/effect_log.md#filtering-via-log_level)), the
inter-actor transport (`CK_TRANSPORT`, [actors.md](actors.md#inter-actor-transport)),
and a `Sql` provider's connection string
([stdlib/effect_sql.md](stdlib/effect_sql.md#what-is-pending-design)).

### Why flat `KEY=VALUE`, not typed CkLang

Everything else in CkLang is typed and structural. The values layer
deliberately is not, and the reason is **interoperability with the deployment
world**. Docker `--env-file`, Kubernetes `ConfigMap`/`Secret`, systemd
`EnvironmentFile=`, and every CI secret store speak exactly one format: flat
`KEY=VALUE` pairs surfaced as OS environment variables. A bespoke typed CkLang
config format could not consume a Kubernetes secret.

So the boundary with the deployment world is flat strings — and CkLang owns
that at the boundary and validates inward, the same move
[`SqlValue`](stdlib/effect_sql.md#value-types) makes for the dynamically-typed
database wire and [`Proc::env`](stdlib/effect_proc.md#env-return-shape) makes
for raw environment reads. The file is dumb on purpose; the *typing* happens
when a value is read (see [Typed reads](#typed-reads-fail-fast-at-startup)).

### Files and naming

```
.env            # shared base, lowest precedence among files; committed
.env.dev        # per-environment overrides
.env.prod
.env.test
.env.example    # the committed schema/template — keys, no secret values
```

`.env.{env}` mirrors the `config.{env}.ck` environment dimension, so the two
layers for one environment sit side by side (`config.prod.ck` next to
`.env.prod`). The active environment is selected the usual way (the `ck` CLI's
environment flag; `CK_ENV` names it — see [Reserved keys](#reserved-keys)).

**Secrets are not committed.** Real `.env.{env}` files holding credentials are
git-ignored by convention; `.env.example` is the committed artifact that
documents which keys exist and their expected shape, with placeholder values.
This is the one file an AI or a new contributor reads to learn the program's
runtime inputs.

### Format

```
# A comment. Blank lines are ignored.
LOG_LEVEL=warn
CK_TRANSPORT=mailbox
DATABASE_URL=postgres://localhost:5432/app
GREETING_PREFIX=Hi,            # trailing whitespace is trimmed unless quoted
QUOTED="  value with spaces  " # quotes preserve surrounding whitespace
```

- One `KEY=VALUE` per line. `KEY` is `SCREAMING_SNAKE_CASE`.
- `#` begins a comment to end of line.
- Values are raw strings. Quoting is optional and only needed to preserve
  leading/trailing whitespace.
- **No nesting, no interpolation, no multi-line values** in v1. The format
  stays a flat string map so it round-trips through every deployment tool
  without surprises. Structured configuration is the resolution layer's job,
  expressed in CkLang, not here.

### Precedence

All sources merge at startup into one **runtime environment table** — a flat
`String -> String` map. When a key appears in more than one source, the highest
wins:

```
OS environment variable   >   .env.{env}   >   .env
```

This **generalizes the existing `CK_TRANSPORT` rule** — "a project config file
may declare a default; the environment variable wins so deployment pipelines
can override per-environment without source changes"
([actors.md](actors.md#inter-actor-transport)). `CK_TRANSPORT` is now simply
one reserved key in this layer, and that override rule is the layer's rule for
every key: a deployment pipeline exports an OS env var to override any file
entry without touching the repo.

### Typed reads, fail-fast at startup

Values are strings in the table; they are **typed at the point of use**. A read
declares the expected type and whether the key is required. The runtime parses
and validates **once, at startup** — never lazily mid-run:

- A **missing required** key aborts startup.
- A value that **does not parse** to its declared type aborts startup.

The diagnostic names the key, the file it came from (or "OS environment"), and
the expected type. This is the same fail-fast philosophy as `Panic::raise`'s
mandatory non-empty hint and effect-name uniqueness: a configuration error is
structural and surfaces before the program does any work, not as a surprise on
the code path that happens to read the key.

```
error[E0601]: required runtime value `DATABASE_URL` is not set
  expected by provider `PgClient` (src/Providers/PgClient.ck:14)
  searched: OS environment, .env.prod, .env
  add it to .env.prod, or export DATABASE_URL in the environment.

error[E0602]: runtime value `LOG_LEVEL` = "loud" is not a valid LogLevel
  .env.dev:3
  expected one of: trace, debug, info, warn, error, fatal, off
```

## The two consumers

The merged environment table has exactly two kinds of reader.

### Reserved keys

The first reader is **the runtime**, which reads a small, **closed** set of keys it knows about and applies
them to built-in behavior with **zero user code**. Reserved keys are
`CK_`-prefixed, except where an established ops convention already owns the name
(`LOG_LEVEL`).

| Reserved key | Type | Effect |
|---|---|---|
| `CK_ENV` | env name (`dev`/`prod`/`test`/…) | selects which `.env.{env}` and `config.{env}.ck` are active |
| `CK_TRANSPORT` | transport name | inter-actor transport ([actors.md](actors.md#inter-actor-transport)) |
| `LOG_LEVEL` | `LogLevel` or `off` | the global minimum log level ([stdlib/effect_log.md](stdlib/effect_log.md#filtering-via-log_level)) |

The set is closed the way [`MetaEvent`](meta-substrate.md) variants are closed:
new reserved keys are language-level additions, not user extensions. An
unrecognized `CK_`-prefixed key is a startup error (it reads like a typo of a
reserved key); any non-`CK_` key the runtime does not reserve is simply a
user-defined value, read by the second consumer.

### User-defined keys

The second reader is **application code**, which reads its own keys through the **existing**
[`Proc::env`](stdlib/effect_proc.md#env-return-shape) operation. The `.env`
layer's whole job, for user-defined keys, is to *seed the environment that
`Proc::env` reads*. There is no new effect: environment access is already
`Proc`'s capability, and reusing it keeps the rule uniform.

```
fn greeting() -> String effect Proc {
  match Proc::env("GREETING_PREFIX") {
    p: String       -> p
    EmptyString     -> "Hello,"
    NotSet          -> "Hello,"
  }
}
```

### Why this split is a security boundary, not just tidiness

Routing user-key reads through `Proc` means **reading the environment is a
tracked, budget-gated capability**. This is the same supply-chain rationale that
makes [effect names project-globally unique](effects.md#name-uniqueness) and
gives composed effects a [`permits` budget](effects.md#the-capability-budget):

- A **leaf provider** (`mod StdoutLog provides Log`) has the leaf-only budget —
  the always-permitted set (`Alloc`, `Meta`, `Panic`) and nothing else. It
  **cannot** call `Proc::env`. A logging provider you pull from a registry
  therefore cannot read your secrets.
- A **composed provider** is bounded by its effect's budget. `Sql`
  [permits `File, Net, Async, Rand, Log`](stdlib/effect_sql.md#the-capability-budget-permits)
  — **not** `Proc`. So a third-party `Sql` provider cannot read `DATABASE_URL`
  (or anything else in the environment) on its own either.

That is the correct security posture, and it has a direct consequence for how
values reach providers (next section).

## How values reach a provider

A provider that cannot call `Proc::env` cannot read its own tuning values or
secrets. Two distinct paths resolve this, and the distinction is why `Log`
filtering is settled today while `Sql` credentials are not:

- **Reserved keys are applied by the runtime, globally.** `LOG_LEVEL` is not
  read by the `FileLog` provider — the *runtime* reads it and enforces the
  threshold around every `Log` call site (the same way it mode-gates `Meta`
  emission; see [stdlib/effect_log.md](stdlib/effect_log.md#filtering-via-log_level)).
  No provider needs `Proc`, so this works against the contract that exists
  today.

- **User secrets reach a provider by startup injection.** A `PgClient` provider
  needs `DATABASE_URL`, which it cannot read itself. The runtime must resolve
  declared values from the environment table and **inject** them — most likely
  into the provider's `spawn(...)` arguments. The *mechanism* for declaring
  which keys a provider consumes and binding them to `spawn` args is **Pending**
  (see below). It is the same gap [effect_sql.md flagged as "Connection
  configuration"](stdlib/effect_sql.md#what-is-pending-design); this doc fixes
  *where the value lives* (`.env`) and *why the provider cannot self-read it*
  (the budget), leaving only the wiring.

## Boundary with `config.{env}.ck`

The two per-environment files never trade jobs:

```
// config.prod.ck — RESOLUTION (typed CkLang, structural)
config {
  Log <- FileLog          // which implementation
  Sql <- PgClient
}
```
```
# .env.prod — VALUES (flat strings, operational)
LOG_LEVEL=warn            # how FileLog is tuned
DATABASE_URL=postgres://db.internal:5432/app   # PgClient's secret
```

Crossing them is an error in each direction:

- A tuning value or secret in `config.{env}.ck` — `config { LOG_LEVEL <- Warn }`
  — is rejected: the `<-` binding form names a provider for an interface, and
  `Warn` is not a provider.
- A resolution binding in `.env` — `LOG=FileLog` — is meaningless: `.env` keys
  are flat values the runtime or `Proc::env` reads, never provider selections.

One test for which file a thing belongs in: **if changing it swaps an
implementation, it is resolution (`config.{env}.ck`); if it tunes or supplies
data to the implementation already chosen, it is a value (`.env`).**

## What is locked

- **The three-layer model.** Effect surface (capability), `config.{env}.ck`
  (resolution), `.env` (values) — disjoint, each with one home.
- **The `.env` layer is flat `KEY=VALUE`**, justified by deployment-tool
  interop, not a typed CkLang format.
- **File naming** (`.env`, `.env.{env}`, `.env.example`) and the
  secrets-not-committed convention.
- **Precedence**: OS env var > `.env.{env}` > `.env`, generalizing the
  `CK_TRANSPORT` override rule.
- **Typed, fail-fast-at-startup reads.** Missing-required or unparseable values
  abort startup with a diagnostic; never a mid-run surprise.
- **Two consumers**: a closed reserved-key set read by the runtime, and
  user-defined keys read via `effect Proc` — making environment reads a
  budget-gated capability.
- **Reserved-key security property**: leaf and composed providers cannot read
  the environment unless their budget includes `Proc`.

## What is pending design

- **Provider value injection.** How a provider declares which keys it consumes
  and how the runtime binds them to `spawn` arguments — the `DATABASE_URL`
  case. Same gap as [effect_sql.md's "Connection configuration"](stdlib/effect_sql.md#what-is-pending-design).
- **Configuration error-code range.** `E0601`/`E0602` above are illustrative;
  the full set is assigned when the loader is implemented.
- **`CK_ENV` and the CLI.** How the environment is selected on the command line
  (a `ckc run --env prod` flag vs. `CK_ENV=prod`) is part of the CLI design.
- **Value typing surface.** The exact form of a "typed read" (a declared schema
  vs. per-call parse) is pending; only the fail-fast-at-startup *behavior* is
  locked.

## See also

- [effects.md#resolving-an-effect-to-a-provider](effects.md#resolving-an-effect-to-a-provider) — the resolution layer (`config.{env}.ck`).
- [stdlib/effect_log.md#filtering-via-log_level](stdlib/effect_log.md#filtering-via-log_level) — the first reserved-key consumer.
- [stdlib/effect_proc.md](stdlib/effect_proc.md#env-return-shape) — `Proc::env`, the user-key reader.
- [actors.md#inter-actor-transport](actors.md#inter-actor-transport) — `CK_TRANSPORT`, the precedent this layer generalizes.
- [stdlib/effect_sql.md#what-is-pending-design](stdlib/effect_sql.md#what-is-pending-design) — the DSN injection gap this layer localizes.
