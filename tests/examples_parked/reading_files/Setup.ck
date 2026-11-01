// Setup — asks the filesystem how big `myfile.md` is and answers one
// `Project::Sizes`. `init` in project.ck names it, so it runs at build time
// and the build writes its answer below the fence.
//
// Nothing it says is believed. `File::verify` re-checks the number against the
// file, both directions, every time the program runs.

mod Setup

/// Named by `init` in project.ck. Nullary, because the file it measures is
/// named here and nowhere else. The size is bound before the record is built:
/// the provider may raise, and a field initializer is an operand (chapter 8).
fn measure() effect File -> Project::Sizes {
  let myfile: Int = File::size("myfile.md"::String<64>);
  Project::Sizes { myfile: (myfile)::Size }
}
