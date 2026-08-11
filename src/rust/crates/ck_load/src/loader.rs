//! The on-disk loader — slices L1 (root & manifest), L2 (discovery &
//! pairing), and L6 (stdlib unit injection).
//!
//! [`load_project`] turns a project root into a [`LoadedProject`]: the parsed
//! files of the whole dependency closure, each tagged with the [`FileId`] its
//! spans index, plus the structural diagnostics found while assembling them.
//! Its output is exactly what `ck_resolve::link_project` consumes — the loader
//! discovers and parses, the linker assembles (`docs/impl/module-system/`).
//!
//! What it does, reading every byte through the [`FileSystem`](crate::FileSystem) trait:
//!
//! - **L1.** [`find_root`] walks up to the directory holding `project.ck`; the
//!   manifest is parsed for `name` + local-path `deps`; each dependency is
//!   loaded recursively, forming the closure. A dependency whose source is
//!   absent is **E0604**; a visited-set keeps a dependency diamond (or cycle)
//!   from loading a unit twice.
//! - **L2.** Each unit's modules are discovered in `<root>/src` (preferred) or
//!   `<root>` (fallback), excluding the manifest and `config*.ck`; `.ckh`/`.ck`
//!   files pair by stem. A filename that disagrees with its `mod Name` line is
//!   **E0603**; a header that declares functions but has no impl file is
//!   **E0404**.
//! - **L6.** When the caller supplies a `stdlib` root, it is loaded *first*, as
//!   an implicit always-present unit pouring its modules into the same closure
//!   (`Ctx.files` / `visited`) the project and its deps use — **not** a manifest
//!   `dep` (the stdlib carries no package prefix and is never declared per-app).
//!   This is what makes the floor refs (`Floor::*`/`Alloc::*`, `Panic`,
//!   `OutOfMemory`) cross-module-resolve and lets the builtin `Assert` effect
//!   come *from* `Assert.ck`. The injection is just another `load_unit` call;
//!   no new discovery or linking code.
//!
//! v0 boundaries (point and stop): discovery is **flat** — nested directories
//! are not walked into module paths (`Net::Tcp` awaits the qualified-name
//! slice), only crossed via the manifest as separate units; **package
//! acquisition** is deferred (`docs/modules.md`). The stdlib *path* is a caller
//! input (the corpus harness passes `tests/corpus/stdlib/`, the production
//! driver the bundled location); where that bundled location resolves to is the
//! one piece L6 leaves open. A lone `.ck` (no header) is legal — it has no
//! public surface, every declaration private, exactly the linker's lone-impl
//! behavior.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use ck_diag::Diagnostic;
use ck_lex::{LiteralMatcher, TypedLiteral, lex, lex_with_matcher};
use ck_parser::parse;
use ck_span::{FileId, Span};
use ck_syntax::{DeclHead, ModuleHeader, SyntaxNode, child_nodes};

use crate::FileSystem;
use crate::manifest::{self, Manifest};

/// What a loaded file is. A `project.ck` is the unit's [`Manifest`](LoadedKind::Manifest);
/// every discovered module file is a [`Module`](LoadedKind::Module), public
/// header (`.ckh`) or private impl (`.ck`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadedKind {
    /// The unit's `project.ck` manifest (not a module; not linked).
    Manifest,
    /// A module source file. `is_header` distinguishes `.ckh` from `.ck`.
    Module { is_header: bool },
}

