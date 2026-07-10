// Floor.ck — the closed floor: every pure 1:1 machine emission, named.
//
// This is the whole floor. Each `fn` body is `intrinsic.<opcode>(args)` — one
// machine instruction (or one syscall), emitted verbatim, zero translation. The
// compiler knows exactly one rule: `intrinsic.<op>` → emit <op>. No per-op arm,
// no per-type arm, no signedness pick, no name→opcode table.
//
// `intrinsic.*` may appear ONLY in this file (arch-test, plan_intrinsics §5.1).
// Everything else reaches the machine by calling `Floor.<fn>`. The prelude's
// trait impls choose WHICH leaf (a signed `Ord` impl calls `Floor.slt`, an
// unsigned one `Floor.ult`) — the compiler chooses nothing.
//
// The scalar leaves are bound to their concrete types with an ENUMERATED `where`
// — no `Integer`/`Float` marker trait, nothing added to the prelude; the list of
// legal types is spelled out. `Floor.iadd::<String>` is a compile error because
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
// Target-state: the `intrinsic.<op>` surface and this unified module land in the
// intrinsics slice (plan.md slice 1). Until then this is the canonical spec.

mod Floor

// ── Integer arithmetic — signedness-agnostic, full int set (negate too) ──
fn iadd<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 = intrinsic.iadd(a, b)
fn isub<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 = intrinsic.isub(a, b)
fn imul<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 = intrinsic.imul(a, b)
fn ineg<T>(a: T) -> T       where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 = intrinsic.ineg(a)

// ── Integer divide & remainder — signed/unsigned split ──
fn sdiv<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 = intrinsic.sdiv(a, b)
fn udiv<T>(a: T, b: T) -> T where T is u8 or u16 or u32 or u64 = intrinsic.udiv(a, b)
fn srem<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 = intrinsic.srem(a, b)
fn urem<T>(a: T, b: T) -> T where T is u8 or u16 or u32 or u64 = intrinsic.urem(a, b)

// ── Integer comparison — eq/ne sign-blind over every int-repr type; ordering split ──
fn ieq<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or Char or Bool or bit = intrinsic.icmp_eq(a, b)
fn ine<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or Char or Bool or bit = intrinsic.icmp_ne(a, b)
fn slt<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 = intrinsic.icmp_slt(a, b)
fn sle<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 = intrinsic.icmp_sle(a, b)
fn sgt<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 = intrinsic.icmp_sgt(a, b)
fn sge<T>(a: T, b: T) -> Bool where T is i8 or i16 or i32 or i64 = intrinsic.icmp_sge(a, b)
fn ult<T>(a: T, b: T) -> Bool where T is u8 or u16 or u32 or u64 or Char = intrinsic.icmp_ult(a, b)
fn ule<T>(a: T, b: T) -> Bool where T is u8 or u16 or u32 or u64 or Char = intrinsic.icmp_ule(a, b)
fn ugt<T>(a: T, b: T) -> Bool where T is u8 or u16 or u32 or u64 or Char = intrinsic.icmp_ugt(a, b)
fn uge<T>(a: T, b: T) -> Bool where T is u8 or u16 or u32 or u64 or Char = intrinsic.icmp_uge(a, b)

// ── Bitwise & shifts — sign-blind incl. bit; right-shift is the signedness split ──
fn band<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or bit = intrinsic.band(a, b)
fn bor<T>(a: T, b: T)  -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or bit = intrinsic.bor(a, b)
fn bxor<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or bit = intrinsic.bxor(a, b)
fn bnot<T>(a: T)       -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or bit = intrinsic.bnot(a)
fn ishl<T>(a: T, n: T) -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or bit = intrinsic.ishl(a, n)
fn sshr<T>(a: T, n: T) -> T where T is i8 or i16 or i32 or i64 = intrinsic.sshr(a, n)
fn ushr<T>(a: T, n: T) -> T where T is u8 or u16 or u32 or u64 or bit = intrinsic.ushr(a, n)

// ── Width coercion — the `e::T` turbofish surface (values_02 §1b) lowers here ──
fn ireduce<From, To>(x: From) -> To where From is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 and To is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 = intrinsic.ireduce(x)   // narrow: low bits
fn sextend<From, To>(x: From) -> To where From is i8 or i16 or i32 or i64 and To is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 = intrinsic.sextend(x)   // widen, signed source
fn uextend<From, To>(x: From) -> To where From is u8 or u16 or u32 or u64 and To is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 = intrinsic.uextend(x)   // widen, unsigned source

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

// ── Memory machine-ops — genuinely polymorphic over any value type (no `where`) ──
// The region is offsets, never addresses (values_02 §4).
fn handle_at<T>(base: Region, offset: usize) -> Handle<T> = intrinsic.iadd(base, offset)
fn load<T>(at: Handle<T>) -> T                            = intrinsic.load(at)
fn store<T>(at: Handle<T>, value: T) -> Unit              = intrinsic.store(at, value)

// ── Syscalls — the per-OS NUMBER stays in ck_codegen::resolution::syscall_spec ──
// A syscall's pointer arg is a `Region` (an offset); codegen rebases it base+offset
// by the SAME uniform ABI-marshalling law for every syscall, never a per-name arm —
// so the leaf stays 1:1 in what it *emits* (the syscall) and the rebase is generic.
// The `String`-typed conveniences (`write`/`openat` over a `String`) are NOT floor
// leaves: splatting a `String`'s (position, len) is >1 op — it is CkLang over these
// byte-level leaves, written in the String slice (plan_values_02 §5), like Concat.
fn os_acquire(bytes: usize) -> Region                     = intrinsic.mmap(bytes)
fn os_release(region: Region, bytes: usize) -> Unit       = intrinsic.munmap(region, bytes)
fn write_bytes(fd: Int, buf: Region, len: Int) -> Unit    = intrinsic.write(fd, buf, len)
fn openat(dirfd: Int, path: Region, flags: Int, mode: Int) -> Int = intrinsic.openat(dirfd, path, flags, mode)
fn close(fd: Int) -> Int                                  = intrinsic.close(fd)
fn clock_gettime(clock_id: Int, out: Region) -> Int       = intrinsic.clock_gettime(clock_id, out)
fn nanosleep(req: Region, rem: Int) -> Int                = intrinsic.nanosleep(req, rem)

// ── The one sanctioned non-1:1 grain — the recurring tick (setInterval / Timer.Start) ──
// NOT a machine emission, and NOT a loop the program runs. It REGISTERS `handler`
// to fire every `interval`, indefinitely. That "indefinitely" is the single
// unboundedness the surface deliberately cannot spell: every CkLang loop carries a
// declared bound (`while<N>`, `rec<N>` — the bounded-everything lock), so anything
// that must run forever is not a loop, it is a handler on a tick.
//
// The program registers and returns; the runtime fires `handler` on each tick.
// `handler` is inlined/cloned at the registration site — not a stored function
// pointer — so the no-fn-pointer lock holds. Returns a `TickHandle` for `defer`
// teardown (deregister on both normal and crash exit). `Clock::tick(...)` is the
// surface over this leaf. The lone exception; no second grain is ever added.
fn tick(handler, interval) -> TickHandle = intrinsic.tick(handler, interval)
