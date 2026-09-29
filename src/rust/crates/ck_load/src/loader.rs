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
use ck_syntax::{DeclHead, ModuleHeader, SyntaxNode, child_nodes};

use crate::FileSystem;
use crate::manifest::{self, Manifest};

/// What a loaded file is. A `project.ck` is the unit's [`Manifest`](LoadedKind::Manifest);
/// every discovered module file is a [`Module`](LoadedKind::Module), public
/// header (`.ckh`) or private impl (`.ck`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadedKind {
    /// A `project.ck` manifest of the injected stdlib or a dependency: read by
    /// the loader, not linked.
    Manifest,
    /// The ENTRY project's `project.ck`, linked as the module `Project` so the
    /// program can name its records and its fence (`docs/12-init.md`). Only
    /// the entry's: a dependency's manifest would be a second `Project`.
    Project,
    /// The entry project's `config.{env}.ck`: `config` blocks and nothing else,
    /// parsed by `ck_parser::parse_config` (no `mod` header; not linked).
    Config,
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
    /// Every `actor Name provides Effect` this page declared
    /// (`crate::desugar::ActorProvides`). The desugared tree keeps no trace of
    /// the clause, so — like [`actors`](Self::actors) for the keyword — this
    /// side-table is the only record it was written. The provider-table pass
    /// reads it to bind an ACTOR provider exactly as a `mod … provides E`
    /// header binds a module one.
    pub actor_provides: Vec<crate::desugar::ActorProvides>,
    /// The actors this file declared that REGISTER when they start (they
    /// declare a `receive` set) — the roster's `registered` input.
    pub registered_actors: Vec<String>,
    /// Every DYNAMIC spawn this page's author wrote (`crate::roster::
    /// SpawnSite`) — **E0762**'s raw material, checked against the roster once
    /// the whole closure has loaded (`crate::roster::check`). Read from the
    /// WRITTEN tree, because the §2a desugar rewrites the child-start surface
    /// away.
    pub spawn_sites: Vec<crate::roster::SpawnSite>,
    /// The PLACEMENT placeholders this page's boot expansion wrote
    /// (`crate::desugar::PlexSeat`, owner ruling #43) — byte ranges into this
    /// file's expanded `src`, each naming the roster-position id whose plex
    /// field address the driver settles there. Empty for every page but an
    /// entry shell placing a declared instance.
    pub plex_seats: Vec<crate::desugar::PlexSeat>,
    /// The ROOT actor this page's shell starts, when the boot placed it (owner
    /// ruling #47) — as the page's own turbofish spells it. Roster position 0:
    /// the shell starts the root before it boots the roster.
    pub root_start: Option<String>,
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
    /// Whether this page is an entry SHELL — it wrote a `Program::` boot site
    /// (`crate::desugar::boot::is_shell`), settled in `Ctx::expand_shells`.
    ///
    /// A shell declares a `fn main` that is the BOOT's, not the app's, and the
    /// two are indistinguishable by declaration kind. The entry lookup
    /// (`Ctx::app_entry`) skips shells for that reason: when the stdlib is
    /// compiled as its own app, its shells are the only `fn main`s in the
    /// closure, and reading one of them as "the app's entry" would have the
    /// boot hand off to itself.
    pub entry_shell: bool,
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
    /// The entry project's declared instance roster (`config`'s `instances`) —
    /// the program's boot-time actor instances. Empty when the app declares none.
    ///
    /// Carried out of the loader so the footprint query can price what boot
    /// starts (`plan_determinism.md` §6: if an actor CAN start, its memory
    /// already exists) and so a later slice can resolve a config's
    /// `Effect <- Provider` to the DECLARED INSTANCE (owner ruling #31).
    pub roster: crate::program::Roster,
}

