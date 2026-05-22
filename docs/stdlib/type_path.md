# `Path` — file-system path values

**Status: Role locked; operation surface pending the stdlib design pass.**

## Role

`Path` is the type for file-system paths. Used by `effect File` operations (see [effect_file.md](effect_file.md)) and by any function that handles path values. Locked in [../types.md#standard-stdlib-types](../types.md#standard-stdlib-types).

`Path` is *not* a `String`. The conversion is deliberate and explicit: paths have platform-specific separator rules, allowed-character rules, normalization rules, and case-sensitivity rules that `String` operations would not respect.

## Operation surface (sketched, not locked)

Expected operations:

- Construction from a `String`: `Path::parse(s)` — may fail with `or PathErr` for invalid path strings.
- Joining: `p.join(segment)` or `p / "subdir"`.
- Components: `parent()`, `file_name()`, `extension()`.
- Predicates: `is_absolute()`, `is_relative()`, `starts_with(prefix)`.
- Conversion back to display string: `to_display_string() -> String or EmptyString`.
- Comparison: structural equality on normalized form.

A separate `Path::matches(pattern)` API exists for path-pattern matching (used by the `http` slot's `{id}`-style placeholders — see [../actors.md](../actors.md) and [effect_net.md#path-pattern-matching-is-a-library](effect_net.md#path-pattern-matching-is-a-library)). The pattern grammar is **a library convention, not language-level syntax**.

## What is locked

- **Existence.** `Path` is in the standard stdlib types table.
- **Role.** File-system path values. Distinct from `String`, distinct from URL types (the URL type, if it exists, is a separate concern in the network layer — pending).
- **Used by `effect File`.** Every `File` operation that names a file does so via `Path`, not `String`.
- **`Path::matches` exists** as a stdlib path-pattern library, used by the HTTP-routing layer.

## What is pending design

- **Full operation surface.** Construction, decomposition, joining, normalization, predicates, display.
- **`PathErr` variant set.** Invalid encoding, traversal-attack ("../" sequences), absolute-vs-relative mismatch.
- **Platform handling.** Whether `Path` has a platform-aware separator or is canonically POSIX-style with conversion at the OS boundary.
- **Path-pattern grammar.** The `{id}`-style routing placeholders are a library convention — the precise grammar (escape rules, wildcard, multi-segment captures) is pending.
- **Unicode normalization.** Whether path comparisons normalize NFC / NFD or compare byte-for-byte.
- **Relative-path resolution context.** Resolving `./foo` requires a base — is that an explicit argument or implicit from a "current directory" via `Proc::cwd()`?

## Why a distinct type

Three reasons:

1. **Safety.** Paths have constraints `String` does not enforce — no embedded NUL byte, no platform-illegal characters, no traversal sequences that escape the project root. A `Path` type can validate at construction.
2. **API clarity.** A function taking `Path` signals "I want a path" without ambiguity. `String`-typed paths invite confusion with display strings, URLs, or arbitrary text.
3. **Platform abstraction.** A `Path` value can hide whether the underlying encoding is UTF-8 (POSIX) or UTF-16 (Windows) — operations work uniformly above that boundary.

## See also

- [../types.md#standard-stdlib-types](../types.md#standard-stdlib-types) — canonical role declaration.
- [effect_file.md](effect_file.md) — primary consumer.
- [../actors.md](../actors.md) — `http` slot uses path patterns.
- [../http-routing.md](../http-routing.md) — language-level routing built on `Path::matches`.
