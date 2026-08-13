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

mod BootEntry

fn main() -> Unit {
  let sup: ActorRef<Supervisor::Supervisor> = Actor::start::<Supervisor::Supervisor>();
  Program::boot(sup.id);
  Program::entry();
}
