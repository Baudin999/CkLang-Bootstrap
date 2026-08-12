# Modules

Modules are the unit of code organization in CkLang. Every source file is a module; the file's path under the project root determines the module's qualified name.

## File = module, header line is mandatory

Every CkLang source file starts with a `mod Name` header line. The name must match the filename (without the extension):

```
// File: src/Parser.ck
mod Parser

fn split<T>(...) -> ... { ... }
```

Filename mismatch is a compile error.

## Directory structure forms the module path

```
src/
  Main.ck                  → mod Main
  Parser.ckh + Parser.ck   → mod Parser
  Net/
    Tcp.ckh   + Tcp.ck     → mod Net::Tcp
    Udp.ckh   + Udp.ck     → mod Net::Udp
  Providers/
    PosixFile.ck           → mod Providers::PosixFile
    StdoutLog.ck           → mod Providers::StdoutLog
```

References across modules use `::` paths — the same operator that already means "into a type or module":

```
Parser::split::<Int>("1,2,3", ',')
Net::Tcp::connect(host, port)
```

## Two files per regular module: header and impl

Every regular module has two files:

- **`Name.ckh`** — the **header**: the public API. Module-level prose, signatures, type declarations, docstrings. No function bodies.
- **`Name.ck`** — the **implementation**: function bodies, private declarations, helpers.

Both files start with the same `mod Name` header line. ("Header file" refers to the `.ckh` artifact; "header line" refers to the `mod Name` first line that both files share.)

### The module prose block: `"""..."""`

Every header begins (after `mod Name`) with a mandatory **module prose block** — plain text between triple double-quotes — describing the module from a human-and-AI-readable angle:

```
mod Parser

"""
The Parser module turns configuration text into a structured list of values.

Use it when callers have raw input strings and need typed data out. The parser
is deliberately forgiving — it accepts both `,` and `;` as separators and trims
whitespace between tokens — because the typical caller is reading hand-written
config files.

Errors here are always recoverable. Callers should match on ParseErr variants
or wrap them in a domain-specific error.
"""
```

The prose block exists for what types cannot say:

- When to use this module (vs. an alternative)
- Design tradeoffs and intentional limitations
- Cross-module assumptions
- Conventions the caller is expected to follow

The prose block must be non-empty. The compiler does not parse its contents beyond requiring presence — it is for human and AI readers, not the type system.

This is complementary to the per-item C# `///` docstrings (see below): per-item docstrings explain *each declaration*; the prose block explains *the module as a whole*. Both are mandatory on the header.

### What goes where

| Item | Header file | Impl file |
|---|---|---|
| Module prose `"""..."""` block | **yes (mandatory)** | no |
| Function signature | yes | no — already in header |
| Function body | no | yes |
| `data` declaration | yes (full) | no — used by name |
| `record` declaration | yes (full) | no — used by name |
| `trait` declaration | yes (full) | no — used by name |
| `const` declaration | yes (full, with value) | no — used by name |
| Private `fn` body | no | yes |
| Private `data` / `record` / `const` | no | yes (full) |
| Trait impl (`impl T on X { ... }`) | no | yes |

### Visibility is structural

- Anything declared in the header is **public** to callers across the project.
- Anything declared only in the impl is **private** to the module.

There is no `pub` keyword. Location is the marker.

### Compiler enforcement

1. Every signature in the header must have a matching body in the impl.
2. The impl cannot declare a function whose signature isn't in the header — if it's in the impl alone, it's automatically private.
3. **Header declarations may only reference other header declarations** (or primitive / stdlib types). A public function whose signature uses a private type is a compile error — private types can't leak through the public surface accidentally.
4. Header and impl must share the same `mod Name` header line. Mismatch is a compile error.
5. A header without an impl, or an impl without a header, is a compile error.
6. The `"""..."""` module prose block is mandatory in every header and may not be empty.

### Example

