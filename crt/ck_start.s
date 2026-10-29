# ck_start.s — the CkLang freestanding crt (a crt, NOT a libc).
#
# This hand-written x86-64 Linux assembly object is the *entire* native floor of
# a freestanding CkLang binary (stdlib.md §6.1, decided 2026-07-01). It provides
# exactly two symbols and nothing else — no malloc, no printf, no allocator, no
# locale. ckc's x86 emitter writes the program, which `call`s `ck_syscall`; the
# `syscall` instruction and the `_start` entry ABI are the only two things no
# function the emitter writes can be, so they live here and only here. The crt
# meets the program at two symbols the program defines: `ck_entry`, which
# `_start` calls, and `ck_stack_top`, the top of the stack it switches to.
#
# Linux x86-64 only (stdlib.md §6.5). Assembled with GNU `as` via `cc -c`.

	.text

# ---------------------------------------------------------------------------
# _start — the ELF entry point (no crt0).
#
# Standard freestanding Linux x86-64 entry: switch %rsp to the top of the
# program's own stack, zero the frame-pointer to mark the outermost frame, call
# the compiler-emitted program entry (`ck_entry`), then tear the process down
# with exit_group(status). `ck_entry` returns its exit code in %rax (0 for a
# `-> Unit` main; a real code for a future `-> Int` main), so this stub is
# generic across both — it never inspects the return value, only forwards it as
# the exit status.
#
# The program runs on the stack the compiler computed for it, never on the one
# the kernel hands out: the program reserves exactly the bytes its deepest call
# chain needs as a `.bss` region and defines `ck_stack_top`, the address just
# past it, aligned to 16 bytes as the kernel aligns its own. That symbol is how
# the crt and the program meet. `movabs` takes its full 64-bit address, since a
# large region puts the top past what a 32-bit displacement reaches.
# ---------------------------------------------------------------------------
	.globl _start
	.type _start, @function
_start:
	movabs $ck_stack_top, %rsp  # the program's own stack, never the kernel's
	xor %rbp, %rbp          # outermost stack frame: %rbp = 0
	call ck_entry           # ck_entry() -> i64 exit code in %rax
	mov %rax, %rdi          # exit code -> exit_group arg1
	mov $231, %rax          # exit_group
	syscall
	hlt                     # unreachable — exit_group never returns
	.size _start, .-_start

# ---------------------------------------------------------------------------
# ck_syscall(nr, a1, a2, a3, a4, a5, a6) -> i64
#
# One generic 6-arg syscall trampoline (stdlib.md §6.1 — one stub, not per
# arity, because mmap needs all six). Two ABI shifts from the SysV C convention
# the compiler emits the `call` under to the kernel's syscall convention:
#
#   SysV C in:  rdi=nr  rsi=a1  rdx=a2  rcx=a3  r8=a4  r9=a5  [rsp+8]=a6
#   syscall:    rax=nr  rdi=a1  rsi=a2  rdx=a3  r10=a4 r8=a5  r9=a6
#
#   (a) the first C arg `nr` (in %rdi) becomes %rax; a1..a5 each shift down one
#       register, and the 4th syscall arg uses %r10 (the `syscall` instruction
#       clobbers %rcx, so the kernel takes the 4th arg in %r10, not %rcx);
#   (b) `ck_syscall` has 7 SysV params but SysV passes only 6 in registers, so
#       the 7th (`a6`) arrives on the stack — at 8(%rsp) on entry, just above the
#       return address `call` pushed (no prologue pushes precede this load).
#
# The kernel returns the result (or -errno) in %rax; `ret` hands it back as the
# C return value. %rcx and %r11 are clobbered by the `syscall` instruction and
# are caller-saved under SysV, so nothing here must preserve them.
# ---------------------------------------------------------------------------
	.globl ck_syscall
	.type ck_syscall, @function
ck_syscall:
	mov %rdi, %rax          # nr  -> %rax
	mov %rsi, %rdi          # a1  -> %rdi
	mov %rdx, %rsi          # a2  -> %rsi
	mov %rcx, %rdx          # a3  -> %rdx
	mov %r8, %r10           # a4  -> %r10  (NOT %rcx: syscall clobbers it)
	mov %r9, %r8            # a5  -> %r8
	mov 8(%rsp), %r9        # a6  (7th param, on the stack) -> %r9
	syscall
	ret
	.size ck_syscall, .-ck_syscall

# Mark the stack non-executable (no executable-stack warning at link).
	.section .note.GNU-stack,"",@progbits
