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

const name: String = "reading_files";
const deps: List<String> = [];

// ── the two roots ─────────────────────────────────────────────────────────
//
// Two ordinary functions, named in the project's `config` block and typed by
// the stdlib's `record Config`. `init` runs at build time and its answer is
// written below the fence; `main` is the program. A `config.{env}.ck` may
// override either key.

config {
  init: Setup::measure,
  main: Program::start,
}

// ── the shape of what init returns ────────────────────────────────────────
//
// `init: X::f` type-checks when `f : Fn() -> Sizes`. The build runs it and writes
// the `Sizes` it returns below the fence (chapter 12).

record Sizes {
  myfile: Size,     // bytes in myfile.md; a plex bound, so a `Size`
}

// ── the fence ─────────────────────────────────────────────────────────────
//
// `ckc build` runs `Setup::measure` in this directory and writes the `Sizes`
// it returns below the marker line as `const measured`. Nobody measures by
// hand: grow `myfile.md`, rebuild, and the number below follows the file.
// Everything above the marker is ours; the build rewrites only what is below.

// ═══ written by the build: do not edit below this fence ═══

const measured: Sizes = Sizes {
  myfile: 68,
};
