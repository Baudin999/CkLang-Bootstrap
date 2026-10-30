# ck_start.s — the CkLang freestanding crt (a crt, NOT a libc).
#
# This hand-written x86-64 Linux assembly object is the *entire* native floor of
# a freestanding CkLang binary (stdlib.md §6.1, decided 2026-07-01). It provides
# two functions and nothing else — no malloc, no printf, no allocator, no
# locale. ckc's x86 emitter writes the program, which `call`s `ck_syscall`; the
# `syscall` instruction and the `_start` entry ABI are the only two things no
# function the emitter writes can be, so they live here and only here. The crt
# meets the program at two symbols the program defines: `ck_entry`, which
# `_start` calls, and `ck_stack_bytes`, the bytes of the stack it maps for it.
# It names two points inside `_start` for the test runner's inspector:
# `ck_enter`, the instruction that calls `ck_entry`, once %rsp is the top of the
# committed stack, and `ck_exit`, the instruction after that call, where %rax
# holds every bit of the word `ck_entry` returned. Each label is a symbol, not an
# instruction: the code is the same with them or without them.
#
# Exit statuses. A program that returns exits with the low 8 bits of the word
# `ck_entry` returns, all the status exit_group keeps.
# An untrapped raise exits 101, from the program's own raise stub
# (X86Emitter.UntrappedRaiseStatus). A program the machine cannot give its
# stack exits 102 (X86Emitter.NoStackStatus), from `_start`, before any of
# its code runs, and says so on stderr:
# `ck: the machine could not give the program its stack of N bytes`.
#
# Linux x86-64 only (stdlib.md §6.5). Assembled with GNU `as` via `cc -c`.

	.text

# ---------------------------------------------------------------------------
# _start — the ELF entry point (no crt0).
#
# Standard freestanding Linux x86-64 entry: give the program its own stack and
# switch %rsp to its top, zero the frame-pointer to mark the outermost frame,
# call the compiler-emitted program entry (`ck_entry`), then tear the process
# down with exit_group(status). `ck_entry` returns its exit code in %rax (0 for
# a `-> Unit` main; a real code for a `-> Int` main), so this stub is
# generic across both — it never inspects the return value, only forwards it as
# the exit status.
#
# The program runs on the stack the compiler computed for it, never on the one
# the kernel hands out. `ck_stack_bytes` is an absolute symbol whose value is
# every byte the program takes on its stack. `_start` rounds it up to 16, so
# the top lies on the 16 bytes the kernel aligns its own stack to, and maps
# that many bytes:
#
#   1. mmap(NULL, bytes, PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS)
#      without MAP_NORESERVE, so under strict overcommit (vm.overcommit_memory
#      = 2) the kernel charges every byte against its commit limit here or
#      refuses the mapping. The process's address-space limit, RLIMIT_AS,
#      refuses it here too. A mapping larger than the user address space, as a
#      stack within a page of IrTarget.MostStackBytes is, is refused on every
#      machine.
#   2. madvise(base, bytes, MADV_POPULATE_WRITE), Linux 5.14 and later, which
#      faults in every page of the mapping for writing: the kernel allocates and
#      zeroes a page frame for each, or returns an error. Under heuristic or
#      always overcommit (vm.overcommit_memory = 0 or 1) the mapping alone
#      promises nothing, and the kernel would find a frame only when a page is
#      first touched, mid-run. After this call every page of the stack has its
#      frame, so the program never touches a page the machine has not backed.
#      A kernel older than 5.14 refuses the advice, and the program does not
#      start. A machine short of memory may reclaim or swap other pages to back
#      these, and its OOM killer may end the program while this call runs:
#      before the program's first line, never after. Later the kernel may swap
#      a stack page out and back in, as it may the program's code; mlock would
#      pin them, but RLIMIT_MEMLOCK, 8 MiB by default, would then refuse stacks
#      the machine can give.
#
# Either call failing is the program's defined failure: a message on stderr
# that names the bytes, and exit status 102, on the kernel's own stack, which
# the program never runs on. No line of the program runs on a stack it may not
# have.
#
# The cost is paid once, here, and is proportional to the stack the compiler
# computed, never more: a zeroed page frame and its page-table entry for each
# page of the mapping, which is the stack's bytes rounded up to 16 and then to
# a page. That is the time to zero those bytes before main, and as many bytes
# of memory held for the program's whole run. A `rec<N>` that stacks frames of
# F bytes costs about N * F bytes zeroed before main, used or not.
# ---------------------------------------------------------------------------
	.globl _start
	.type _start, @function