/// One parsed file in the loaded closure. Files are stored in [`FileId`] order
/// (`files[i].file == FileId(i)`), so a diagnostic's span resolves to its path
/// via [`LoadedProject::path_of`].
#[derive(Debug, Clone)]
pub struct LoadedFile {
    pub file: FileId,
    pub path: PathBuf,
    pub src: String,
    /// The parsed CST, **shared** rather than owned: a tree is written once at
    /// ingest and never mutated afterwards, so every later stage borrows it
    /// (`&f.tree` deref-coerces to `&SyntaxNode` at every call site). The
    /// [`Arc`] is what makes [`LoadedProject::clone`] a refcount bump instead
    /// of a recursive deep copy of every node in the closure — the clone is on
    /// the hot path of the stdlib-artifact memo, where the deep copy measured
    /// ~2 ms per handout.
    pub tree: Arc<SyntaxNode>,
    pub kind: LoadedKind,
    /// The exotic literals the injected [`LiteralMatcher`] claimed in this file
    /// (`plan_literals` §5), span-keyed to their claim. Empty unless this file
    /// was loaded through [`load_project_with_matcher`] AND lies under the app
    /// root; the driver reads it to resolve each claim to a `TypeId`.
    pub typed_literals: Vec<TypedLiteral>,
    /// The `actor`s this file declared before the §2a load-time desugar
    /// replaced each with its record + trait-impl expansion
    /// (`crate::desugar_actors`) — each entry is the desugared record's name.
    /// The driver's entry choice and the `--mem` sizing read this: the
    /// "is/what is the actor?" probe is keyword-driven (the `actor` keyword is
    /// how the compiler knows the boundary, `plan_actor_state.md` §2a), and
    /// the desugared tree no longer carries the keyword.
    pub actors: Vec<String>,
    /// The generated `Actor::start` region seats (`crate::desugar::RegionSeat`)
    /// — byte ranges into THIS file's (desugared) `src`.
    pub seats: Vec<crate::desugar::RegionSeat>,
    /// The generated arg-0-base release marks (`crate::desugar::ReleaseSeat`).
    pub releases: Vec<crate::desugar::ReleaseSeat>,
    /// The generated checker-visible type seats (`crate::desugar::TypeSeat`).
    pub type_seats: Vec<crate::desugar::TypeSeat>,
    /// The generated block-sizing width seats (`crate::desugar::WidthSeat`).
    pub width_seats: Vec<crate::desugar::WidthSeat>,
    /// One row per `receive` slot — the mailbox the §2a expansion reserved
    /// (`crate::desugar::MailboxSpec`); sizing folds these, so the emitted text
    /// and the reported number read one `concurrency N`.
    pub mailboxes: Vec<crate::desugar::MailboxSpec>,
    /// Which of [`src`](Self::src) the §2a expansion wrote, and which of that
    /// the author had written (`crate::desugar::Expansions`). Empty for a page
    /// the desugar left alone.
    pub expansions: crate::desugar::Expansions,
    /// This file's lex/parse diagnostics, retained from the ingest that
    /// produced [`tree`](Self::tree).
    ///
    /// The loader does **not** fold these into its own
    /// [`LoadedProject::diagnostics`] — its contract is the structural L1/L2
    /// checks, and a `.ckh` header's bodyless `fn` signatures parse-error by
    /// design. They are kept per file so a caller that *does* want the parser's
    /// surface (the app-owned reconcile) reads them here instead of re-parsing.
    pub parse_diagnostics: Vec<Diagnostic>,
}

impl LoadedFile {
    /// This file's declared `mod Name`, or `None` if its header is missing.
    /// Borrows from [`src`](Self::src), the text its `tree` indexes into.
    #[must_use]
    pub fn module_name(&self) -> Option<&str> {
        let header = child_nodes(&self.tree).find_map(ModuleHeader::from_node)?;
        Some(header.name()?.text(&self.src))
    }
}

/// The loader's output: every parsed file of the closure, plus the structural
/// (L1/L2) and parse diagnostics found assembling it. The caller feeds the
/// [`module_files`](Self::module_files) into the linker and renders diagnostics
/// against [`path_of`](Self::path_of).
#[derive(Debug, Clone, Default)]
pub struct LoadedProject {
    pub files: Vec<LoadedFile>,
    pub diagnostics: Vec<Diagnostic>,
    /// The unit roots this closure already walked — carried so a caller that
    /// loads the stdlib for one pass can *resume* into the app for the next
    /// ([`load_project_resumed`]) instead of re-reading, re-lexing and
    /// re-parsing every stdlib file a second time.
    pub visited: BTreeSet<PathBuf>,
}

impl LoadedProject {
    /// The module files only (manifests excluded) — the linker's input.
    pub fn module_files(&self) -> impl Iterator<Item = &LoadedFile> {
        self.files
            .iter()
            .filter(|f| matches!(f.kind, LoadedKind::Module { .. }))
    }