```
// File: src/Parser.ckh
mod Parser

"""
The Parser module turns configuration text into a list of typed values.

Use it when callers have raw input strings and need to extract structured
data. The parser accepts both `,` and `;` as separators and is whitespace-
forgiving on token boundaries.

Errors are recoverable: callers should match on ParseErr variants or wrap
them in a domain-specific error.
"""

/// <summary>The possible error variants raised by parsing.</summary>
data ParseErr composes Error {
  Empty,
  BadSeparator,
  TrailingGarbage(String),   // the leftover text — caller-actionable, so a payload
}

/// <summary>The default separator used when none is supplied.</summary>
const default_separator: Char = ','

/// <summary>Splits the input string by separator into a list of parsed values.</summary>
/// <param name="input">The text to split.</param>
/// <param name="sep">The separator character.</param>
/// <returns>The parsed values.</returns>
/// <raises name="ParseErr::Empty">When input is empty.</raises>
/// <raises name="ParseErr::BadSeparator">When the separator is malformed.</raises>
fn split<T>(input: String, sep: Char) -> List<T> or ParseErr

/// <summary>Joins a list of parts into a single string.</summary>
/// <param name="parts">The parts to join.</param>
/// <returns>The concatenated string.</returns>
fn join<T>(parts: List<T>) -> String
```

```
// File: src/Parser.ck
mod Parser

fn split<T>(input: String, sep: Char) -> List<T> or ParseErr {
  // ParseErr is in scope from the header
  tokens = tokenize(input, sep)
  tokens.map(parse_one::<T>)
}

fn join<T>(parts: List<T>) -> String {
  parts.map((p: T) => p.show()).collect("")
}

// not in header → private
fn tokenize(s: String, sep: Char) -> List<String> { ... }
fn parse_one<T>(tok: String) -> T or ParseErr { ... }

data InternalState { ... }   // also private
```

A reader of the impl file alone can't tell at a glance whether `fn split` is public (signature in header) or a private helper. That distinction lives in the header. IDE tooling, code review, and AI navigation all start with the header — that's the API; the impl is the bodies.

## Docstrings on public items

Every **public item** — a declaration forming part of any module's, effect's, trait's, or actor's API surface — carries a mandatory docstring. The format is C#-style XML tags, lifted into CkLang with one native extension (`<raises>`):

```
/// <summary>Splits the input string by separator into a list of parsed values.</summary>
/// <param name="input">The string to split.</param>
/// <param name="sep">The separator character.</param>
/// <returns>The parsed values.</returns>
/// <raises name="ParseErr::Empty">When input is empty.</raises>
/// <raises name="ParseErr::BadSeparator">When the separator is malformed.</raises>
fn split<T>(input: String, sep: Char) -> List<T> or ParseErr
```

| Tag | Required on | Purpose |
|---|---|---|
| `<summary>` | every public item | One-sentence description |
| `<param name="…">` | every parameter of an `fn` | What the parameter is for |
| `<returns>` | every non-`Nothing`-returning `fn` | What the success return represents |
| `<raises name="…">` | every payload type in the `fn`'s `or` set | Why this payload can be raised |

A "public item" includes, uniformly:

- Items in regular module headers (`fn`, `data`, `record`, `trait`, `const`)
- Operations declared in an `effect Foo { ... }` block
- Method signatures in a `trait Foo<T> { ... }` block
- Actor slots: `spawn`, `receive<T>`, `http`, `despawn`
- Operation implementations in a `provides Effect` provider (may inherit docstrings from the effect declaration if unchanged)

The compiler enforces:

- A header item without a `<summary>` is a compile error.
- An `fn` whose `<param>` tags do not cover every parameter is a compile error.
- An `fn` whose `<raises>` tags do not exactly match the `or` set in the return signature (no missing, no extra) is a compile error.
- Tag content cannot be empty (the same non-empty-`String` rule applies).

Impl-only privates may have docstrings but are not required to. Privates have no public contract; the cost-benefit of mandatory docs is not justified.

### Why this is mandatory, not stylistic

The header file is the API surface — what an LLM (and a human) reads to use a module. If docstrings were optional, the header would be a list of signatures: legible to the compiler, not to anyone trying to *use* the module. Making them mandatory makes the header what it should be — the published contract, complete enough to consume without reading the implementation.

The same logic that makes hints mandatory on `Panic::raise` makes docstrings mandatory on every public function. *Errors must explain themselves; APIs must explain themselves.* Both are part of the language's bet that the next reader is an AI agent that can only work with what is structurally present.

