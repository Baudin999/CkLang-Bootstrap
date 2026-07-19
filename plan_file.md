# plan_file.md — File IO: four syscall leaves, everything else is CkLang

This settles how CkLang does file IO after the IO floor widening (owner
decision, 2026-07-19). **Nothing File-shaped lives in Rust**: no path type in
the compiler, no file API, no libc. The floor carries four pure 1:1 syscall
leaves; every File behavior is CkLang composed over them.

It is not a log. It is the set of rules the code must obey, stated once.

## 0. The leaves (the whole Rust footprint)

Declared in `Floor.ck` (root + live + `.ckh`), numbered in the one per-OS
table (`ck_codegen::resolution::syscall_by_opcode`), enumerated in the F2
closed set — one data row + one const string each, zero logic:

| leaf | opcode(nr) | shape |
|---|---|---|
| `Floor::openat(dirfd, path: String, flags, mode) -> i64` | `openat`(257) | the one non-PassThrough marshal: the path `String`'s len word is dropped (kernel reads NUL-terminated) |
| `Floor::read_bytes(fd, buf: Region, len) -> i64` | `read`(0) | PassThrough; returns bytes read, 0 = EOF, negative = −errno |
| `Floor::write_bytes(fd, buf: Region, len) -> Unit` | `write`(1) | PassThrough |
| `Floor::close(fd) -> i64` | `close`(3) | PassThrough |

Conventions, all expressed in source, never in the compiler:

- **`dirfd = -100`** (AT_FDCWD): paths resolve relative to the process CWD.
- **The path literal carries its own trailing NUL**: `"name\0"::String`. No
  byte is fabricated in codegen.
- **Flags and modes are plain data in source**: `0` = O_RDONLY, `577` =
  O_WRONLY|O_CREAT|O_TRUNC, `1089` = O_WRONLY|O_CREAT|O_APPEND (the
  meta-stream's), `420` = 0644. A symbolic-constant surface, if ever wanted,
  is a CkLang declaration, not a compiler table.
- **Errno is a negative return**, inspected in CkLang; no errno machinery
  exists anywhere else.

## 1. The streaming law — unknown size IS the wayward

There is no whole-file read and there will not be one at this tier: a file of
unknown size cannot fill an unbounded buffer (bounded-everything). Reading a
file is the wayward loop (`plan_wayward.md`, a declared dependency):

```
open → while<N> { n = read_bytes(fd, current(way), slot_size);
                  n == 0 → EOF, done; process n bytes; rotate } → close
```

EOF is `read_bytes` returning 0. The loop bound `N` is declared — the honest
spelling of "how much stream this program is willing to drive" until the
actors phase makes long-running streams a tick-handler concern. Short reads
are legal (the TCP stone tolerates them); the loop accumulates toward a
total, it never assumes chunk == slot.

## 2. Relation to the effect design (`docs/stdlib/effect_file.md`)

The locked (2026-05-26) `effect File` surface — capability rows, `FileErr`,
the in-memory test mock, `mod PosixFile provides File` — remains the target
**capability layer** for a later phase; effects are not in the current pass.
Today's code is the substrate that design always presumed: the floor leaves
are what the production provider bottoms out in, and the CkLang written now
becomes the provider's body when effects land. The old surface's whole-file
operations (`read -> Bytes or FileErr`) presume types the re-architected root
has not built; **re-ratifying or amending that surface is an owner decision
at that phase boundary** — do not build toward it speculatively.

## 3. What comes next (in order, all pure CkLang)

1. A `File.ck` stdlib unit — thin open/stream/write/close wrappers over the
   leaves, once there is a second consumer beyond the stones (do not wrap for
   one caller).
2. The effect layer, at its own phase, per §2.

## 4. Witness (landed stone, wip_v2)

`io_file_wayward` — writes a 1000-byte patterned file
(`openat`/`write_bytes`/`close`), reopens read-only, streams it through a
4-way × 256-byte wayward (3×256+232, then EOF), checksum + lookback residency
checks, exit 42, freestanding. First runtime proof of `Floor::read_bytes`.
