// freestanding_main — the pinned FS1 Milestone-1 program (stdlib.md §7).
//
// The smallest vertical that proves the whole no-libc/no-std mechanism: a bare
// `-> Unit` `fn main` with an empty body. It compiles to a freestanding static
// ELF — no libc, no Rust std, no `ck_rt` — whose `_start` (from the hand-asm crt
// `crt/ck_start.s`) calls the emitted `ck_entry`, which returns 0, and `_start`
// exits via a compiler-driven `exit_group` syscall. No stdout, no meta, no
// allocation: pure _start -> return -> exit. Gated by
// `ck_driver/tests/freestanding_main_run.rs`.
//
// (The module is `Main` to match the corpus `Main.ck` file-name rule; §7 writes
// it `mod main` illustratively — the load-bearing part is the empty `fn main`.)

mod Main

fn main() -> Unit {}