## What does not need a header file

Header files are **purely for regular modules**. The following kinds of declarations are self-specifying — they are their own public contract:

| Kind | Why no header |
|---|---|
| `effect Name { ... }` | The operation signatures inside the declaration *are* the contract. |
| `mod Name provides Effect` | The effect is the header; the provider must implement exactly its operations. |
| `actor Name { ... }` | The slot set (`spawn`, `receive`, `http`, ...) is the public surface; user `fn`s inside are private to the actor. |
| `trait Name<T> { ... }` | Trait methods are public by definition — a private trait method is not a trait. |

Each lives in a single `.ck` file and follows the directory-as-path convention.

## Provider modules: `mod Name provides Effect`

A provider module implements an effect's operation contract. The `provides Effect` clause is part of the **module header line** — the file *is* the provider:

```
// File: src/Providers/PosixFile.ck
mod PosixFile provides File

fn read(p: Path)  -> Bytes or FileErr { ... real syscall ... }
fn write(p: Path) -> Unit  or FileErr { ... }
fn exists(p: Path) -> Bool            { ... }
```

```
ModuleHeader   ::= mod Name ProvidesClause?
ProvidesClause ::= provides Effect
```

The provider's operations are the file's ordinary top-level `fn`s; they must mirror the effect's declared signatures (every operation, every overload shape). There is **no** `mod Name provides Effect { ... }` block form — that would be a `mod { ... }` block inside a file, which v1 does not ship (see [What v1 ships without](#what-v1-ships-without)). The marker effect `Alloc<Ctx>` is provided with its type argument in the header (`mod ArenaAlloc provides Alloc<Ctx>`); standard effects (`File`, `Net`, `Log`, ...) take none.

