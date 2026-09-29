// The manifest: two roots, and below the fence the one number the program
// is compiled against.
//
// Reading a file is not deterministic: the file can be any size, or absent.
// So the nondeterministic half runs at BUILD time, in `init`, and ends as a
// const. `main` is then compiled against that const exactly as it would be
// against a literal, and re-checks it when it runs. The arrow runs one way:
//
//     myfile.md  ──▶  Setup::measure  ──▶  measured.myfile  ──▶  Program::start

mod Project

const name: String = "reading_files"
const deps: List<String> = []

// ── the two roots ─────────────────────────────────────────────────────────
//
// Two ordinary functions. `init` runs at build time and its answer is written
// below the fence; `main` is the program.

init Setup::measure
main Program::start

// ── the shape of what init returns ────────────────────────────────────────
//
// `init X::f` type-checks when `f : () -> Sizes`. The build runs it, gets a
// `Sizes`, and compares it by value with the fenced one below.

record Sizes {
  myfile: Size,     // bytes in myfile.md; a plex bound, so a `Size`
}

// ═══════════════════════════════════════════════════════════════════════════
//  MEASURED BY INIT — do not edit below this fence.
//
//  `ckc` re-measures on build and refuses if a number here disagrees with the
//  file. Until `init` runs in the bootstrap, this number is HAND-MEASURED
//  (`wc -c < myfile.md`), which is the thing this fence exists to abolish.
// ═══════════════════════════════════════════════════════════════════════════

const measured: Sizes = Sizes {
  myfile: 68,
}
