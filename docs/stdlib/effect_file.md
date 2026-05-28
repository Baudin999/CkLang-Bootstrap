# `effect File` — file-system access

**Status: Locked** (2026-05-26). The operation set, the value types
(`FileErr`, `Metadata`, `FileKind`), the mock shape, and the leaf-provider model
are settled here. Streaming/open-handle reads, permissions (`chmod`), and
symlink/hard-link operations stay **Pending** — see [What is pending design](#what-is-pending-design).

The surface is modelled on C#'s `System.IO.File` / `System.IO.Directory` —
whole-file convenience operations with explicit byte / text / line variants —
adapted to CkLang idioms: `snake_case` names, the returned-error transport
(`-> T or FileErr`, handled by an exhaustive `match`),
the [`String`/`EmptyString` split](type_strings.md), and `Path` (never `String`)
for every path.

## Role

`File` is the capability for file-system access. A function that reads, writes,
lists, deletes, or inspects files or directories must declare `effect File`.
There is no umbrella `Io` effect — file work is distinct from network (`Net`),
subprocess (`Proc`), and database (`Sql`) work.

`File` is a **leaf effect**: its production provider bottoms out in the native
floor (syscalls), not in other CkLang effects. So it declares **no `permits`
clause** (the leaf-only budget: `Alloc`/`Meta`/`Panic` and nothing else), and
its operations are **synchronous** from the caller's view — a `File` row never
drags in `Async`. Non-blocking I/O, if a provider ever needs it, lives inside
the provider, encapsulated, exactly as `Sql`'s server provider hides `Net`.

## Operation surface

```
effect File {

  // --- read (whole file) ---
  fn read(p: Path)        -> Bytes or FileErr                                   // raw bytes
  fn read_text(p: Path)   -> String or EmptyString or FileErr or Utf8Err        // decoded UTF-8
  fn read_lines(p: Path)  -> List<String or EmptyString> or FileErr or Utf8Err  // split on newline

  // --- write (create or truncate) ---
  fn write(p: Path, b: Bytes)                                 -> Unit or FileErr
  fn write_text(p: Path, s: String or EmptyString)            -> Unit or FileErr
  fn write_lines(p: Path, lines: List<String or EmptyString>) -> Unit or FileErr

  // --- append (create or append) ---
  fn append(p: Path, b: Bytes)                                 -> Unit or FileErr
  fn append_text(p: Path, s: String or EmptyString)            -> Unit or FileErr
  fn append_lines(p: Path, lines: List<String or EmptyString>) -> Unit or FileErr

  // --- queries ---
  fn exists(p: Path)      -> Bool                       // total: never raises
  fn metadata(p: Path)    -> Metadata or FileErr        // stat: kind, size, modified
  fn list(dir: Path)      -> List<Path> or FileErr      // directory entries

  // --- directories ---
  fn create_dir(p: Path)      -> Unit or FileErr        // parent must exist
  fn create_dir_all(p: Path)  -> Unit or FileErr        // like `mkdir -p`
  fn delete_dir(p: Path)      -> Unit or FileErr        // must be empty
  fn delete_dir_all(p: Path)  -> Unit or FileErr        // recursive — explicitly named

  // --- file management ---
  fn delete(p: Path)              -> Unit or FileErr     // a file
  fn rename(from: Path, to: Path) -> Unit or FileErr     // move / rename
  fn copy(from: Path, to: Path)   -> Unit or FileErr     // copy a file

  test { ... see "The test mock" below ... }
}
```

### Three read/write/append variants — byte, text, lines

`read`/`write`/`append` are the **byte-level primitives** (the locked names from
[../effects.md](../effects.md#standard-effect-set)). The C#-style `_text` and
`_lines` variants are convenience over them:

- **`read`** returns `Bytes` and cannot fail with `Utf8Err` — bytes don't decode.
- **`read_text`** decodes UTF-8, so its surface honestly carries **two** error
  channels: `FileErr` (the file op) *and* `Utf8Err` (the decode), plus the
  `String`/`EmptyString` split on success. That four-way return is the visible
  cost of the convenience — the byte primitive `read` is there when you want to
  keep the channels separate (`Bytes::to_string(File::read(p))` decodes only when
  *you* choose, with the decode error local to that call).
- **`read_lines`** is `read_text` split on newline. Newline normalization
  (`\n` vs `\r\n`) is the provider's concern.

`write_text`/`write_lines` take `String or EmptyString` (an empty file is
legitimate) and encode UTF-8; `append_*` create-or-append rather than truncate.

### `exists` is total

`exists` returns a bare `Bool`, never `Bool or FileErr`. It answers one
question — "is there an entry here right now" — and a genuine access failure
surfaces when you actually `read`/`write`. This matches the C# `File.Exists`
convention and keeps `exists` usable directly in a condition. For "exists *and*
what is it," use `metadata` (which returns `FileErr::NotFound`).

## Value types

```
/// What a directory entry is.
data FileKind composes Equals { File, Dir, Symlink }

/// The result of `metadata` — a stat snapshot.
record Metadata composes Equals {
  kind:     FileKind,
  size:     u64,        // file size in bytes (directory size is platform-defined)
  modified: Instant,    // last-modified wall-clock time (see type_instant.md)
}
```

`Metadata` carries an [`Instant`](type_instant.md), tying `File` to the same
clock type the `Time` effect traffics in. Richer stat fields (created time,
accessed time, permissions mode, owner) are **Pending** — they are
platform-divergent and lower-frequency.

## `FileErr`

```
data FileErr composes Error {
  NotFound(Path),                          // no entry at this path
  PermissionDenied(Path),                  // the OS refused access
  AlreadyExists(Path),                     // e.g. create_dir on an existing path
  NotADirectory(Path),                     // a directory op was given a file
  IsADirectory(Path),                      // a file op was given a directory
  DirectoryNotEmpty(Path),                 // delete_dir on a non-empty directory
  Io { path: Path, message: String },      // any other OS error, with its message
}
```

Every variant carries the offending `Path` as a typed payload — structured data
a handler or the meta-substrate **reads as a field**, never parses back out of a
string ([../types.md](../types.md#error-variant-shape-bare-by-default-structured-data-as-payload)).
The human-readable *explanation* is the ambient `hint` (the trailing constructor
argument); `Io` additionally keeps the OS's own non-empty `message`. So a
`FileErr` reaching a `match` arm — or the meta-substrate — names *which* path
failed (typed) and *how* (the hint). This is the opposite end of the same rule
from [`SqlErr`](effect_sql.md#sqlerr), whose non-`TypeMismatch` variants are
**bare**: what they would carry is a *prose* engine message, which belongs in the
`hint`, not in a payload. A `Path` is data; a message is prose. `read_text`/`read_lines` additionally return
[`Utf8Err`](type_strings.md#bytes) — the same decode error `Bytes::to_string`
produces — kept separate from `FileErr` because a successful read of
invalid-UTF-8 bytes is a decode failure, not a file failure.

## The test mock

Every effect ships a mandatory in-memory `test {}` block
([../effects.md](../effects.md#the-test-block)). `File`'s mock is a real
in-memory file system: a map of file contents and a set of directories. Tests
get a fresh instance per invocation, so they are isolated by construction.

```
test {
  state {
    files: Map<Path, Bytes> = Map::new(),   // path -> contents
    dirs:  Set<Path>        = Set::new(),    // directories that exist
  }

  fn read(p: Path) -> Bytes or FileErr {
    // `Map` lookup return-shape is pending (type_collections.md); the
    // contains-then-index form stays agnostic to whichever shape lands.
    match files.contains(p) {
      true  -> files[p]
      false -> FileErr::NotFound(p, "no file at " + p.to_display_string())
    }
  }

  // Text/line reads compose the byte read with a decode — both error
  // channels flow into the wider return surface, no extra logic.
  fn read_text(p: Path) -> String or EmptyString or FileErr or Utf8Err {
    Bytes::to_string(read(p))
  }

  fn write(p: Path, b: Bytes) -> Unit or FileErr {
    files.set(p, b)
  }

  fn append(p: Path, b: Bytes) -> Unit or FileErr {
    match files.contains(p) {
      true  -> files.set(p, files[p].concat(b))   // `Bytes` concat (type_strings.md)
      false -> files.set(p, b)
    }
  }

  fn exists(p: Path) -> Bool {
    files.contains(p) or dirs.contains(p)
  }

  fn list(dir: Path) -> List<Path> or FileErr {
    files.keys().filter((p: Path) => p.starts_with(dir)).collect()
  }

  fn create_dir_all(p: Path) -> Unit or FileErr {
    dirs.add(p)
  }

  fn delete(p: Path) -> Unit or FileErr {
    match files.contains(p) {
      true  -> { files.remove(p); }
      false -> FileErr::NotFound(p, "no file at " + p.to_display_string())
    }
  }

  fn rename(from: Path, to: Path) -> Unit or FileErr {
    match files.contains(from) {
      true  -> { files.set(to, files[from]); files.remove(from); }
      false -> FileErr::NotFound(from, "no file at " + from.to_display_string())
    }
  }

  // `read_lines`, `write_text`/`write_lines`, `append_text`/`append_lines`,
  // `metadata`, `create_dir`/`delete_dir`/`delete_dir_all`, and `copy` follow
  // the same in-memory pattern: text variants encode/decode via `String::bytes`
  // / `Bytes::to_string`; directory ops touch `dirs`; `metadata` reports a real
  // `kind`/`size` from `files`/`dirs`. The mock has no clock, so `Metadata.modified`
  // is whatever `seed fn touch` set (a fixed default until then).

  seed fn put(p: Path, b: Bytes)        -> Unit { files.set(p, b) }
  seed fn put_dir(p: Path)              -> Unit { dirs.add(p) }
  seed fn touch(p: Path, t: Instant)    -> Unit { ... seed a modified time ... }
  seed fn clear()                       -> Unit { files.clear(); dirs.clear() }
}
```

A test names `(f: File)` to get a fresh in-memory FS; any `seed fn`s declared on the `File` mock run automatically before the test body to populate `f.files` / `f.dirs` (the precedence-marker rule — see [../effects.md · the test block](../effects.md#the-test-block)). The test then exercises the code and inspects by reading `f.files` / `f.dirs` directly — there is no inspection accessor ([../effects.md](../effects.md#mocks-as-parameters)). **The test never calls a `seed fn` itself** — setup is automatic; there is no `mock.seed.X` access pattern (removed 2026-05-28; `seed` is a hard keyword reserved for the modifier on declarations).

## Providers and resolution

The bundled production provider is **`mod PosixFile provides File`** — a **floor
provider** wrapping syscalls, exactly like `mod SqliteEngine provides Sql` wraps
the native SQLite library. It carries no CkLang effect row, so the leaf-only
budget has nothing to check; it is gated by the runtime floor's trust model, not
by `permits`.

Because a build normally contains **exactly one** `File` provider (the
platform's — a Windows build links a `WindowsFile` instead of `PosixFile`, never
both), `File` **resolves with no config**: the sole-implementation rule applies
([../effects.md](../effects.md#resolving-an-effect-to-a-provider)). This is the
deliberate contrast with [`Log`](effect_log.md#standard-providers), which ships
three sinks and therefore *needs* a `config.{env}.ck` tie-break. Adding a second
`File` provider in one build — an in-memory or sandboxed variant alongside the
platform one — would introduce a choice, and *then* a config entry selects it.

A sandboxed/rooted `File` provider that needs a configured root directory hits
the same provider value-injection gap as `Sql`'s DSN — it cannot read the
environment itself (no `Proc` in a leaf budget), so the root must be injected at
`spawn`. That mechanism is the cross-cutting Pending item in
[../configuration.md](../configuration.md#what-is-pending-design).

## What is locked

- **The operation set above** — byte/text/line read·write·append, `exists`,
  `metadata`, `list`, the four directory ops, `delete`, `rename`, `copy`.
- **`read`/`write`/`append` are byte primitives**; `_text`/`_lines` are
  UTF-8 conveniences that additionally surface `Utf8Err`.
- **`exists` is total** (`Bool`, never fails); `metadata` returns `FileErr`.
- **`FileErr` variants carry the offending `Path`**; `Io` adds the OS message.
- **`Metadata { kind, size, modified }`** with `FileKind { File, Dir, Symlink }`.
- **`File` is a leaf effect** — synchronous, no `permits`, floor-provided.
- **Single-provider-per-build → config-free resolution** (the `Log` contrast).
- **The mock is a real in-memory file system** (`files` map + `dirs` set).

## What is pending design

- **Streaming / open handles.** The set above is whole-file. A large-file
  streaming read (open → `read_chunk` → close) needs an actor-bounded `File`
  handle resource and likely `Async` — undesigned, the same blocker as
  [`Sql` streaming](effect_sql.md#what-is-pending-design). See
  [../types.md#actor-bounded-resources](../types.md#actor-bounded-resources).
- **Permissions & ownership.** `chmod`/`chown` equivalents and a permissions
  field on `Metadata` — platform-divergent, deferred.
- **Symlinks & hard links.** `symlink`, `read_link`, `hard_link`. `FileKind`
  already admits `Symlink`; the operations to create/follow them are pending.
- **Extra stat fields.** Created/accessed times beyond `modified`.
- **Newline normalization** for `read_lines`/`write_lines` across platforms.
- **`Bytes` operation surface** (`concat`, `length`, slicing) that the mock and
  callers rely on — still **Sketched** in [type_strings.md](type_strings.md#bytes).

## See also

- [../effects.md](../effects.md) — effect mechanics; the simplified `File`
  example that introduces the `effect`/`test` machinery.
- [type_path.md](type_path.md) — `Path`, the type every operation uses.
- [type_strings.md#bytes](type_strings.md#bytes) — `Bytes` and `Utf8Err`.
- [type_instant.md](type_instant.md) — `Instant`, carried by `Metadata`.
- [effect_sql.md](effect_sql.md) — the other floor-provided effect; the DSN
  injection gap `File`'s sandboxed-root case shares.
- [../types.md#actor-bounded-resources](../types.md#actor-bounded-resources) —
  the discipline a future streaming `File` handle will follow.