Whether a provider may also declare private helpers, and how the effect-name-to-provider binding is resolved, are covered in [effects.md](effects.md#production-providers). Stateful providers that need their own mailbox or supervision use the `actor Name provides Effect` form instead — see [effects.md](effects.md#module-providers-vs-actor-providers).

## Imports — none

There are no `use` imports. Every cross-module reference is fully qualified by its module path:

```
// File: src/Main.ck
mod Main

actor Main {
  spawn() -> Unit effect File, Log {
    parts = Parser::split::<Int>("1,2,3", ',')
    Log::info(parts.show())
  }

  test {}
}
```

The motivation: every cross-module call shows where the function comes from. AI generation, code review, and human navigation all benefit from no hidden imports.

Aliases (`alias N = Very::Long::Path`) — v2 only, if long paths become genuinely painful.

## Entry point

The runtime looks for `actor Main` declared in `src/Main.ck`. Exactly one entry per project; the file's `mod Main` declares the module, and the contained `actor Main` is the entry actor.

## The build is a set of units

A build is not one project's files in isolation — it is the **dependency closure**: your project, the standard library, and every package your project depends on, directly or transitively. The same closure the effect-uniqueness pass already walks ([effects.md](effects.md), project-global `effect Name` uniqueness). Three kinds of unit contribute modules to it, all the same way:

| Unit | What it is |
|---|---|
| **Project** | Your code: a root directory holding a manifest and a `src/` module tree with one `actor Main`. |
| **Stdlib** | The always-present built-in unit — `Log`, `File`, `List`, `String`, and the rest. Linked into every build without being declared a dependency. |
| **Package** | A third-party dependency — its own rooted module tree, structured exactly like a project (manifest + `src/`). |

There is no second mechanism for "library code." A package is just a project you depend on, and the stdlib is a package that is always present.

## The manifest and the project root

The project root is the directory holding the **manifest** — a single file that names the project and lists its dependencies. Tools find the root by walking upward from the working directory until they reach the manifest, the way `git` finds `.git`.

The manifest's job in v1 is deliberately small: name the project, and list each dependency together with where its source lives **on disk** (a local path). Acquisition — downloading packages, a registry, version constraints, conflict resolution, lockfiles — is **not designed in v1** (see [What v1 ships without](#what-v1-ships-without)). v1 links against dependencies whose source is already present; the manifest only says where each one is.

Configuration is already CkLang — `config.{env}.ck` selects effect providers ([effects.md](effects.md)) — so the manifest follows the same line: configuration is CkLang data, not a separate config language. The manifest is **`project.ck`**, and the [loader](impl/module-system/README.md) (slice L1) reads three top-level constants from it, one of them optional:

```
mod Project

const name: String = "greeter"
const deps: List<String> = ["../shared"]
const tickInterval: Int = 1000000
```

`name` is the project's name; `deps` is the list of dependency source locations as **local paths** (relative to the manifest). The loader's reader is deliberately shallow — it collects the literals under those constants; it does not evaluate the file — and forward-compatible: unknown constants are ignored, so a later schema may add fields.

**`tickInterval`** (optional; owner ruling, 2026-08-12) is the period, in **nanoseconds**, of the tick every actor with a receive set registers in order to drain its own mailboxes ([actors.md](actors.md)). Omit it and the program uses the **1 ms** default. It is one program-wide number read from the **entry** project only — a dependency does not re-time the app that pulled it in — and it feeds *only* that compiler-generated registration: hand-written CkLang calling `Floor::tick(…)` passes its own period and is untouched.

The floor is **100000 ns (100 µs)**, enforced as `E0605`. Below it a park is not a park: the kernel's default timer slack is 50 µs and `nanosleep` overshoots by a flat ~52 µs at *every* request size, so the error is additive rather than proportional — a requested 50 µs actually delivers ~101 µs, half the rate asked for. This is the same discipline `Clock.ck` applies with `ClockMisuse::ZeroInterval` ("a zero or negative period would spin — indefinite execution lives in the park, never in a loop"), with the bound raised from "positive" to "achievable". The 1 ms default is where the measured timing error drops under 6% (it is 102% at 50 µs, 51% at 100 µs, 20% at 250 µs, 10% at 500 µs, 5.8% at 1 ms) while the cost stays negligible — a drain empties the *whole* mailbox, so a burst of messages costs one period, not one per message. A unit's modules then live under `<root>/src` (preferred) or `<root>` directly. (The schema is intentionally minimal for v1; package *acquisition* remains undesigned — see [What v1 ships without](#what-v1-ships-without).)

## Module names are globally unique

A module's qualified path (`Net::Tcp`) must be unique across the **entire** dependency closure — project, stdlib, and every package. Two units that both declare `mod Net::Tcp` is a hard error naming both, exactly as a duplicate `effect Name` is ([effects.md](effects.md)).

This is the deliberate, uniform consequence of **no package prefix on references**. A cross-module path is `Net::Tcp::connect` whether `Net::Tcp` lives in your project, the stdlib, or a package — the reader never writes, and never has to reason about, which package a name came from. The price is that a package author "spends" a global name: a dependency cannot ship a `mod Net::Tcp` that collides with yours, and the collision is caught at link time rather than hidden behind a namespace. This is the same supply-chain stance as effect uniqueness — a dependency cannot silently introduce a name that competes with your code; the conflict *is* the signal.

The alternative — per-package namespaces, `PkgName::Net::Tcp` — was considered and rejected: it adds a second kind of top-level name and lets two packages quietly define the same module, which is exactly the ambiguity the flat rule removes.

## What v1 ships without

- **`pub` / `priv` keywords.** Structural placement is the visibility marker.
- **`use` imports.** Every reference is fully qualified.
- **Nested modules.** Use directory structure for hierarchy; no `mod Foo { ... }` blocks inside files.
- **Re-exports.** Modules expose what they declare; users path to the actual source.
- **Aliases.** Defer to v2.
- **Header files for effects / actors / traits / providers.** Self-specifying — see above.
- **Formal specification files.** A future `.cks` (or similar) file for design-by-contract specs and package-level architecture is sketched in [open-questions.md](open-questions.md#19-formal-specification-files-undesigned). Intentionally undesigned in v1.
- **Package acquisition.** Downloading dependencies, a registry, version constraints, conflict resolution, and lockfiles are undesigned in v1. The manifest lists dependencies by local path and the [loader](impl/module-system/README.md) links whatever source is already present. See [the manifest](#the-manifest-and-the-project-root).

These omissions are deliberate: every cross-module reference points at exactly one source location, and every public surface is explicitly designed.