impl LoadedProject {
    /// The module files, the entry's `Project` included — the linker's input.
    pub fn module_files(&self) -> impl Iterator<Item = &LoadedFile> {
        self.files
            .iter()
            .filter(|f| matches!(f.kind, LoadedKind::Module { .. } | LoadedKind::Project))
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
    let root = normalize(root);
    // The shell expansion needs to tell app pages from stdlib ones, so the app
    // root is recorded on EVERY path, not just the matcher-aware one (where it
    // additionally gates content-aware lexing).
    ctx.app_root.get_or_insert_with(|| root.clone());
    // The stdlib first, so its files take the low FileIds whichever entry
    // point loads the app (the resumed load appends in the same order). When
    // the entry IS the stdlib there is one unit, walked as the stdlib: its
    // manifest stays a plain one, and its roster is read before its own actor
    // pages are expanded against it.
    let stdlib = stdlib.map(normalize);
    let entry = stdlib.as_ref() != Some(&root);
    if let Some(stdlib_root) = stdlib.as_ref().filter(|_| entry) {
        load_unit(fs, stdlib_root, &mut ctx, false);
    }
    let manifest = if entry {
        LoadedKind::Project
    } else {
        LoadedKind::Manifest
    };
    crate::program::read_roster(fs, &root, &mut ctx, manifest);
    load_unit(fs, &root, &mut ctx, entry);
    finish(ctx)
}

/// Build the final [`LoadedProject`] from an exhausted [`Ctx`], running the
/// checks that need EVERY file of the closure loaded first —
/// [`check_unhandled_sends`] (**E0736**) and the roster's own obligations
/// (`crate::roster` — **E0607**, **E0762**). Shared by [`load_closure`] and
/// [`crate::resume::load_project_resumed`] so a resumed (app-after-stdlib)
/// load gets the same cross-file check a single-pass load does.
pub(crate) fn finish(mut ctx: Ctx<'_>) -> LoadedProject {
    // A resumed load's `ctx.files` may include files an EARLIER `finish` (the
    // matcher harness's own stdlib-only build) already ran this check over —
    // filtering out anything already present keeps a re-scanned file from
    // reporting its E0736 twice rather than trying to make the two calls
    // partition the file set.
    ctx.expand_shells();
    // The `Equals` auto-derive (`crate::derive`). It runs AFTER the shell
    // expansion because that pass regenerates a page from its `written_src`,
    // which would discard a generated impl appended before it.
    ctx.derive_equals();
    if let Some(d) = ctx.check_entry_is_exported() {
        ctx.diagnostics.push(d);
    }
    for d in check_unhandled_sends(&ctx.files) {
        if !ctx.diagnostics.contains(&d) {
            ctx.diagnostics.push(d);
        }
    }
    for d in crate::roster::check(&ctx.roster, &ctx.files) {
        if !ctx.diagnostics.contains(&d) {
            ctx.diagnostics.push(d);
        }
    }
    LoadedProject {
        files: ctx.files,
        diagnostics: ctx.diagnostics,
        visited: ctx.visited,
        roster: ctx.roster,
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
    /// The ENTRY project's `tickInterval` setting, in nanoseconds — the period
    /// of the tick every actor with a receive set registers to drain its own
    /// mailboxes (`crate::desugar::drive`). `None` until the entry unit's
    /// manifest has been read, and thereafter for a manifest that declares
    /// none; either way the expansion uses
    /// [`DEFAULT_TICK_INTERVAL_NS`](crate::DEFAULT_TICK_INTERVAL_NS).
    ///
    /// It is ONE program-wide number, taken from the entry project only: a
    /// dependency does not get to re-time the app that pulled it in, and the
    /// injected stdlib — loaded BEFORE the entry, so it could not see the
    /// setting anyway — declares only receive-less actors (the Supervisor),
    /// which register no tick at all.
    pub(crate) tick_ns: Option<u64>,
    /// The ENTRY project's declared instance roster (`config`'s `instances`) —
    /// how many instances of each actor the program may run (owner rulings
    /// #33/#34, 2026-08-13).
    ///
    /// Read before the entry unit's modules are ingested, because each actor
    /// page is expanded against it at ingest (a rostered actor is PLACED); the
    /// entry shell that boots it is expanded later, in [`finish`].
    ///
    /// Empty is the opt-in boundary: no `instances` key and an empty one are
    /// deliberately the same state (`crate::program::Roster`).
    pub(crate) roster: crate::program::Roster,
    /// Whether this closure is being loaded to build a **test binary**
    /// (`ckc test`) — set by [`read_test_roster`].
    ///
    /// It buys exactly one thing beyond the extra manifest: the entry shell of
    /// a test run is `TestBootstrap.ck`, which never hands off to the app's own
    /// `fn main`, so the E0608 export obligation
    /// ([`Ctx::check_entry_is_exported`]) — whose whole premise is "the shell
    /// must CALL your entry" — does not arise.
    pub(crate) tests: bool,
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
    pub(crate) fn ingest(&mut self, path: PathBuf, src: String, kind: LoadedKind) -> FileId {
        let tick_ns = self.tick_ns.unwrap_or(crate::DEFAULT_TICK_INTERVAL_NS);
        // What the program DECLARES (read before the closure walk — see the
        // `roster` field): an actor named here is PLACED, so its kill releases
        // nothing (owner rulings #17/#43).
        let roster: Vec<String> = self
            .roster
            .instances
            .iter()
            .map(|i| i.actor.clone())
            .collect();
        let file = FileId(u32::try_from(self.files.len()).expect("file count fits u32"));
        let (written_src, lexed) = self.lex_file(file, &path, src);
        let mut typed_literals = lexed.typed_literals.clone();
        let mut parsed = crate::config::parse_page(file, lexed, kind, &path, &written_src);
        let mut src = written_src.clone();
        // The dynamic spawn surfaces, read off the tree parsed from the text
        // the AUTHOR wrote — the §2a desugar below rewrites the child start
        // away (`crate::roster`, **E0762**).
        let spawn_sites = crate::roster::collect_spawn_sites(&written_src, &parsed.tree);
        let mut actors = Vec::new();
        let mut seats = Vec::new();
        let mut releases = Vec::new();
        let mut type_seats = Vec::new();
        let mut width_seats = Vec::new();
        let mut mailboxes = Vec::new();
        let mut send_sites = Vec::new();
        let mut actor_provides = Vec::new();
        let mut registered_actors = Vec::new();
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
            && let Some(d) = crate::desugar::desugar_actors(&src, &parsed.tree, tick_ns, &roster)
        {
            actors = d.actor_names;
            seats = d.seats;
            releases = d.releases;
            type_seats = d.type_seats;
            width_seats = d.width_seats;
            mailboxes = d.mailboxes;
            send_sites = d.send_sites;
            actor_provides = d.actor_provides;
            registered_actors = d.registered_actors;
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
            entry_shell: false,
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
            actor_provides,
            registered_actors,
            spawn_sites,
            plex_seats: Vec::new(),
            root_start: None,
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

impl Ctx<'_> {
    /// Expand every entry shell's sites, once the WHOLE closure is loaded.
    ///
    /// This runs in [`finish`] rather than at ingest, and the reason is the
    /// ordering the two facts arrive in. A shell's sites need the app's
    /// declarations — the roster, and whether the app has its own `fn main` —
    /// but the shell itself lives in the injected stdlib, which is ingested
    /// FIRST. There is no point during the walk at which a shell page and the
    /// facts that configure it are both in hand; after the walk, both always
    /// are. Doing it here also makes the resumed load
    /// ([`crate::load_project_resumed`]) correct for free, instead of needing
    /// its own backward pass over a cached stdlib.
    ///
    /// Expansion runs from each page's WRITTEN text, so it is idempotent: the
    /// sites are still present there whatever an earlier pass did with them.
    /// A page that declares an actor is skipped — its text is already the actor
    /// desugar's OUTPUT, which this pass must not rewrite. Entry shells declare
    /// no actor, so the exclusion costs nothing and keeps the two expansions
    /// from composing in an order neither was written for.
    fn expand_shells(&mut self) {
        // Mark the shells FIRST: the entry lookup below has to be able to tell
        // a shell's own `fn main` from the app's, and a shell is whichever page
        // wrote the site (never a page the compiler knows by name).
        for f in &mut self.files {
            f.entry_shell = crate::desugar::boot::is_shell(&f.written_src);
        }
        let roster = self.roster.clone();
        let entry_module = self.app_entry_module();
        // Which `Module::Actor` paths REGISTER when they start — the fact
        // deciding which starts are PLACED (#43): a transient row holds no
        // field. `Roster::instance_ids`'s `registered` input, one derivation.
        let registered: Vec<String> = self
            .files
            .iter()
            .filter_map(|f| {
                f.module_name()
                    .map(|m| (m.to_owned(), &f.registered_actors))
            })
            .flat_map(|(m, actors)| actors.iter().map(move |a| format!("{m}::{a}")))
            .collect();
        let shell = crate::desugar::boot::Shell {
            roster: &roster,
            registered: &registered,
            entry_module: entry_module.as_deref(),
        };
        for i in 0..self.files.len() {
            // An actor page is the desugar's output; a config file is not a
            // module and has no boot site to expand.
            if !self.files[i].actors.is_empty() || self.files[i].kind == LoadedKind::Config {
                continue;
            }
            let written = self.files[i].written_src.clone();
            let (file, path) = (self.files[i].file, self.files[i].path.clone());
            let tree = parse(file, self.lex_file(file, &path, written.clone()).1).tree;
            let Some(expanded) = crate::desugar::boot::expand(&written, &tree, shell) else {
                continue;
            };
            if expanded.src == self.files[i].src {
                continue; // nothing moved — leave the page (and its Arc) alone.
            }
            let (plex_seats, root) = (expanded.plex_seats, expanded.root);
            let (new_src, lexed) = self.lex_file(file, &path, expanded.src);
            let typed_literals = lexed.typed_literals.clone();
            let parsed = parse(file, lexed);
            let f = &mut self.files[i];
            f.src = new_src;
            f.tree = Arc::new(parsed.tree);
            f.typed_literals = typed_literals;
            f.parse_diagnostics = parsed.diagnostics;
            f.plex_seats = plex_seats;
            f.root_start = root;
        }
    }

    /// Expand every `record … composes Equals` in the closure to a real
    /// `impl Equals<…>` (`crate::derive`), re-lexing and re-parsing each page
    /// the expansion touched — the same regenerate-and-re-parse step
    /// [`Self::expand_shells`] performs, for the same reason: every later
    /// stage must see ordinary CkLang, never a clause it has to interpret.
    ///
    /// Project-global rather than per-page because derivability is: a record's
    /// field may name a type whose `impl Equals` lives in another module.
    fn derive_equals(&mut self) {
        let pages: Vec<(usize, &str, &SyntaxNode)> = self
            .files
            .iter()
            .enumerate()
            .map(|(i, f)| (i, f.src.as_str(), &*f.tree))
            .collect();
        let edits = crate::derive::EqualsDerive::scan(&pages).edits();
        for edit in edits {
            let i = edit.file;
            let (file, path) = (self.files[i].file, self.files[i].path.clone());
            let expanded = edit.apply(&self.files[i].src);
            let (new_src, lexed) = self.lex_file(file, &path, expanded);
            let typed_literals = lexed.typed_literals.clone();
            let parsed = parse(file, lexed);
            let f = &mut self.files[i];
            f.src = new_src;
            f.tree = Arc::new(parsed.tree);
            f.typed_literals = typed_literals;
            f.parse_diagnostics = parsed.diagnostics;
        }
    }

    /// The module holding the app's own free `fn main`, if it declares one.
    ///
    /// This is the fact that decides an app's entry SHAPE, and ruling #34 is
    /// that the shape does not decide whether the boot runs: "entry (fn main or
    /// actor topology) is an entry, not a topology class." So the shell that
    /// boots a `fn main` app hands off to exactly this module.
    ///
    /// App-owned impl pages only: the stdlib's own shells declare `fn main`
    /// too, and a shell handing off to another shell is a loop, not an entry.
    fn app_entry_module(&self) -> Option<String> {
        self.app_entry().map(|(module, _)| module)
    }

    /// The app's entry module and the span of its `fn main` name.
    fn app_entry(&self) -> Option<(String, Span)> {
        let root = self.app_root.as_ref()?;
        self.files
            .iter()
            .filter(|f| {
                matches!(f.kind, LoadedKind::Module { is_header: false })
                    && f.path.starts_with(root)
                    && !f.entry_shell
            })
            .find_map(|f| Some((f.module_name()?.to_owned(), fn_main_span(&f.tree, &f.src)?)))
    }

    /// **E0608** — an app that declares instances AND its own `fn main` must
    /// EXPORT that `fn main` from its header.
    ///
    /// The boot for this app shape runs through `BootEntry.ck`, which CALLS the
    /// app's `fn main` (ruling #34). A call across a module boundary reaches
    /// only what the callee's header declares — the two-file law, no different
    /// here than for any other cross-module fn. So the entry becomes public
    /// surface the moment something else has to call it, and the header is
    /// where this language spells public surface.
    ///
    /// Checked rather than synthesized: a header the compiler wrote would be
    /// public API the author never declared. Without the check the mistake
    /// reached codegen and reported `unsupported Floor IR form` against a span
    /// in the SHELL — a diagnostic naming neither the app nor the fix.
    fn check_entry_is_exported(&self) -> Option<Diagnostic> {
        if self.tests {
            return None; // the TEST shell calls no app `fn main` — nothing to export to.
        }
        if self.roster.is_empty() {
            return None; // no boot phase, so nothing calls the entry.
        }
        let (module, span) = self.app_entry()?;
        let exported = self.files.iter().any(|f| {
            matches!(f.kind, LoadedKind::Module { is_header: true })
                && f.module_name() == Some(module.as_str())
                && fn_main_span(&f.tree, &f.src).is_some()
        });
        (!exported).then(|| entry_not_exported(&module, span))
    }
}

/// The span of a top-level `fn main`'s name in `tree`, if it declares one.
fn fn_main_span(tree: &SyntaxNode, src: &str) -> Option<Span> {
    child_nodes(tree).find_map(|n| match DeclHead::from_node(n) {
        Some(DeclHead::Fn(f)) => f.name().filter(|t| t.text(src) == "main").map(|t| t.span),
        _ => None,
    })
}

/// **E0608** — the app's `fn main` is not exported, but the boot must call it.
fn entry_not_exported(module: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0608",
        format!(
            "`Program.ck` declares instances, so this app boots through the entry shell — and \
             the shell CALLS this `fn main` instead of being replaced by it (owner ruling #34: \
             entry is an entry, not a topology class). A call across a module boundary reaches \
             only what the callee's header declares, so the entry is public surface now. \
             Declare it in `{module}.ckh`:\n\n    mod {module}\n\n    fn main() -> Unit\n\n\
             Or declare no instances, and this app keeps its `fn main` as the entry outright"
        ),
        span,
    )
}

/// Load one unit (project or dependency) and recurse into its dependencies.
///
/// `entry` marks the app's OWN root — the one unit whose `tickInterval` setting
/// times the program. It is read here, between the manifest and
/// [`discover_modules`], because the actor pages this very unit is about to
/// ingest are expanded against it: the value is threaded in as configuration,
/// never fetched by the per-file desugar from another page.
pub(crate) fn load_unit(fs: &dyn FileSystem, root: &Path, ctx: &mut Ctx<'_>, entry: bool) {
    if !ctx.visited.insert(root.to_path_buf()) {
        return; // already loaded via another dependency path.
    }
    let manifest = read_manifest(fs, root, ctx, entry);
    if entry && let Some((ns, span)) = manifest.tick_interval {
        if ns < crate::MIN_TICK_INTERVAL_NS {
            ctx.diagnostics.push(tick_interval_too_small(ns, span));
        } else {
            ctx.tick_ns = Some(ns);
        }
    }
    discover_modules(fs, root, ctx);
    if entry {
        read_env_configs(fs, root, ctx);
    }
    for dep in &manifest.deps {
        let dep_root = normalize(&root.join(&dep.path));
        if fs.read(&dep_root.join("project.ck")).is_ok() {
            load_unit(fs, &dep_root, ctx, false);
        } else {
            ctx.diagnostics.push(dependency_absent(&dep.path, dep.span));
        }
    }
}

/// **E0605** — `project.ck`'s `tickInterval` is below the floor a park can
/// actually deliver, so it would be a spin wearing a period's name.
///
/// The same discipline `Clock.ck` applies with `ClockMisuse::ZeroInterval` ("a
/// zero or negative period would spin — indefinite execution lives in the park,
/// never in a loop"), with the floor raised from "positive" to "achievable":
/// `nanosleep` overshoots by a flat ~52 µs at every request size (the kernel's
/// default 50 µs timer slack), which is additive, not proportional, so a
/// requested 50 µs delivers ~101 µs — half the asked-for rate.
fn tick_interval_too_small(ns: u64, span: Span) -> Diagnostic {
    Diagnostic::error(
        "E0605",
        format!(
            "`tickInterval` is {ns} ns, below the {min} ns floor — that is a spin, not a \
             period. The kernel's default timer slack is 50000 ns and `nanosleep` overshoots \
             by a flat ~52000 ns at EVERY request size, so the error is additive rather than \
             proportional: a requested 50000 ns actually delivers ~101000 ns, half the rate \
             asked for. Below {min} ns the actor drive would wake continuously while claiming \
             to park. Declare {min} ns or more, or omit `tickInterval` for the {default} ns \
             default",
            min = crate::MIN_TICK_INTERVAL_NS,
            default = crate::DEFAULT_TICK_INTERVAL_NS,
        ),
        span,
    )
}

/// Read and parse `<root>/project.ck`, returning its [`Manifest`]. A missing
/// manifest yields an empty one (no name, no deps) so a manifest-less directory
/// still loads as a single bare unit rather than failing the whole build.
fn read_manifest(fs: &dyn FileSystem, root: &Path, ctx: &mut Ctx<'_>, entry: bool) -> Manifest {
    let kind = if entry {
        LoadedKind::Project
    } else {
        LoadedKind::Manifest
    };
    let Some(file) = ctx.page(fs, root.join("project.ck"), kind) else {
        return Manifest::default();
    };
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
use discovery::{discover_modules, module_header_name, read_env_configs};

#[path = "loader/send_check.rs"]
mod send_check;
use send_check::check_unhandled_sends;

#[cfg(test)]
#[path = "loader/tests.rs"]
mod tests;
