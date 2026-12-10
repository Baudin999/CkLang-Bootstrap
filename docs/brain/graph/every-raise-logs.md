---
kind: information
subjects: [errors, stdlib]
named-by: user
born: 2026-12-10
session: cb426912-cd97-4f24-8496-30c03d054451
---
# Every raise logs where it happened and what it was, through Crash.ck in CkLang

No raise is silent. A failed assert, an overflow, an index out of bounds, a division by zero and a hit loop or
recursion bound each write one line to standard error, `<file>:<line>:<col>: <what>`, and end the program with status
101. The log and the exit are CkLang in Crash.ck, over Floor's write and exit_group leaves, and Crash.ck owns the status.
The compiler knows each raise's site and kind, builds the line at the raise, and calls Crash.ck's function; it holds no
syscall number.

## Why
Raising and trapping are paramount. A crash that says nothing leaves the person running the program to guess what
failed and where.

## Edges
- relates-to -> asserts-crash
- relates-to -> no-runtime-raise
- relates-to -> thin-floor
