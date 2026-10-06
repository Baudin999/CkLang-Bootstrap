// Floor.ck — the closed floor: every pure 1:1 machine emission, named.
//
// This is the whole floor. Each `fn` body is `intrinsic.<opcode>(args)` — one
// machine instruction (or one syscall), emitted verbatim, zero translation. The
// compiler knows exactly one rule: `intrinsic.<op>` → emit <op>. No per-op arm,
// no per-type arm, no signedness pick, no name→opcode table.
//
// THE FLOOR DEPENDS ON NOTHING. It is the root: it declares its own machine types
// (the scalar leaves + `usize`/`Region`/`Address`/`TickHandle`, in Floor.ckh) and
// names no unit above it. Everything else — Alloc, Types, Prelude, Operators, and
// the stdlib (Buffer, File, …) — depends on the floor; the floor depends on no
// one. The only non-floor names it may use are the two compiler-known atoms,
// `Unit`/`Nothing`.
//
// `intrinsic.*` may appear ONLY in this file (arch-test, plan_intrinsics §5.1).
// Everything else reaches the machine by calling `Floor.<fn>`. The prelude's
// trait impls choose WHICH leaf (a signed `Ord` impl calls `Floor.slt`, an
// unsigned one `Floor.ult`) — the compiler chooses nothing.
//
// The scalar leaves are bound to their concrete types with an ENUMERATED `where`
// — no `Integer`/`Float` marker trait, nothing added to the prelude; the list of
// legal types is spelled out. `Floor.iadd::String` is a compile error because
// String is not in the `where`. Verbose on purpose: every acceptable type is
// visible, and the floor itself is type-safe, not just confined. The `where`
// lists must cover every type Prelude.ck routes to a leaf (Char/Bool/bit reach
// the integer comparison/bitwise leaves) — the type-checker enforces the match.
//
// Signedness is a SPLIT OF LEAVES, not a tag the compiler reads. Ops that don't
// care (`iadd`, `ineg`, `ieq`) take the full int set; ops that do (divide,
// remainder, ordering, right-shift, extend) split signed vs unsigned, and the
// impl picks.
//
// NOT here: `size_of` (a compile-time type width, hard-resolved to an `iconst` —
// not a runtime emission), and `!` (no single instruction does logical-NOT; it
// is a `Not` trait impl in the prelude over `Floor.ieq`).
//
// Authored spec: repo-root `Floor.ck`. This is the loader-live copy; its
// divergences from the root (each honest, each owned by a named slice):
//   - header/impl pair: the machine types + bodyless public surface live in
//     Floor.ckh so `Floor::*` is callable cross-module (N5 privacy law).
//   - the `usize` spellings match the root: the `type usize = u64` alias is
//     transparent (the one generic alias law, ck_resolve::alloc_item —
//     slice_primitives), so `usize` IS the `u64` leaf everywhere.
//   (no divergence remains in the fn set: `fn tick` — the ONE sanctioned
//   non-1:1 grain — is declared here and in Floor.ckh exactly as the root
//   spells it, and its emission is `ck_codegen::tick` + `tick_drive`.)

mod Floor

// ── Integer arithmetic — signedness-agnostic, full int set (negate too). An
// answer past the type raises `IntegerBound::Overflow` (V5, Bounds.ck): the
// lowering tests the operands before the one instruction. `imul_mod` is the
// product modulo 2^size, a different operation with its own name, never
// refused: the one instruction alone (FNV-1a multiplies in that ring). ──
fn iadd<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 = intrinsic.iadd(a, b)
fn isub<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 = intrinsic.isub(a, b)
fn imul<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 = intrinsic.imul(a, b)
fn imul_mod<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 = intrinsic.imul_mod(a, b)
fn ineg<T>(a: T) -> T       where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 = intrinsic.ineg(a)

// ── Integer divide & remainder — signed/unsigned split. A zero divisor raises
// `IntegerBound::DivideByZero` (V5, Bounds.ck); so does nothing else but the
// signed `MIN / -1`, which is `Overflow`. ──
fn sdiv<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 = intrinsic.sdiv(a, b)
fn udiv<T>(a: T, b: T) -> T where T is u8 or byte or u16 or u32 or u64 = intrinsic.udiv(a, b)
fn srem<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 = intrinsic.srem(a, b)
fn urem<T>(a: T, b: T) -> T where T is u8 or byte or u16 or u32 or u64 = intrinsic.urem(a, b)