_start:
	movabs $ck_stack_bytes + 15, %rsi
	and $-16, %rsi          # the stack's bytes, rounded up so its top is aligned
	mov %rsi, %r12          # kept across the syscalls, which leave %r12 alone
	xor %edi, %edi          # addr: the kernel chooses
	mov $3, %edx            # PROT_READ | PROT_WRITE
	mov $0x22, %r10d        # MAP_PRIVATE | MAP_ANONYMOUS, no MAP_NORESERVE
	mov $-1, %r8            # fd: none
	xor %r9d, %r9d          # offset 0
	mov $9, %eax            # mmap
	syscall
	cmp $-4096, %rax
	ja .Lno_stack           # -4095 .. -1 is -errno
	mov %rax, %rbx          # the stack's lowest byte
	mov %rax, %rdi
	mov %r12, %rsi
	mov $23, %edx           # MADV_POPULATE_WRITE
	mov $28, %eax           # madvise
	syscall
	test %rax, %rax
	jnz .Lno_stack
	lea (%rbx,%r12), %rsp   # the program's own stack, never the kernel's
	xor %rbp, %rbp          # outermost stack frame: %rbp = 0
	.globl ck_enter
ck_enter:                       # on the committed stack, about to call ck_entry
	call ck_entry           # ck_entry() -> i64 exit code in %rax
	.globl ck_exit
ck_exit:                        # main has returned, its word whole in %rax
	mov %rax, %rdi          # exit code -> exit_group arg1
	mov $231, %rax          # exit_group
	syscall
	hlt                     # unreachable — exit_group never returns

# The machine did not give the program its stack. Still on the kernel's stack,
# write the message with one writev, its three parts in iovecs at 0(%rsp), the
# decimal bytes just below 80(%rsp), then exit 102.
.Lno_stack:
	sub $80, %rsp
	movabs $ck_stack_bytes, %rax
	lea 80(%rsp), %rsi      # one past the last digit
	mov $10, %ecx
1:	xor %edx, %edx
	div %rcx
	add $'0', %dl
	dec %rsi
	mov %dl, (%rsi)
	test %rax, %rax
	jnz 1b
	lea .Lno_stack_head(%rip), %rax
	mov %rax, 0(%rsp)
	movq $.Lno_stack_head_end - .Lno_stack_head, 8(%rsp)
	mov %rsi, 16(%rsp)
	lea 80(%rsp), %rax
	sub %rsi, %rax
	mov %rax, 24(%rsp)
	lea .Lno_stack_tail(%rip), %rax
	mov %rax, 32(%rsp)
	movq $.Lno_stack_tail_end - .Lno_stack_tail, 40(%rsp)
	mov $2, %edi            # stderr
	mov %rsp, %rsi
	mov $3, %edx            # three iovecs
	mov $20, %eax           # writev
	syscall
	mov $102, %edi          # the status of a stack the machine cannot give
	mov $231, %eax          # exit_group
	syscall
	hlt                     # unreachable — exit_group never returns
	.size _start, .-_start

	.section .rodata
.Lno_stack_head:
	.ascii "ck: the machine could not give the program its stack of "
.Lno_stack_head_end:
.Lno_stack_tail:
	.ascii " bytes\n"
.Lno_stack_tail_end:

	.text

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
