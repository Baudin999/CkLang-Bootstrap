# `effect File` — file-system access

**Status: Sketched.** A working contract appears in [../effects.md](../effects.md#effect-declarations) as the illustrative example for the effect declaration mechanism, but operation contracts for `File` are explicitly slated for the standard-library design pass (see [../effects.md](../effects.md#standard-effect-set) and [../../todo.md](../../todo.md)). What's locked is the role and the operation *names*; signatures may evolve before v1 ships.

## Role

`File` is the capability for file-system access. A function that reads, writes, lists, deletes, or checks for files must declare `effect File`. There is no umbrella `Io` effect — file operations are distinct from network operations (`Net`), subprocess operations (`Proc`), and so on. See [../effects.md](../effects.md).

## Operation surface (sketched)

The full sketch from [../effects.md](../effects.md#effect-declarations):

```
effect File {
  fn read(p: Path)            -> Bytes or FileErr
  fn write(p: Path, b: Bytes) -> Unit  or FileErr
  fn delete(p: Path)          -> Unit  or FileErr
  fn exists(p: Path)          -> Bool
  fn list(dir: Path)          -> List<Path> or FileErr

  test {
    state {
      files: Map<Path, Bytes> = Map::new()
    }

    fn read(p: Path) -> Bytes or FileErr {
      match files.get(p) {
        Some(b) -> b
        None    -> FileErr::NotFound
      }
    }

    fn write(p: Path, b: Bytes) -> Unit or FileErr {
      files.set(p, b)
    }

    fn delete(p: Path) -> Unit or FileErr {
      match files.remove(p) {
        Some(_) -> ()
        None    -> FileErr::NotFound
      }
    }

    fn exists(p: Path) -> Bool {
      files.contains(p)
    }

    fn list(dir: Path) -> List<Path> or FileErr {
      files.keys().filter((p) => p.starts_with(dir)).collect()
    }

    seed fn put(p: Path, b: Bytes) -> Unit { files.set(p, b) }
    seed fn clear()                -> Unit { files.clear() }
  }
}
```

This is the canonical contract for v0; the stdlib design pass may revise it before v1.

## `FileErr` (sketched)

The error payload type. Variants expected to include `NotFound`, `PermissionDenied`, `AlreadyExists`, `IsDirectory`, `IoError`, with payload-carrying variants for OS-level error context. The exact variant set is pending design.

## What is locked

- **Existence.** `File` is in the standard effect set ([../effects.md](../effects.md#standard-effect-set)).
- **Role.** File-system access; no overlap with `Net` or `Proc`.
- **Operation *names*.** `read`, `write`, `delete`, `exists`, `list` — at minimum.
- **Resource discipline.** File handles (`fd`) are actor-bounded. Handles never cross actor boundaries; only paths and bytes do. See [../types.md](../types.md#actor-bounded-resources).
- **`Path` is the path type.** See [type_path.md](type_path.md).

## What is pending design

- **Full signatures.** Whether `read` is byte-oriented only, or also streams, lines, or chunks.
- **Append, seek, truncate, rename, copy, hard-link, symlink** — extended operations.
- **Permissions and metadata** — `stat`, `chmod`, `chown` equivalents.
- **Directory operations** — `mkdir`, `mkdir_p`, recursive `delete`.
- **Open-handle ergonomics.** The sketch above is statelessly path-keyed (read entire file by path). A streaming open-read-close discipline needs design — likely an actor-bounded `File` resource type returned by an `open` operation, with `read_chunk` / `close` on the handle and `defer` for cleanup. See [../types.md](../types.md#actor-bounded-resources).
- **`FileErr` variant set.**
- **Async interaction.** Whether file operations are blocking, or carry implicit `effect Async` (see [effect_async.md](effect_async.md)).

## Production provider

The bundled production provider is `mod PosixFile provides File` (see [../effects.md](../effects.md#production-providers)). Other providers (Windows, in-memory, sandboxed) can be written by the stdlib or users, subject to the [name-uniqueness rule](../effects.md#name-uniqueness) — there is only one `effect File` in any project.

## See also

- [../effects.md](../effects.md) — effect mechanics, including the `File` example used to introduce them.
- [type_path.md](type_path.md) — the `Path` type.
- [type_strings.md#bytes](type_strings.md#bytes) — the `Bytes` value type.
- [../types.md#actor-bounded-resources](../types.md#actor-bounded-resources) — why file handles never cross actor boundaries.
