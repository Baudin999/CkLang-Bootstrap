//! The program's entry: `config`'s `main`, else `Main::main` (owner rulings,
//! 2026-09-29). The refusals that guard it (E0614, E0608, E0763) are the
//! driver's (`ck_driver::compile::entry_abi`); the loader needs the entry
//! itself, because the boot shell's hand-off is expanded here.
//!
//! The entry decides an app's SHAPE, and ruling #34 is that the shape does not
//! decide whether the boot runs: "entry (fn main or actor topology) is an
//! entry, not a topology class." So the shell that boots a program with an
//! entry fn hands off to exactly this fn. An actor app with neither is the
//! other shape, entered by `Bootstrap.ck` spawning `Main::Main`.

use ck_syntax::{DeclHead, SyntaxNode, child_nodes, written_text};

use super::{Ctx, LoadedFile, LoadedKind};

impl Ctx<'_> {
    /// The app's entry `(module, fn, answers Int)`: the fn `config`'s `main`
    /// names, else `Main::main`. `None` when that fn is not declared on an
    /// app-owned impl page (a named but missing fn is the driver's E0610).
    pub(super) fn app_entry(&self) -> Option<(String, String, bool)> {
        let (module, func) = match self.main.as_deref() {
            Some([module, func]) => (module.as_str(), func.as_str()),
            Some(_) => return None, // not `Module::fn`: E0612, the driver's.
            None => ("Main", "main"),
        };
        self.app_pages()
            .filter(|f| f.module_name() == Some(module))
            .find_map(|f| answers_int(&f.tree, &f.src, func))
            .map(|int| (module.to_owned(), func.to_owned(), int))
    }

    /// App-owned impl pages, never an expanded entry shell: the stdlib's
    /// shells declare `fn main` too, and a shell handing off to another shell
    /// is a loop, not an entry.
    fn app_pages(&self) -> impl Iterator<Item = &LoadedFile> {
        let root = self.app_root.clone();
        self.files.iter().filter(move |f| {
            matches!(f.kind, LoadedKind::Module { is_header: false })
                && root.as_ref().is_some_and(|r| f.path.starts_with(r))
                && !f.entry_shell
        })
    }
}

/// Whether `tree`'s top-level `fn <name>` answers `Int`, if it declares one.
fn answers_int(tree: &SyntaxNode, src: &str, name: &str) -> Option<bool> {
    child_nodes(tree).find_map(|n| match DeclHead::from_node(n) {
        Some(DeclHead::Fn(f)) if f.name().is_some_and(|t| t.text(src) == name) => {
            Some(matches!(f.return_type(), Some(t) if written_text(t.node(), src) == "Int"))
        }
        _ => None,
    })
}