    /// The source path the given [`FileId`] was loaded from, for rendering a
    /// diagnostic carried on a span in that file.
    #[must_use]
    pub fn path_of(&self, file: FileId) -> Option<&Path> {
        self.files.get(file.0 as usize).map(|f| f.path.as_path())
    }
}

/// Walk upward from `start` to the nearest ancestor directory that holds a
/// `project.ck`, the way `git` finds `.git`. Returns `None` if no ancestor has
/// one (the caller then treats `start` itself as a manifest-less root).
#[must_use]
pub fn find_root(fs: &dyn FileSystem, start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start);
    while let Some(d) = dir {
        if fs.read(&d.join("project.ck")).is_ok() {
            return Some(d.to_path_buf());
        }
        dir = d.parent();
    }
    None
}

/// Load the dependency closure rooted at `root` (the directory holding its
/// `project.ck`), optionally with a caller-supplied `stdlib` root injected as
/// an implicit always-present unit (**L6**).
///
/// When `stdlib` is `Some`, it is loaded *before* the project so its modules
/// (`Floor`, `Alloc`, `Panic`, `Assert`, …) join the same closure the project and its
/// deps pour into — the mechanism that lets the project's floor refs
/// cross-module-resolve. It is not a manifest `dep`: the stdlib is never
/// declared per-app and carries no package prefix. The closure's [`visited`](Ctx::visited)
/// set still loads each unit once, so a project that *also* reached the stdlib
/// path some other way would not double-load it.
///
/// See the module docs for the L1/L2 steps and v0 boundaries.
#[must_use]
pub fn load_project(fs: &dyn FileSystem, root: &Path, stdlib: Option<&Path>) -> LoadedProject {
    load_closure(fs, root, stdlib, Ctx::default())
}

/// [`load_project`], but with an injected [`LiteralMatcher`] applied to the
/// **app-owned** files only (those under `root`) so their exotic literals become
/// `TypedLit` tokens + side-records (`plan_literals` §5). The `stdlib` is still
/// lexed content-free — it is loaded before the app and its paths do not lie
/// under `root`, so the chicken-and-egg is resolved by construction: settle the
/// stdlib's claims first, build the matcher, then load the app through here.
#[must_use]
pub fn load_project_with_matcher(
    fs: &dyn FileSystem,
    root: &Path,
    stdlib: Option<&Path>,
    matcher: &dyn LiteralMatcher,
) -> LoadedProject {
    let ctx = Ctx {
        matcher: Some(matcher),
        app_root: Some(normalize(root)),
        ..Ctx::default()
    };
    load_closure(fs, root, stdlib, ctx)
}

/// The shared closure walk both entries drive: load the injected `stdlib` first
/// (so its modules join the same closure), then the app rooted at `root`.
fn load_closure(
    fs: &dyn FileSystem,
    root: &Path,
    stdlib: Option<&Path>,
    mut ctx: Ctx<'_>,
) -> LoadedProject {
    if let Some(stdlib_root) = stdlib {
        load_unit(fs, &normalize(stdlib_root), &mut ctx);
    }
    load_unit(fs, &normalize(root), &mut ctx);
    LoadedProject {
        files: ctx.files,
        diagnostics: ctx.diagnostics,
        visited: ctx.visited,
    }
}

/// Lexically collapse `.` and `..` in `path` without consulting the
/// filesystem, so a dependency's `../lib` resolves to the same canonical key
/// whether the [`FileSystem`] is the real disk or an exact-keyed [`MemFs`].
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Loader accumulator threaded through the recursive unit walk.
#[derive(Default)]
pub(crate) struct Ctx<'a> {
    pub(crate) files: Vec<LoadedFile>,
    pub(crate) diagnostics: Vec<Diagnostic>,
    /// Roots already loaded — guards a dependency diamond/cycle from loading a
    /// unit (and re-reporting its modules) twice.
    pub(crate) visited: BTreeSet<PathBuf>,
    /// The injected exotic-literal matcher (`plan_literals` §5), applied only to
    /// files under [`app_root`](Self::app_root). `None` on the content-free path.
    pub(crate) matcher: Option<&'a dyn LiteralMatcher>,
    /// The normalized app root — a file whose path starts with it is app-owned
    /// and gets matcher-aware lexing; the injected stdlib (a different root) does
    /// not.
    pub(crate) app_root: Option<PathBuf>,
}

