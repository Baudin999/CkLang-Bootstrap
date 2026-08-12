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

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use ck_diag::Diagnostic;
use ck_lex::{LiteralMatcher, TypedLiteral, lex, lex_with_matcher};
use ck_parser::parse;
use ck_span::{FileId, Span};
use ck_syntax::{ModuleHeader, SyntaxNode, child_nodes};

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
    /// Every `<target>.send(<payload>)` this page's expansion recognized
    /// (`crate::desugar::SendSite`) — **E0736**'s raw material, checked once
    /// the whole closure has loaded (`check_unhandled_sends`).
    pub send_sites: Vec<crate::desugar::SendSite>,
    /// Which of [`src`](Self::src) the §2a expansion wrote, and which of that
    /// the author had written (`crate::desugar::Expansions`). Empty for a page
    /// the desugar left alone.
    pub expansions: crate::desugar::Expansions,
    /// This file's lex/parse diagnostics, retained from the ingest that
    /// produced [`tree`](Self::tree).
    ///
    /// The loader does **not** fold these into its own
    /// [`LoadedProject::diagnostics`] — its contract is the structural L1/L2
    /// checks. They are kept per file so a caller that wants the parser's
    /// surface reads them here instead of re-parsing.
    ///
    /// **Per file, not per unit — and EVERY file's, not just the app's.** The
    /// driver reads these for the app root *and* for the injected stdlib root
    /// (`ck_driver::load::parse_diagnostics_under`); collecting only the app's
    /// is exactly how `ckc check` came to report a project "clean" while the
    /// stdlib it had compiled against was syntactically destroyed. A caller that
    /// narrows this back to one root reopens that defect —
    /// `ck_driver/tests/stdlib_faults.rs` is the gate.
    ///
    /// (This once carried a second justification: that a `.ckh` header's
    /// bodyless `fn` signatures "parse-error by design", so surfacing header
    /// diagnostics would false-fire. That is no longer true — the corpus
    /// stdlib's 26 headers, `Floor.ckh`'s 60 bodyless signatures among them,
    /// parse clean today, which `ck_driver/tests/stdlib_type_clean.rs` holds.)
    pub parse_diagnostics: Vec<Diagnostic>,
    /// The text the AUTHOR actually wrote — before the §2a actor desugar
    /// regenerated the page. Identical to [`src`](Self::src) (a cheap clone,
    /// never re-read from disk) for a page the desugar left alone.
    ///
    /// [`src`](Self::src) is the text [`tree`](Self::tree) was parsed from —
    /// the desugar's GENERATED text once a page declares an actor — because
    /// every later stage (resolve, type check, lowering) has to walk that
    /// tree and needs its own text for span rendering. But a diagnostic the
    /// desugar raises about the AUTHOR's OWN source (a destructuring binder
    /// it cannot splice, a `spawn`+`stop()` combination it refuses, a
    /// duplicate `receive<T>`) is anchored to a span in the WRITTEN text, not
    /// the generated text that replaced it — rendering it against `src`
    /// would show the wrong line, in a file the reader never wrote past the
    /// end of (`CLAUDE.md` · probe-before-assert; T7). This field is what
    /// such a diagnostic renders against.
    pub written_src: String,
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
    finish(ctx)
}

/// Build the final [`LoadedProject`] from an exhausted [`Ctx`], running the
/// checks that need EVERY file of the closure loaded first — today just
/// [`check_unhandled_sends`] (**E0736**). Shared by [`load_closure`] and
/// [`crate::resume::load_project_resumed`] so a resumed (app-after-stdlib)
/// load gets the same cross-file check a single-pass load does.
pub(crate) fn finish(mut ctx: Ctx<'_>) -> LoadedProject {
    // A resumed load's `ctx.files` may include files an EARLIER `finish` (the
    // matcher harness's own stdlib-only build) already ran this check over —
    // filtering out anything already present keeps a re-scanned file from
    // reporting its E0736 twice rather than trying to make the two calls
    // partition the file set.
    for d in check_unhandled_sends(&ctx.files) {
        if !ctx.diagnostics.contains(&d) {
            ctx.diagnostics.push(d);
        }
    }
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
    /// harness. They are retained per file on
    /// [`LoadedFile::parse_diagnostics`] — see that field for why the driver
    /// must read them for the injected stdlib as well as for the app. The
    /// parsed `tree` is handed on intact for the linker and the driver to
    /// consume.
    fn ingest(&mut self, path: PathBuf, src: String, kind: LoadedKind) -> FileId {
        let file = FileId(u32::try_from(self.files.len()).expect("file count fits u32"));
        let (written_src, lexed) = self.lex_file(file, &path, src);
        let mut typed_literals = lexed.typed_literals.clone();
        let mut parsed = parse(file, lexed);
        let mut src = written_src.clone();
        let mut actors = Vec::new();
        let mut seats = Vec::new();
        let mut releases = Vec::new();
        let mut type_seats = Vec::new();
        let mut width_seats = Vec::new();
        let mut mailboxes = Vec::new();
        let mut send_sites = Vec::new();
        let mut expansions = crate::desugar::Expansions::default();
        // The §2a actor desugar (`crate::desugar_actors`): an `actor`-declaring
        // page is regenerated as its record + trait-impl expansion and re-parsed,
        // so every later stage consumes only ordinary CkLang.
        //
        // Only attempted when the WRITTEN text itself parsed clean. The desugar
        // walks `parsed.tree` structurally (`ActorDecl` children, `receive`
        // slots, …); a tree already carrying a parse error is unreliable
        // ground to expand from, and — this is the fix — a parse error INSIDE
        // an actor block used to be swallowed entirely: `parsed` was
        // unconditionally reassigned to the SECOND parse below, discarding the
        // first parse's diagnostics along with it, so `fn receive<Inc(m: Inc)`
        // (a `<…>` that never closed) reported nothing from the parser — only
        // whatever the desugar's best-effort walk over the broken tree
        // cascaded into downstream. A page whose written text does not parse
        // is now treated exactly like a non-actor page with a parse error:
        // its diagnostics survive on `parse_diagnostics`, unexpanded.
        if parsed.diagnostics.is_empty()
            && let Some(d) = crate::desugar::desugar_actors(&src, &parsed.tree)
        {
            actors = d.actor_names;
            seats = d.seats;
            releases = d.releases;
            type_seats = d.type_seats;
            width_seats = d.width_seats;
            mailboxes = d.mailboxes;
            send_sites = d.send_sites;
            expansions = d.expansions;
            self.diagnostics.extend(d.diagnostics);
            let (new_src, lexed) = self.lex_file(file, &path, d.src);
            src = new_src;
            typed_literals.clone_from(&lexed.typed_literals);
            parsed = parse(file, lexed);
            // The SECOND parse's diagnostics are NOT also folded into
            // `self.diagnostics` here: they already reach the app-facing
            // surface through `parse_diagnostics` below, exactly like a
            // non-actor page's — doing both used to report a genuine desugar
            // defect (malformed generated text) twice over.
        }
        self.files.push(LoadedFile {
            file,
            path,
            src,
            written_src,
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
            send_sites,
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

/// **E0604** — a declared dependency's source is not present (no `project.ck`
/// at its local path).
fn dependency_absent(path: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0604",
        format!("dependency `{path}` has no source on disk (no `project.ck` found there)"),
        span,
    )
}

#[path = "loader/discovery.rs"]
mod discovery;
use discovery::{discover_modules, module_header_name};

#[path = "loader/send_check.rs"]
mod send_check;
use send_check::check_unhandled_sends;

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
