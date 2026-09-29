// The program. It never asks how big the file is; `Project::measured.myfile`
// tells it, and that number is a plex capacity like any literal. It never
// touches a descriptor either: its row names `effect File`, and FileSystem.ck
// is the provider that answers.
//
// The one thing it does not take on trust is that the file still has that
// size. `verify` answers before anything is read, and a stale manifest is
// refused instead of copied. Its answer is bound with `let` before the `match`:
// a provider may raise, and a scrutinee is an operand, not one of the three
// sanctioned positions (chapter 8).
//
// `Refusal` is this module's own and private: `Stale` is the program's verdict
// on the manifest, not something `File` can refuse. What `File` refuses with
// is `File::FileRefusal`, in File.ckh.

mod Program

data Refusal composes Error {
  Stale,
}

/// Named by `main` in project.ck.
fn start() -> Int effect File, Panic {
  let path = "myfile.md"::String<64>;

  let fresh: Bool = File::verify(path, Project::measured.myfile);
  match fresh {
    true  -> {
      let myfile = File::read(path, Project::measured.myfile);
      File::write("copy.md"::String<64>, myfile);
      0
    }
    false -> Panic::raise(Refusal::Stale,
      "myfile.md is not the size setup measured; the manifest is stale and the program will not guess, re-run setup")
  }
}