impl Ctx<'_> {
    /// Lex, parse, and store one file under a fresh [`FileId`], returning that
    /// id.
    ///
    /// Parse diagnostics are **not** folded in here: the loader's contract is
    /// the *structural* L1/L2 checks (E0603 / E0404 / E0604). Lex/parse errors
    /// are the parser's surface, gated by its own tests and the `.cktest`
    /// harness — and a `.ckh` header's bodyless `fn` signatures are *expected*
    /// there (the parser has no header mode yet), so surfacing them would
    /// false-fire on every valid header. The parsed `tree` is handed on intact
    /// for the linker and a future driver to consume.
    fn ingest(&mut self, path: PathBuf, src: String, kind: LoadedKind) -> FileId {
        let file = FileId(u32::try_from(self.files.len()).expect("file count fits u32"));
        let (mut src, lexed) = self.lex_file(file, &path, src);
        let mut typed_literals = lexed.typed_literals.clone();
        let mut parsed = parse(file, lexed);
        let mut actors = Vec::new();
        let mut seats = Vec::new();
        let mut releases = Vec::new();
        let mut type_seats = Vec::new();
        let mut width_seats = Vec::new();
        let mut mailboxes = Vec::new();
        let mut expansions = crate::desugar::Expansions::default();
        // The §2a actor desugar (`crate::desugar_actors`): an `actor`-declaring
        // page is regenerated as its record + trait-impl expansion and re-parsed,
        // so every later stage consumes only ordinary CkLang. The GENERATED text's
        // parse diagnostics are surfaced (a parse error there is a desugar defect,
        // never a user-source condition the parser gate owns); an actor-free page
        // keeps its original parse untouched.
        if let Some(d) = crate::desugar::desugar_actors(&src, &parsed.tree) {
            actors = d.actor_names;
            seats = d.seats;
            releases = d.releases;
            type_seats = d.type_seats;
            width_seats = d.width_seats;
            mailboxes = d.mailboxes;
            expansions = d.expansions;
            self.diagnostics.extend(d.diagnostics);
            let (new_src, lexed) = self.lex_file(file, &path, d.src);
            src = new_src;
            typed_literals.clone_from(&lexed.typed_literals);
            parsed = parse(file, lexed);
            self.diagnostics.extend(parsed.diagnostics.clone());
        }
        self.files.push(LoadedFile {
            file,
            path,
            src,
            parse_diagnostics: parsed.diagnostics,
            tree: Arc::new(parsed.tree),
            kind,
            typed_literals,
            actors,
            seats,
            releases,
            type_seats,
            width_seats,
            mailboxes,
            expansions,
        });
        file
    }

    /// Lex one file's text, matcher-aware for app-owned files. App-owned files
    /// lex with the injected matcher (exotic literals become `TypedLit` tokens
    /// plus side-records); the stdlib and dep files stay content-free
    /// (`plan_literals` §5) — `starts_with` is on the normalized path, matching
    /// the normalized `app_root`.
    fn lex_file(&self, file: FileId, path: &Path, src: String) -> (String, ck_lex::LexOutput) {
        let lexed = match self.matcher {
            Some(m) if self.app_root.as_ref().is_some_and(|r| path.starts_with(r)) => {
                lex_with_matcher(file, &src, m)
            }
            _ => lex(file, &src),
        };
        (src, lexed)
    }
}

/// Load one unit (project or dependency) and recurse into its dependencies.
pub(crate) fn load_unit(fs: &dyn FileSystem, root: &Path, ctx: &mut Ctx<'_>) {
    if !ctx.visited.insert(root.to_path_buf()) {
        return; // already loaded via another dependency path.
    }
    let manifest = read_manifest(fs, root, ctx);
    discover_modules(fs, root, ctx);
    for dep in &manifest.deps {
        let dep_root = normalize(&root.join(&dep.path));
        if fs.read(&dep_root.join("project.ck")).is_ok() {
            load_unit(fs, &dep_root, ctx);
        } else {
            ctx.diagnostics.push(dependency_absent(&dep.path, dep.span));
        }
    }
}