// ── Integer comparison — eq/ne sign-blind over every int-repr type; ordering
// split. The u-family also accepts Bool/bit (owner, 2026-07-23): a
// type-ACCEPTANCE widening of the same 1:1 leaf (false < true, 0 < 1 as
// unsigned words), never a new opcode. ──
fn ieq<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 or Char or Bool or bit = intrinsic.icmp_eq(a, b)
fn ine<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 or Char or Bool or bit = intrinsic.icmp_ne(a, b)
fn slt<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 = intrinsic.icmp_slt(a, b)
fn sle<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 = intrinsic.icmp_sle(a, b)
fn sgt<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 = intrinsic.icmp_sgt(a, b)
fn sge<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 = intrinsic.icmp_sge(a, b)
fn ult<T>(a: T, b: T) -> Bool where T is u8 or byte or u16 or u32 or u64 or Char or Bool or bit = intrinsic.icmp_ult(a, b)
fn ule<T>(a: T, b: T) -> Bool where T is u8 or byte or u16 or u32 or u64 or Char or Bool or bit = intrinsic.icmp_ule(a, b)
fn ugt<T>(a: T, b: T) -> Bool where T is u8 or byte or u16 or u32 or u64 or Char or Bool or bit = intrinsic.icmp_ugt(a, b)
fn uge<T>(a: T, b: T) -> Bool where T is u8 or byte or u16 or u32 or u64 or Char or Bool or bit = intrinsic.icmp_uge(a, b)

// ── Bitwise & shifts — sign-blind incl. bit; right-shift is the signedness split.
// A shift moves the bit pattern (bits past either end are gone, ruling R20); an
// amount outside `0..size` raises `IntegerBound::ShiftPastWidth` (V5, Bounds.ck). ──
fn band<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 or bit = intrinsic.band(a, b)
fn bor<T>(a: T, b: T)  -> T where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 or bit = intrinsic.bor(a, b)
fn bxor<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 or bit = intrinsic.bxor(a, b)
fn bnot<T>(a: T)       -> T where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 or bit = intrinsic.bnot(a)
fn ishl<T>(a: T, n: T) -> T where T is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 or bit = intrinsic.ishl(a, n)
fn sshr<T>(a: T, n: T) -> T where T is i8 or i16 or i32 or i64 = intrinsic.sshr(a, n)
fn ushr<T>(a: T, n: T) -> T where T is u8 or byte or u16 or u32 or u64 or bit = intrinsic.ushr(a, n)

// ── Width coercion — the `e::T` turbofish surface (values_02 §1b) lowers here.
// A conversion carries the value; one the target does not hold raises
// `IntegerBound::Overflow` (V5, Bounds.ck), and nothing keeps low bits. ──
fn ireduce<From, To>(x: From) -> To where From is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 and To is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 = intrinsic.ireduce(x)   // narrow: the value, which must fit
fn sextend<From, To>(x: From) -> To where From is i8 or i16 or i32 or i64 and To is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 = intrinsic.sextend(x)   // widen, signed source
fn uextend<From, To>(x: From) -> To where From is u8 or byte or u16 or u32 or u64 and To is i8 or i16 or i32 or i64 or u8 or byte or u16 or u32 or u64 = intrinsic.uextend(x)   // widen, unsigned source

// ── Float arithmetic & comparison — no signedness; f8/f16 share the f32 repr ──
fn fadd<F>(a: F, b: F) -> F   where F is f8 or f16 or f32 or f64 = intrinsic.fadd(a, b)
fn fsub<F>(a: F, b: F) -> F   where F is f8 or f16 or f32 or f64 = intrinsic.fsub(a, b)
fn fmul<F>(a: F, b: F) -> F   where F is f8 or f16 or f32 or f64 = intrinsic.fmul(a, b)
fn fdiv<F>(a: F, b: F) -> F   where F is f8 or f16 or f32 or f64 = intrinsic.fdiv(a, b)
fn fneg<F>(a: F) -> F         where F is f8 or f16 or f32 or f64 = intrinsic.fneg(a)
fn feq<F>(a: F, b: F) -> Bool where F is f8 or f16 or f32 or f64 = intrinsic.fcmp_eq(a, b)
fn fne<F>(a: F, b: F) -> Bool where F is f8 or f16 or f32 or f64 = intrinsic.fcmp_ne(a, b)
fn flt<F>(a: F, b: F) -> Bool where F is f8 or f16 or f32 or f64 = intrinsic.fcmp_lt(a, b)
fn fle<F>(a: F, b: F) -> Bool where F is f8 or f16 or f32 or f64 = intrinsic.fcmp_le(a, b)
fn fgt<F>(a: F, b: F) -> Bool where F is f8 or f16 or f32 or f64 = intrinsic.fcmp_gt(a, b)
fn fge<F>(a: F, b: F) -> Bool where F is f8 or f16 or f32 or f64 = intrinsic.fcmp_ge(a, b)

