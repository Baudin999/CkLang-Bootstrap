# Run — console_io

The runtime gate for `Stdio` and `effect Console` — the standard library's
console, 100% CkLang over the floor's `write_bytes` / `read_bytes` leaves.

Before this app, **nothing in this repo ran a program that read fd 0.**
`tests/corpus/ml_tictactoe` hand-writes a console — a `say`, a byte writer, and
a buffered fd-0 reader with its own two-word control block — and it is
size-pinned, never executed. So the reader every interactive CkLang program
needs was unproven at runtime, which under Law 3 means it did not exist.

## What each line of stdout is holding up

```
console: ready     `Console::line` — the EFFECT, resolved to `StdioConsole`, in a
                   freestanding binary: dispatch → provider fn → `Stdio::line` →
                   two `write`(1) syscalls. Not a direct call.
n=-12345           `Stdio::write_int` — decimal rendering with NO allocation, into
                   a caller's scratch region. `Prelude::show_i64` would have mmap'd
                   twice and released one of them; `Stdio` may not touch `Alloc`.
b=!                `Stdio::write_byte` — one byte, through a caller region, because
                   the floor writes FROM MEMORY and a byte still needs an address.
1=ab               the SCRIPTED reader: `Stdio::script` declares `buf` pre-filled
2=cd               with `"ab\ncd\n"` and never refillable, so the scanner splits a
3=-1               multi-line chunk and then reports end of input — all with no
                   descriptor touched at all.
stdin=-1           `Console::read_line` on the REAL fd 0, through the effect, at
                   end of input. The length arrives at `Stdio::last_len(ctl)`
                   because an effect operation cannot return one (Console.ckh).
```

`console: on stderr` is on **fd 2** and is deliberately absent from the `stdout:`
contract below — that absence is what proves the two descriptors are actually
different files and not one write with a different label.

## What this gate cannot see, stated rather than implied

`scripts/test-corpus-test-run.sh` runs every app with **stdin closed**
(`ck_driver::container::exec_inner` passes `Stdio::null` unless `--interactive`),
so the fd-0 half is observed at exactly one position: **end of input**. That is
the position every reader has to get right and the one a buggy reader most often
gets wrong — but it is not "consumed bytes off a live descriptor," and no green
here should be read as that claim.

Covering the other position needs a `stdin:` key in this block and a gate that
feeds it; `ck_driver::container::exec_interactive` already exists for the driver
half. Until then the multi-byte, multi-line path is covered by the scripted rows
above — the same scanner over the same `ctl`, differing only in where the bytes
came from.

## Discrimination

Exit **42** iff every row holds. Each check owns a distinct failure code —
`10` short first line, `11` wrong first byte, `12` short second line, `13` wrong
second byte, `14` no end-of-script, `15` no end-of-input, `16` wrong rendered
width — so one broken row is never masked by another.

Freestanding "Done when", applied structurally by the gate to every app here:
empty `NEEDED`, empty `nm -u`, no `ck_rt` / `printf` / `malloc` / `__libc`
symbols, and a binary under the ceiling (measured 14840 B).

```run
exit: 42
stdout: "console: ready\nn=-12345\nb=!\n1=ab\n2=cd\n3=-1\nstdin=-1\n"
```