/// Read and parse `<root>/project.ck`, returning its [`Manifest`]. A missing
/// manifest yields an empty one (no name, no deps) so a manifest-less directory
/// still loads as a single bare unit rather than failing the whole build.
fn read_manifest(fs: &dyn FileSystem, root: &Path, ctx: &mut Ctx<'_>) -> Manifest {
    let path = root.join("project.ck");
    let Ok(src) = fs.read(&path) else {
        return Manifest::default();
    };
    let file = ctx.ingest(path, src, LoadedKind::Manifest);
    let stored = &ctx.files[file.0 as usize];
    manifest::extract(&stored.tree, &stored.src)
}

/// Discover and pair one unit's module files (L2). The module directory is
/// `<root>/src` when present, else `<root>`.
fn discover_modules(fs: &dyn FileSystem, root: &Path, ctx: &mut Ctx<'_>) {
    let module_dir = module_dir(fs, root);
    let mut paths = module_source_paths(fs, &module_dir);
    paths.sort(); // deterministic FileId assignment regardless of FS order.

    let mut unit: Vec<UnitFile> = Vec::new();
    for path in paths {
        let Ok(src) = fs.read(&path) else {
            continue; // listed but unreadable — a racing FS; skip, don't crash.
        };
        let is_header = has_extension(&path, "ckh");
        let file = ctx.ingest(path.clone(), src, LoadedKind::Module { is_header });
        let stored = &ctx.files[file.0 as usize];
        unit.push(UnitFile::from_tree(
            &path,
            is_header,
            &stored.tree,
            &stored.src,
        ));
    }
    validate_unit(&unit, &mut ctx.diagnostics);
}

/// `<root>/src` if it is a directory, else `<root>` — "prefer `src/`, fall back
/// to the root" (`docs/modules.md`).
fn module_dir(fs: &dyn FileSystem, root: &Path) -> PathBuf {
    let src = root.join("src");
    let has_src = fs
        .read_dir(root)
        .into_iter()
        .flatten()
        .any(|e| e.is_dir && e.path.file_name() == src.file_name());
    if has_src { src } else { root.to_path_buf() }
}

/// The `.ck` / `.ckh` files directly in `dir`, excluding the manifest and
/// `config*.ck` (configuration, not a module). Non-recursive: nested
/// directories are separate units, not part of this one's flat namespace.
fn module_source_paths(fs: &dyn FileSystem, dir: &Path) -> Vec<PathBuf> {
    fs.read_dir(dir)
        .into_iter()
        .flatten()
        .filter(|e| !e.is_dir)
        .map(|e| e.path)
        .filter(|p| is_module_source(p))
        .collect()
}

/// Whether `path` is a discoverable module file: a `.ck`/`.ckh` that is neither
/// the `project.ck` manifest nor a `config*.ck` configuration file.
fn is_module_source(path: &Path) -> bool {
    if !(has_extension(path, "ck") || has_extension(path, "ckh")) {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    name != "project.ck" && !name.starts_with("config.")
}

fn has_extension(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e == ext)
}

/// One discovered module file, reduced to what pairing/validation needs.
struct UnitFile {
    stem: String,
    is_header: bool,
    mod_name: Option<(String, Span)>,
    header_has_fn: bool,
}

impl UnitFile {
    fn from_tree(path: &Path, is_header: bool, tree: &SyntaxNode, src: &str) -> Self {
        Self {
            stem: path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_owned(),
            is_header,
            mod_name: module_header_name(tree, src),
            header_has_fn: is_header && declares_fn(tree),
        }
    }
}

/// The `mod Name` token text + span, or `None` if the header is missing (the
/// parser already diagnosed that).
fn module_header_name(tree: &SyntaxNode, src: &str) -> Option<(String, Span)> {
    let header = child_nodes(tree).find_map(ModuleHeader::from_node)?;
    let name = header.name()?;
    Some((name.text(src).to_owned(), name.span))
}

/// Whether `tree` declares any top-level `fn` — a header that does needs an
/// impl file (E0404); one of pure type definitions does not.
fn declares_fn(tree: &SyntaxNode) -> bool {
    child_nodes(tree).any(|n| matches!(DeclHead::from_node(n), Some(DeclHead::Fn(_))))
}

