// Memory — impl: the irreducible intrinsics. Public surface + prose in
// Memory.ckh. Each body is `= intrinsic` — codegen lowers the call 1:1 to a
// Cranelift instruction or one OS call (the trusted floor; `grep intrinsic`
// enumerates it). The lowering target is not named in source — it lives in the
// compiler's closed floor registry (ck_resolve), swappable under self-hosting.

mod Memory

fn os_acquire(bytes: usize) -> Region = intrinsic

fn os_release(region: Region, bytes: usize) -> Unit = intrinsic

fn size_of<T>() -> usize = intrinsic

fn handle_at<T>(base: Region, byte_offset: usize) -> Handle<T> = intrinsic

fn load<T>(at: Handle<T>) -> T = intrinsic

fn store<T>(at: Handle<T>, value: T) -> Unit = intrinsic