// ── Cross-class conversion — signed int → float (the ruled int→float law) ──
// The target `To` is the FIRST turbofish (the `load::<T>` reading order); a
// `Convert<i8, f32>` impl (Prelude) calls `Floor::fcvt_from_sint::<f32, i8>(x)`.
// Conversion is EXPLICIT (a Convert trait), never a coercion — cross-class `::T`
// stays refused (values_02 §3).
fn fcvt_from_sint<To, From>(x: From) -> To where From is i8 or i16 or i32 or i64 and To is f8 or f16 or f32 or f64 = intrinsic.fcvt_from_sint(x)

// ── Memory machine-ops — genuinely polymorphic over any value type (no `where`) ──
// The region is offsets, never addresses (values_02 §4).
fn address_at(base: Region, offset: usize) -> Address = intrinsic.iadd(base.offset, offset)
fn load<T>(at: Address) -> T                          = intrinsic.load(at)
fn store<T>(at: Address, value: T) -> Unit            = intrinsic.store(at, value)

// ── Control machine-op — the indirect call (one `call_indirect`, verbatim) ──
// `f` is a function-pointer WORD: the address of an emitted function. A pointer
// carries no signature at run time, so the callee's shape is DECLARED at the
// call site, and the declaration is the whole contract.
//
// THE LAW (owner ruling #32, 2026-08-13 — LC8): one instruction, signature
// declared per call site by the producing pass, still zero translation. A
// signature is a declaration ABOUT the call, not an operation added to it, so
// a real signature is still exactly one machine instruction and the 1:1 floor
// law holds untouched.
//
// This leaf declares the narrowest one, read off its OWN signature exactly as
// `load<T>` reads its width off `T`: no operand past the callee word, `Unit`
// result, hence a `() -> ()` callee. Codegen used to conjure that empty
// signature at the emit site instead — the value was right and the mechanism
// was dishonest (a byte-constant in signature clothing, DET-4's family), and a
// producer wanting a wider callee had nowhere to say so. It now goes through
// the same declared emit the `CallIndirect` node uses.
//
// Widening is therefore producer-side only: a pass that needs arguments or a
// returned value emits `CallIndirect` carrying its own `IndirectSig` and does
// not touch this leaf. The CkLang SURFACE for function values is still LC8's
// closure conversion, and is not this declaration.
fn call_indirect(f: Address) -> Unit = intrinsic.call_indirect(f)

// ── Syscalls — the per-OS NUMBER stays in ck_codegen::resolution::syscall_spec ──
// A syscall's pointer arg is a `Region` (an offset); codegen rebases it base+offset
// by the SAME uniform ABI-marshalling law for every syscall, never a per-name arm —
// so the leaf stays 1:1 in what it *emits* (the syscall) and the rebase is generic.
// The `String`-typed conveniences (`write`/`openat` over a `String`) are NOT floor
// leaves: splatting a `String`'s (position, len) is >1 op — it is CkLang over these
// byte-level leaves, written in the String slice (plan_values_02 §5), like Concat.
// `mmap`/`munmap` are the RAW 1:1 leaves — `mmap` returns one word, the base
// ADDRESS; each emits exactly one syscall, verbatim. The `Region`-building wrapper
// (`os_acquire(bytes) -> Region = Region { offset: Floor::mmap(bytes), size: bytes }`) is NOT a floor
// leaf — pairing the address with the known size is allocator logic, one tier up in
// the CkLang region library (Alloc.ck), like `write`/`openat` over a `String`.
fn mmap(bytes: usize) -> usize                            = intrinsic.mmap(bytes)
fn munmap(base: usize, bytes: usize) -> Unit              = intrinsic.munmap(base, bytes)
fn write_bytes(fd: i64, buf: Region, len: i64) -> Unit    = intrinsic.write(fd, buf, len)
// `openat`'s `path` is a `String` (its `(position, len)` pair): the OpenAt
// marshal takes the content pointer and drops the length (the kernel reads a
// NUL-terminated C string, the trailing NUL riding in the source literal). The
// caller passes a String literal directly — the `String`-region convenience
// (splatting into a fenced region) is the deferred prelude/String slice (gap_selfhost T13).
fn openat(dirfd: i64, path: String, flags: i64, mode: i64) -> i64 = intrinsic.openat(dirfd, path, flags, mode)
fn close(fd: i64) -> i64                                  = intrinsic.close(fd)
fn clock_gettime(clock_id: i64, out: Region) -> i64       = intrinsic.clock_gettime(clock_id, out)
fn nanosleep(req: Region, rem: i64) -> i64                = intrinsic.nanosleep(req, rem)
// ── IO widening (owner decision, 2026-07-19): file read + the socket family ──
// Every pointer-taking arg is a `Region` — it marshals as ONE word (its base
// address, frame word 0) via the generic `emit_syscall_arg` rebase, so all ten
// fit the fixed 6-arg trampoline and the generic `PassThrough` marshal.
fn read_bytes(fd: i64, buf: Region, len: i64) -> i64        = intrinsic.read(fd, buf, len)
fn socket(domain: i64, stype: i64, protocol: i64) -> i64    = intrinsic.socket(domain, stype, protocol)
fn bind(fd: i64, addr: Region, addrlen: i64) -> i64         = intrinsic.bind(fd, addr, addrlen)
fn connect(fd: i64, addr: Region, addrlen: i64) -> i64      = intrinsic.connect(fd, addr, addrlen)
fn listen(fd: i64, backlog: i64) -> i64                     = intrinsic.listen(fd, backlog)
fn accept4(fd: i64, addr: Region, addrlen: Region, flags: i64) -> i64 = intrinsic.accept4(fd, addr, addrlen, flags)
fn getsockname(fd: i64, addr: Region, addrlen: Region) -> i64 = intrinsic.getsockname(fd, addr, addrlen)
fn setsockopt(fd: i64, level: i64, optname: i64, optval: Region, optlen: i64) -> i64 = intrinsic.setsockopt(fd, level, optname, optval, optlen)
fn sendto(fd: i64, buf: Region, len: i64, flags: i64, addr: Region, addrlen: i64) -> i64 = intrinsic.sendto(fd, buf, len, flags, addr, addrlen)
fn recvfrom(fd: i64, buf: Region, len: i64, flags: i64, addr: Region, addrlen: Region) -> i64 = intrinsic.recvfrom(fd, buf, len, flags, addr, addrlen)
// `lseek(fd, 0, 2)` (SEEK_END) answers a regular file's size in bytes — the one
// question no other leaf can answer without a buffer and a loop bound that IS
// the unknown size. Three integers in, one out: `PassThrough`.
fn lseek(fd: i64, offset: i64, whence: i64) -> i64          = intrinsic.lseek(fd, offset, whence)