/// Emit E0603 (filename ≠ `mod Name`) per file and E0404 (a function-declaring
/// header with no impl) per stem, for one unit's discovered files.
fn validate_unit(unit: &[UnitFile], diagnostics: &mut Vec<Diagnostic>) {
    for f in unit {
        if let Some((name, span)) = &f.mod_name
            && name != &f.stem
        {
            diagnostics.push(filename_mismatch(&f.stem, name, *span));
        }
    }
    // Group by stem to find a function-declaring header whose `.ck` is absent.
    let mut stems: BTreeMap<&str, StemInfo> = BTreeMap::new();
    for f in unit {
        let info = stems.entry(f.stem.as_str()).or_default();
        if f.is_header {
            if f.header_has_fn {
                info.header_needing_impl = f.mod_name.as_ref().map(|(_, s)| *s);
            }
        } else {
            info.has_impl = true;
        }
    }
    for (stem, info) in stems {
        if !info.has_impl
            && let Some(span) = info.header_needing_impl
        {
            diagnostics.push(header_without_impl(stem, span));
        }
    }
}

/// Per-stem pairing state. `header_needing_impl` is `Some(span)` only for a
/// header that declares functions (and so needs a `.ck`); a header of pure type
/// definitions, or no header at all, leaves it `None`.
#[derive(Default)]
struct StemInfo {
    has_impl: bool,
    header_needing_impl: Option<Span>,
}

// -- Diagnostics -------------------------------------------------------------

/// **E0603** — a file's name does not match its `mod Name` header line.
fn filename_mismatch(stem: &str, mod_name: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0603",
        format!("file is named `{stem}` but declares `mod {mod_name}`"),
        span,
    )
}

/// **E0404** — a header (`.ckh`) declares functions but has no `.ck` impl file
/// to body them. (A header of pure type definitions needs no impl.)
fn header_without_impl(stem: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0404",
        format!("header `{stem}` declares functions but has no `.ck` implementation file"),
        span,
    )
}

