---
kind: information
subjects: [effects-and-config, stdlib]
named-by: user
born: 2026-12-10
session: cb426912-cd97-4f24-8496-30c03d054451
---
# Thin syscalls in Floor, logic in the provider: LinuxDisk.ck composes Linux's syscalls in CkLang

Floor.ckh declares Linux's syscalls as thin leaves, one per syscall, each passing the kernel's answer through: open,
close, read, write, getdents64, mkdir, rmdir, unlink. The number needs to live in Floor.ckh, and C# needs to be blind to
the lowering: each leaf carries its syscall number in Floor.ckh, as `iadd` stands for exactly one instruction, and the
compiler has one generic syscall lowering that names no syscall. The errno values are CkLang constants in the stdlib.

The provider does the composing in CkLang: LinuxDisk.ck opens, reads or writes and closes within one operation, walks
the directory records, and maps the kernel's errors onto the effect's unions. StdioConsole.ck reads and writes through
the same leaves. The compiler keeps only what CkLang cannot say: the syscall instruction, its calling convention and
the layout of the kernel's records.

A descriptor is not a handle in the Laws' sense as long as it never crosses an effect's surface. Most live inside one
operation of a provider, from its open to its close. Sometimes we need to poll the OS, and that is allowed: a
descriptor a provider needs across calls, such as an epoll instance, lives as long as the provider, typed
`Descriptor`, in the provider's own state. The code that calls the effect never sees either kind.

Another provider of the same effects, such as a WindowsDisk.ck over Windows' calls, is substituted through the config,
and no caller changes.

## Why
Logic written in CkLang is read, checked and tested as CkLang; logic hidden in the compiler's lowering is not. A thin
Floor keeps the compiler to what only it can do.

## Edges
- relates-to -> provider-carries-its-mock
- relates-to -> ck-and-ckh
- relates-to -> no-runtime-raise
- relates-to -> ring-lives-in-the-stdlib
