// Floor.ck — impl: the closed floor's machine emissions. Public surface + the
// floor's own machine types live in Floor.ckh. Each body is
// `= intrinsic.<opcode>(args)` — ONE machine instruction (or one syscall),
// emitted verbatim, zero translation (`grep intrinsic` enumerates the floor).
// The compiler knows exactly one rule: `intrinsic.<op>` → emit <op>.
//
// Authored spec: repo-root `Floor.ck`. This is the loader-live copy;
// `fn tick` is omitted from the live floor until the actors slice lands.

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

// ── Integer comparison — eq/ne sign-blind; ordering split ──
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

// ── Bitwise & shifts — sign-blind incl. bit; right-shift is the split ──
fn band<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or bit = intrinsic.band(a, b)
fn bor<T>(a: T, b: T)  -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or bit = intrinsic.bor(a, b)
fn bxor<T>(a: T, b: T) -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or bit = intrinsic.bxor(a, b)
fn bnot<T>(a: T)       -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or bit = intrinsic.bnot(a)
fn ishl<T>(a: T, n: T) -> T where T is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 or bit = intrinsic.ishl(a, n)
fn sshr<T>(a: T, n: T) -> T where T is i8 or i16 or i32 or i64 = intrinsic.sshr(a, n)
fn ushr<T>(a: T, n: T) -> T where T is u8 or u16 or u32 or u64 or bit = intrinsic.ushr(a, n)

// ── Width coercion ──
fn ireduce<From, To>(x: From) -> To where From is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 and To is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 = intrinsic.ireduce(x)
fn sextend<From, To>(x: From) -> To where From is i8 or i16 or i32 or i64 and To is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 = intrinsic.sextend(x)
fn uextend<From, To>(x: From) -> To where From is u8 or u16 or u32 or u64 and To is i8 or i16 or i32 or i64 or u8 or u16 or u32 or u64 = intrinsic.uextend(x)

// ── Float arithmetic & comparison ──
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

// ── Memory machine-ops — the region is offsets, never addresses ──
fn handle_at(base: Region, offset: usize) -> Handle = intrinsic.iadd(base.offset, offset)
fn load<T>(at: Handle) -> T                          = intrinsic.load(at)
fn store<T>(at: Handle, value: T) -> Unit            = intrinsic.store(at, value)

// ── Syscalls — the per-OS number stays in ck_codegen::resolution::syscall_spec ──
fn mmap(bytes: usize) -> usize                            = intrinsic.mmap(bytes)
fn munmap(base: usize, bytes: usize) -> Unit             = intrinsic.munmap(base, bytes)
fn write_bytes(fd: i64, buf: Region, len: i64) -> Unit   = intrinsic.write(fd, buf, len)
fn openat(dirfd: i64, path: Region, flags: i64, mode: i64) -> i64 = intrinsic.openat(dirfd, path, flags, mode)
fn close(fd: i64) -> i64                                  = intrinsic.close(fd)
fn clock_gettime(clock_id: i64, out: Region) -> i64      = intrinsic.clock_gettime(clock_id, out)
fn nanosleep(req: Region, rem: i64) -> i64               = intrinsic.nanosleep(req, rem)

// tick: pending Function<Ret> (actors slice, deferred) — omitted from the live floor until then
// fn tick(handler, interval: i64) -> TickHandle = intrinsic.tick(handler, interval)