/// **E0604** — a declared dependency's source is not present (no `project.ck`
/// at its local path).
fn dependency_absent(path: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0604",
        format!("dependency `{path}` has no source on disk (no `project.ck` found there)"),
        span,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemFs;

    /// Codes of all diagnostics, sorted — a stable comparison key.
    fn codes(p: &LoadedProject) -> Vec<&'static str> {
        let mut c: Vec<&'static str> = p.diagnostics.iter().map(|d| d.code).collect();
        c.sort_unstable();
        c
    }

    /// The `mod`-named module files the loader linked, sorted by source path.
    fn module_names(p: &LoadedProject) -> Vec<String> {
        let mut names: Vec<String> = p
            .module_files()
            .filter_map(|f| module_header_name(&f.tree, &f.src).map(|(n, _)| n))
            .collect();
        names.sort();
        names
    }

    fn manifest(name: &str, deps: &str) -> String {
        format!(
            "mod Project\nconst name: String = \"{name}\"\nconst deps: List<String> = [{deps}]\n"
        )
    }

    #[test]
    fn loads_a_flat_root_project() {
        let fs: MemFs = [
            ("/app/project.ck", manifest("app", "")),
            (
                "/app/Main.ck",
                "mod Main\nfn run() -> Int { 0 }\n".to_owned(),
            ),
        ]
        .into_iter()
        .collect();
        let loaded = load_project(&fs, Path::new("/app"), None);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        assert_eq!(module_names(&loaded), ["Main"]);
    }

    #[test]
    fn prefers_src_subtree_over_root() {
        // With a `src/`, root-level `.ck` files are not this unit's modules.
        let fs: MemFs = [
            ("/app/project.ck", manifest("app", "")),
            ("/app/Stray.ck", "mod Stray\n".to_owned()),
            ("/app/src/Main.ck", "mod Main\n".to_owned()),
        ]
        .into_iter()
        .collect();
        let loaded = load_project(&fs, Path::new("/app"), None);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        assert_eq!(
            module_names(&loaded),
            ["Main"],
            "root Stray.ck is not discovered"
        );
    }

    #[test]
    fn excludes_manifest_and_config_files() {
        let fs: MemFs = [
            ("/app/project.ck", manifest("app", "")),
            ("/app/config.dev.ck", "mod Project\n".to_owned()),
            ("/app/Main.ck", "mod Main\n".to_owned()),
        ]
        .into_iter()
        .collect();
        let loaded = load_project(&fs, Path::new("/app"), None);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        assert_eq!(module_names(&loaded), ["Main"]);
    }

    #[test]
    fn filename_disagreeing_with_mod_name_is_e0603() {
        let fs: MemFs = [
            ("/app/project.ck", manifest("app", "")),
            ("/app/Widget.ck", "mod Gadget\n".to_owned()),
        ]
        .into_iter()
        .collect();
        let loaded = load_project(&fs, Path::new("/app"), None);
        assert_eq!(codes(&loaded), ["E0603"]);
    }

    #[test]
    fn header_with_fn_and_no_impl_is_e0404() {
        let fs: MemFs = [
            ("/app/project.ck", manifest("app", "")),
            ("/app/Geo.ckh", "mod Geo\nfn area() -> Int\n".to_owned()),
        ]
        .into_iter()
        .collect();
        let loaded = load_project(&fs, Path::new("/app"), None);
        assert_eq!(codes(&loaded), ["E0404"]);
    }

    #[test]
    fn header_of_pure_types_without_impl_is_ok() {
        let fs: MemFs = [
            ("/app/project.ck", manifest("app", "")),
            (
                "/app/Types.ckh",
                "mod Types\nrecord Point { x: Int, y: Int }\n".to_owned(),
            ),
        ]
        .into_iter()
        .collect();
        let loaded = load_project(&fs, Path::new("/app"), None);
        assert!(
            loaded.diagnostics.is_empty(),
            "no impl needed: {:?}",
            loaded.diagnostics
        );
    }

    #[test]
    fn lone_impl_without_header_is_ok() {
        // No public surface — every declaration private. Legal, no E0404.
        let fs: MemFs = [
            ("/app/project.ck", manifest("app", "")),
            (
                "/app/Helpers.ck",
                "mod Helpers\nfn helper() -> Int { 1 }\n".to_owned(),
            ),
        ]
        .into_iter()
        .collect();
        let loaded = load_project(&fs, Path::new("/app"), None);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    }

    #[test]
    fn paired_header_and_impl_is_ok() {
        let fs: MemFs = [
            ("/app/project.ck", manifest("app", "")),
            ("/app/Geo.ckh", "mod Geo\nfn area() -> Int\n".to_owned()),
            (
                "/app/Geo.ck",
                "mod Geo\nfn area() -> Int { 0 }\n".to_owned(),
            ),
        ]
        .into_iter()
        .collect();
        let loaded = load_project(&fs, Path::new("/app"), None);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        assert_eq!(module_names(&loaded), ["Geo", "Geo"], "both files load");
    }

    #[test]
    fn absent_dependency_is_e0604() {
        let fs: MemFs = [
            ("/app/project.ck", manifest("app", "\"../missing\"")),
            ("/app/Main.ck", "mod Main\n".to_owned()),
        ]
        .into_iter()
        .collect();
        let loaded = load_project(&fs, Path::new("/app"), None);
        assert_eq!(codes(&loaded), ["E0604"]);
    }

    #[test]
    fn present_dependency_loads_into_the_closure() {
        // `../lib` is a sibling project; its module joins the closure.
        let fs: MemFs = [
            ("/app/project.ck", manifest("app", "\"../lib\"")),
            ("/app/Main.ck", "mod Main\n".to_owned()),
            ("/lib/project.ck", manifest("lib", "")),
            (
                "/lib/Util.ck",
                "mod Util\nfn id() -> Int { 0 }\n".to_owned(),
            ),
        ]
        .into_iter()
        .collect();
        let loaded = load_project(&fs, Path::new("/app"), None);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        assert_eq!(
            module_names(&loaded),
            ["Main", "Util"],
            "closure spans both units"
        );
    }

    #[test]
    fn find_root_walks_up_to_the_manifest() {
        let fs: MemFs = [
            ("/app/project.ck", manifest("app", "")),
            ("/app/src/Main.ck", "mod Main\n".to_owned()),
        ]
        .into_iter()
        .collect();
        let root = find_root(&fs, Path::new("/app/src"));
        assert_eq!(root.as_deref(), Some(Path::new("/app")));
    }

    #[test]
    fn dependency_cycle_loads_each_unit_once() {
        // A → B → A: the visited-set stops the recursion; no duplicate modules.
        let fs: MemFs = [
            ("/a/project.ck", manifest("a", "\"../b\"")),
            ("/a/A.ck", "mod A\n".to_owned()),
            ("/b/project.ck", manifest("b", "\"../a\"")),
            ("/b/B.ck", "mod B\n".to_owned()),
        ]
        .into_iter()
        .collect();
        let loaded = load_project(&fs, Path::new("/a"), None);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        assert_eq!(module_names(&loaded), ["A", "B"], "each unit loaded once");
    }

    // -- L6: stdlib unit injection -----------------------------------------

    /// A minimal one-module stdlib at `/std`: an `Alloc` module the floor refs
    /// resolve against, plus its own `project.ck`.
    fn stdlib_fs(into: &mut Vec<(&'static str, String)>) {
        into.push(("/std/project.ck", manifest("stdlib", "")));
        into.push((
            "/std/Alloc.ck",
            "mod Alloc\nfn size_of() -> Int { 0 }\n".to_owned(),
        ));
    }

    #[test]
    fn injected_stdlib_joins_the_closure() {
        let mut entries = vec![
            ("/app/project.ck", manifest("app", "")),
            ("/app/Main.ck", "mod Main\n".to_owned()),
        ];
        stdlib_fs(&mut entries);
        let fs: MemFs = entries.into_iter().collect();

        let loaded = load_project(&fs, Path::new("/app"), Some(Path::new("/std")));
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        assert_eq!(
            module_names(&loaded),
            ["Alloc", "Main"],
            "the stdlib `Alloc` module pours into the project closure",
        );
    }

    #[test]
    fn without_injection_the_stdlib_is_absent() {
        // The same project, loaded with no stdlib root: its closure is itself
        // alone — the floor modules are simply not present (the E0301 baseline
        // the resolver then reports for any floor ref).
        let mut entries = vec![
            ("/app/project.ck", manifest("app", "")),
            ("/app/Main.ck", "mod Main\n".to_owned()),
        ];
        stdlib_fs(&mut entries);
        let fs: MemFs = entries.into_iter().collect();

        let loaded = load_project(&fs, Path::new("/app"), None);
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        assert_eq!(
            module_names(&loaded),
            ["Main"],
            "no stdlib root → no floor modules in the closure",
        );
    }

    #[test]
    fn stdlib_loads_first_for_stable_file_ids() {
        // Injected first, the stdlib's files take the low FileIds; the project
        // follows. Deterministic ordering matters for span→path rendering.
        let mut entries = vec![
            ("/app/project.ck", manifest("app", "")),
            ("/app/Main.ck", "mod Main\n".to_owned()),
        ];
        stdlib_fs(&mut entries);
        let fs: MemFs = entries.into_iter().collect();

        let loaded = load_project(&fs, Path::new("/app"), Some(Path::new("/std")));
        let module_paths: Vec<&Path> = loaded.module_files().map(|f| f.path.as_path()).collect();
        assert_eq!(
            module_paths,
            [Path::new("/std/Alloc.ck"), Path::new("/app/Main.ck")],
            "stdlib module precedes the project module in FileId order",
        );
    }

    #[test]
    fn stdlib_overlapping_a_dep_is_loaded_once() {
        // If a project's dependency path happens to *be* the stdlib root, the
        // visited-set collapses the two into one load — no duplicate `Alloc`.
        let mut entries = vec![
            ("/app/project.ck", manifest("app", "\"../std\"")),
            ("/app/Main.ck", "mod Main\n".to_owned()),
        ];
        stdlib_fs(&mut entries);
        let fs: MemFs = entries.into_iter().collect();

        let loaded = load_project(&fs, Path::new("/app"), Some(Path::new("/std")));
        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        assert_eq!(
            module_names(&loaded),
            ["Alloc", "Main"],
            "the shared unit loads once despite two routes to it",
        );
    }
}
