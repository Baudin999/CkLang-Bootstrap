// BootEntry — the entry shell for an app that has its OWN `fn main`
// (owner ruling #34, 2026-08-13).
//
// > Bootstrap.ck starts them under the root Supervisor before entry, for EVERY
// > app shape; entry (fn main or actor topology) is an entry, not a topology
// > class.
//
// `Bootstrap.ck` is the shell for an actor topology: it starts the Supervisor,
// boots the declared instances, and runs the entry ACTOR's lifecycle. This is
// its twin for the other entry shape — an app whose entry is a free `fn main`.
// The two differ only in the tail: there is no entry actor here, so there is no
// actor lifecycle to frame with `Meta::spawned` / `Meta::despawned`. Everything
// before the tail is the same two lines, and deliberately so — the boot is not
// a property of the entry's shape.
//
// WHY A SHELL AT ALL, for an app that already has a `fn main`. Before this, the
// app's own `fn main` did not merely win the entry — it REPLACED the shell, so
// there was no boot phase to hang a declared instance on, and a `fn main` app
// silently ignored its whole roster (the defect
// `program_boot_does_not_reach_a_fn_main_entry` pinned). The fix is the one the
// ruling names: the app's `fn main` becomes something the shell CALLS rather
// than something that replaces it. `Program::entry()` is that call —
// `ck_load::desugar::boot` replaces it with a plain `Mod::main()` naming
// whichever app module declares the entry.
//
// OPT-IN, UNCHANGED. This shell is selected only when the program declares at
// least one instance. An app with no `Program.ck` (or one declaring nothing)
// keeps its own `fn main` as the entry, exactly as before — so every existing
// program is byte-identical, which is what the 37 committed sizes pins check.
// Both sites here self-delete when they have nothing to say, so this page also
// compiles in the stdlib-only closure, where there is no app to supply either.

// THIS ROOT'S COPY RETURNS THE ENTRY'S CODE (`src/cklang/stdlib`, 2026-08-17).
// The shell CALLS the app's `fn main` instead of being replaced by it — and an
// entry whose exit code the shell then DISCARDS is a truncation, which Law 4
// forbids in both directions. `ckc.ck` is the program that makes it visible:
// its `fn main` answers 64 (source past the envelope), 65 (no input), 61..63+
// (the compile's own verdict) or 0, and `corpus-selfhost.sh` reads exactly that
// number. With the code dropped, every refusal would report success. So the
// shell hands the entry's own Int back, and `program_boot_shell_returns_the_
// entrys_exit_code` is the probe that pinned it (64 in, 64 out).
//
// `Program::entry()`'s result is BOUND before it is returned: the call in tail
// position does not lower (`unsupported Floor IR form`, probed 2026-08-17), and
// the manifest annotation is what gives the size walk the frame slot's type.

mod BootEntry

fn main() -> Int {
  let sup: ActorRef<Supervisor::Supervisor> = Actor::start::<Supervisor::Supervisor>();
  Program::boot(sup.id);
  let v: Int = Program::entry();
  v
}