// ── The one sanctioned non-1:1 grain — the recurring tick (setInterval / Timer.Start) ──
// NOT a machine emission, and NOT a loop the program runs. It REGISTERS `handler`
// to fire every `interval` nanoseconds, indefinitely, and RETURNS IMMEDIATELY.
// That "indefinitely" is the single unboundedness the surface deliberately cannot
// spell: every CkLang loop carries a declared bound (`while<N>`, `rec<N>`), so
// anything that must run forever is a handler on a tick, not a loop.
//
// `handler` is INLINED at the registration site: the compiler numbers the
// registration SITES, and the one program-wide recurrence dispatches each due
// entry by its static site tag to a DIRECT call — never a stored function
// pointer (the no-fn-pointer lock, plan_actor §5). The handler's captures ride
// as ordinary arguments — `cell` (the Region it reads and writes) and `id` —
// the closure destructured into data. `Fn(Region, Int) -> Int` is a
// COMPILE-TIME-ONLY type: `ck_types::arena_size` classifies `Ty::Fn` as
// `unsizable(.., UnboundedReason::Opaque)`, so it has no runtime representation
// and cannot be given a frame slot — a record field of function type is refused
// at lowering (`tests/capability/fn_type_as_record_field.cktest`). That is what
// makes naming the handler with one SAFE: there is no word a program could park
// a function in, so the no-fn-pointer lock cannot be evaded by storing it.
//
// The recurrence runs after `fn main` returns: it parks (`nanosleep`) until the
// earliest due instant — NOTHING SPINS — fires every due entry once and
// re-anchors it to `now + interval` (the coalesce law,
// `docs/decisions/decisions-scheduler-model.md`), and ends when no registration
// is active. THE PROGRAM'S EXIT CODE IS ITS LAST VALUE: `fn main`'s tail,
// superseded by each handler's return value as it fires.
//
// `interval` is raw NANOSECONDS (an `i64`) — the floor names its own widths, never
// a `TimeSpan` (that is Types.ck, one tier up). The returned `TickHandle` IS the
// address of the registration's `active` word, so teardown is ordinary CkLang over
// the memory leaves the floor already has and needs NO second grain: `Tick::stop(h)`
// stores 0 through it. A registration is stopped in a `defer` — the tick lifecycle
// law (owner, 2026-07-03), which runs on both normal and crash exit.
fn tick(handler: Fn(Region, Int) -> Int, cell: Region, id: Int, interval: i64) -> TickHandle = intrinsic.tick(handler, cell, id, interval)
