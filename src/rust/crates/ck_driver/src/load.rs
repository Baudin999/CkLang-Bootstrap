//! Loading a single `.ck` file into a usable symbol table for the REPL.
//!
//! Runs the full front-end the runtime has today: lex, parse, effect
//! uniqueness, link, header/impl matching, body resolution (incl. qualified
//! paths). Any diagnostic blocks loading — the REPL refuses to start against a
//! file that does not cleanly produce a resolved module. Body resolution runs
//! for its diagnostics; the resolved bodies themselves are not retained,
//! because nothing consumes them yet — execution is the codegen path
//! (lowering → Cranelift → run), which has not landed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ck_diag::Diagnostic;
use ck_hir::{Interner, ModuleId};
use ck_lex::LiteralMatcher;
use ck_load::{DiskFs, LoadedKind, LoadedProject, load_project, load_project_with_matcher};
use ck_resolve::{
    FileRole, ModuleFile, ModuleSource, collect_project_effects, link_project,
    resolve_module_bodies,
};
use ck_span::FileId;
use ck_syntax::SyntaxNode;

use crate::matcher_eval::MatcherHarness;

/// A `.ck` file's resolved module, ready for `spawn` lookups.
///
/// The interner is the one used to allocate every handle in the table, so
/// further symbol lookups against `modules` must intern through this same
/// source text, retained so a diagnostic span can be lowered to `(line, col)`
/// without re-reading the file. (The symbol-table bundle the pre-FS8 in-process
/// actor spawn read went with `ck_rt` — a clean load's artifact is its text.)
#[derive(Debug)]
pub(crate) struct LoadedProgram {
    /// Original source text, kept so a diagnostic span can be lowered to
    /// `(line, col)` without re-reading the file.
    pub(crate) src: String,
}

/// The outcome of running the single-file front-end over a `.ck` source:
/// either a fully [`LoadedProgram`], or the structured diagnostics that blocked
/// it — *retained, not rendered*, so a caller can reconcile them (the corpus
/// `trap.md` harness) instead of only seeing a rendered string. The large
/// loaded variant is boxed to keep the enum small.
pub(crate) enum FrontEnd {
    Loaded(Box<LoadedProgram>),
    /// `src` is kept beside the diagnostics so spans can be lowered to
    /// `(line, col)` without re-reading the file.
    Diagnostics {
        src: String,
        diagnostics: Vec<Diagnostic>,
    },
}

/// Read, lex, parse, link, and body-resolve `path`. Any lexer / parser / linker
/// / effect / body-resolution diagnostic yields [`FrontEnd::Diagnostics`]
/// rather than a built program; a clean run yields [`FrontEnd::Loaded`]. The
/// `Err` channel carries only the non-diagnostic failures (unreadable file, no
/// module declaration) that have no span to reconcile.
pub(crate) fn front_end(path: &Path) -> Result<FrontEnd, String> {
    let path_str = display_path(path);
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("ck: failed to read `{path_str}`: {e}"))?;

    let file_id = FileId(0);
    let lex_out = ck_lex::lex(file_id, &src);
    let parse_out = ck_parser::parse(file_id, lex_out);
    let mut interner = Interner::new();

    // N2 — effect uniqueness across the project closure (one module here).
    let effects = collect_project_effects(
        std::iter::once(ModuleSource {
            tree: &parse_out.tree,
            src: &src,
        }),
        &mut interner,
    );

    // L3 + L4 + N5 — link the file, build the project module table, cross-check
    // header/impl. A single `.ck` file is treated as an `Impl` page (no header).
    let role = match path.extension().and_then(|e| e.to_str()) {
        Some("ckh") => FileRole::Header,
        _ => FileRole::Impl,
    };
    let linked = link_project(
        std::iter::once(ModuleFile {
            tree: &parse_out.tree,
            src: &src,
            role,
        }),
        &mut interner,
    );

    // N3 + N4 — body resolution against the merged scope and the linked table,
    // with the effect table in hand for qualified `Effect::op` paths. We run it
    // for its diagnostics (the loader's gate); the resolved bodies are dropped.
    let (file_module_id, body_diagnostics) = resolve_file_bodies(
        &parse_out.tree,
        &src,
        &linked,
        &effects.table,
        &mut interner,
    );

    let mut diags = parse_out.diagnostics;
    diags.extend(effects.diagnostics);
    diags.extend(linked.diagnostics);
    diags.extend(body_diagnostics);
    if !diags.is_empty() {
        return Ok(FrontEnd::Diagnostics {
            src,
            diagnostics: diags,
        });
    }

    let _module_id =
        file_module_id.ok_or_else(|| format!("ck: no module declaration in `{path_str}`"))?;
    Ok(FrontEnd::Loaded(Box::new(LoadedProgram { src })))
}

/// The human-facing form of a diagnostic's file path — **the one path rule**
/// (documented in `docs/impl/08-diagnostics.md`): relative to the current
/// working directory when the file lies beneath it, otherwise as resolved.
/// Applied at every render call site; the structured [`Diagnostic`] keeps the
/// `FileId`, so no machine consumer reads this string.
pub(crate) fn display_path(path: &Path) -> String {
    match std::env::current_dir() {
        Ok(cwd) => display_path_from(path, &cwd),
        // No readable cwd: nothing to be relative *to*, so the resolved path is
        // the honest answer — the same one the strip below falls back to.
        Err(_) => path.display().to_string(),
    }
}

/// [`display_path`] against an **explicitly supplied** current directory rather
/// than this process's.
///
/// The rule is a property of the *caller* — "relative to where the user is" — and
/// a resident compiler answers for a caller in another process, whose cwd is not
/// the server's (`crate::check`). Every ambient call keeps going through
/// [`display_path`]; only the served transaction supplies the client's.
pub(crate) fn display_path_from(path: &Path, cwd: &Path) -> String {
    path.strip_prefix(cwd)
        .map_or_else(|_| path.to_path_buf(), Path::to_path_buf)
        .display()
        .to_string()
}

/// The render style for diagnostics headed to stderr: ANSI bold marks when
/// stderr is a terminal and `NO_COLOR` is unset, plain otherwise — so piped /
/// captured output (every test) stays byte-deterministic.
pub(crate) fn stderr_style() -> ck_diag::Style {
    use std::io::IsTerminal as _;
    if std::env::var_os("NO_COLOR").is_none() && std::io::stderr().is_terminal() {
        ck_diag::Style::Bold
    } else {
        ck_diag::Style::Plain
    }
}

/// Render the **stdlib fault** report: an unmistakable banner naming the
/// standard library as the culprit, then each faulting stdlib file's
/// diagnostics rendered with its own path and span. `None` when the stdlib is
/// sound.
///
/// The banner exists so a reader can tell *instantly* that the fault is in the
/// floor and not in their app — a stdlib path in a diagnostic header is easy to
/// skim past, and the whole defect this closes was a reader being told the
/// wrong thing about their own project.
///
/// ONE renderer for every entry point (`crate::check` for `ckc check` /
/// `ckc serve`, `crate::compile` for `run` / `sizes` / `--mem` / the queries),
/// so the bytes cannot drift between them. `cwd` is the caller's, when the
/// caller has one to give (see [`display_path_from`]).
pub(crate) fn render_stdlib_faults(
    files: &[FileDiagnostics],
    style: ck_diag::Style,
    cwd: Option<&Path>,
) -> Option<String> {
    let mut out = String::new();
    for file in files {
        if file.diagnostics.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        let path_str = match cwd {
            Some(cwd) => display_path_from(&file.path, cwd),
            None => display_path(&file.path),
        };
        out.push_str(&render_file_split(
            &file.diagnostics,
            &path_str,
            &file.src,
            &file.written_src,
            style,
        ));
    }
    if out.is_empty() {
        return None;
    }
    Some(format!("{STDLIB_FAULT_BANNER}\n{out}"))
}

/// The header every stdlib-fault report opens with. Kept as one constant so the
/// integration gate can assert on the exact contract rather than on prose it
/// re-types.
pub(crate) const STDLIB_FAULT_BANNER: &str = "\
ckc: STDLIB FAULT — the injected standard library does not itself compile.
     The diagnostics below cite the STANDARD LIBRARY, not your project.
     Nothing about your project was checked: every answer computed against a
     broken floor is unsound.
";

/// Render diagnostics spanning a loaded closure, resolving each span's
/// [`FileId`] to its own path + source text: one bag per file, files in
/// `FileId` order, one blank line between rendered files. The shared renderer
/// for callers that hold whole-closure diagnostics (the typecheck cascade,
/// DI dispatch over test bodies).
pub(crate) fn render_loaded_diags(loaded: &LoadedProject, diags: &[Diagnostic]) -> String {
    let mut by_file: BTreeMap<FileId, Vec<Diagnostic>> = BTreeMap::new();
    for diag in diags {
        by_file
            .entry(diag.span.file)
            .or_default()
            .push(diag.clone());
    }
    let mut out = String::new();
    for (file, file_diags) in &by_file {
        let Some(f) = loaded.files.get(file.0 as usize) else {
            continue;
        };
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&ck_diag::render_file(
            file_diags,
            &display_path(&f.path),
            &f.src,
            stderr_style(),
        ));
    }
    out
}

/// Render one file's diagnostics, split by whether each is one of the §2a
/// actor desugar's OWN codes ([`ck_load::is_desugar_native`] — anchored to a
/// span in `written_src`, the text the AUTHOR wrote) or anything else
/// (parser / resolver / type-checker — anchored to `src`, the text
/// [`ck_load::LoadedFile::tree`] was parsed from, which is the desugar's
/// GENERATED text once a page declares an actor).
///
/// A [`Diagnostic`] carries no "which text" tag of its own — [`ck_diag::render_file`]
/// takes exactly one `src` for a whole slice — so a file whose diagnostics mix
/// the two kinds is rendered in up to two passes rather than picking a single
/// (necessarily wrong for one kind) text. Order: written-coordinate first
/// (T7 — the author's own refusal is the more actionable one), then the rest.
pub(crate) fn render_file_split(
    diagnostics: &[Diagnostic],
    path_str: &str,
    src: &str,
    written_src: &str,
    style: ck_diag::Style,
) -> String {
    let (written, rest): (Vec<Diagnostic>, Vec<Diagnostic>) = diagnostics
        .iter()
        .cloned()
        .partition(|d| ck_load::is_desugar_native(d.code));
    let mut out = String::new();
    if !written.is_empty() {
        out.push_str(&ck_diag::render_file(
            &written,
            path_str,
            written_src,
            style,
        ));
    }
    if !rest.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&ck_diag::render_file(&rest, path_str, src, style));
    }
    out
}

/// One source file's structured diagnostics, paired with the text its spans
/// index into. The closure sibling of the `(src, Vec<Diagnostic>)` pair
/// [`front_end`] yields for a single file — but here each file of a whole
/// project *closure* carries its own, attributed by [`FileId`] (the corpus
/// `trap.md` harness reconciles per file, not per build).
pub(crate) struct FileDiagnostics {
    /// The source path the diagnostics' spans index into.
    pub(crate) path: PathBuf,
    /// That file's full source text (for lowering spans to `(line, col)`).
    pub(crate) src: String,
    /// The text the AUTHOR wrote — [`ck_load::LoadedFile::written_src`].
    /// Identical to [`src`](Self::src) for a page the §2a desugar left
    /// alone. A diagnostic whose code is [`ck_load::is_desugar_native`]
    /// renders against THIS text, never `src` — see
    /// `crate::check::render_split`.
    pub(crate) written_src: String,
    /// Every front-end diagnostic whose span falls in this file.
    pub(crate) diagnostics: Vec<Diagnostic>,
}

/// The whole front-end run over a project closure: the [`LoadedProject`] (so a
/// caller can also locate the entry actor) paired with the per-file diagnostics
/// for every **app-owned** module file. Produced by [`closure_load`]; the
/// `trap.md` harness keeps only [`diagnostics`](Self::diagnostics), the run path
/// reads both.
pub(crate) struct ClosureLoad {
    /// Every parsed file of the closure (app + injected stdlib + deps).
    pub(crate) loaded: LoadedProject,
    /// The app-owned diagnostics, grouped per file (a clean file is omitted).
    pub(crate) diagnostics: Vec<FileDiagnostics>,
    /// The diagnostics faulting the **injected stdlib itself**, grouped per
    /// stdlib file ([`stdlib_faults`]). Non-empty means the floor the app was
    /// compiled against is broken, so [`diagnostics`](Self::diagnostics) says
    /// nothing trustworthy about the app — every caller reports THIS first and
    /// refuses to answer about the app.
    pub(crate) stdlib: Vec<FileDiagnostics>,
}

/// The diagnostics-only projection of [`closure_load`] — the form the corpus
/// `trap.md` harness reconciles. Resolution-only (the reconcile's established
/// front-end-completeness contract). See [`closure_load`] for the full contract.
pub(crate) fn closure_diagnostics(app_root: &Path, stdlib_root: &Path) -> CheckedClosure {
    // Matcher-aware, exactly as the compile path: an app carrying a claimed exotic
    // literal (`2026-07-20`) must reconcile the SAME `TypedLit` lexing the compile
    // sees, never a content-free re-scan into a spurious parse error (slice 8d-i·b).
    let (harness, claims, stdlib_files) =
        crate::matcher_eval::build_matcher_and_claims(stdlib_root);
    let matcher = crate::literal_lex::ClaimMatcher::new(&claims, &harness);
    let load = closure_load_impl(
        app_root,
        stdlib_root,
        false,
        Some(&matcher),
        (Some(stdlib_files), None),
    );
    CheckedClosure {
        app_file_count: app_file_count(&load.loaded, app_root),
        diagnostics: load.diagnostics,
        stdlib: load.stdlib,
    }
}

/// A closure front-end result plus the count of **app-owned** module files the
/// loader attributed to `app_root` — read off the SAME load the diagnostics came
/// from, so the vacuous-green guard (debt #58) costs no extra pass.
pub(crate) struct CheckedClosure {
    /// How many app-owned module files the closure attributed. Zero means the
    /// closure saw nothing of the app: a vacuous green, never a clean one.
    pub(crate) app_file_count: usize,
    /// The app-owned diagnostics, grouped per file (a clean file is omitted).
    pub(crate) diagnostics: Vec<FileDiagnostics>,
    /// The injected stdlib's own faults — see [`ClosureLoad::stdlib`]. Non-empty
    /// means the answer about the app is unsound and must not be reported.
    pub(crate) stdlib: Vec<FileDiagnostics>,
}

/// How many **app-owned** module files an already-loaded closure attributes to
/// `app_root`. `app_root` **must** already be canonicalized — the same
/// `starts_with(app_root)` attribution [`closure_load_impl`] uses.
fn app_file_count(loaded: &LoadedProject, app_root: &Path) -> usize {
    loaded
        .module_files()
        .filter(|f| f.path.starts_with(app_root))
        .count()
}

/// The `ckc check` projection: resolution **plus** the type checker (F5a), so
/// `ckc check <dir>` surfaces the SAME type diagnostics `ckc run` would. The
/// only caller that folds the type stage in — the corpus `trap.md` reconcile
/// keeps to [`closure_diagnostics`] (resolution-only).
pub(crate) fn closure_check_diagnostics(app_root: &Path, stdlib_root: &Path) -> CheckedClosure {
    // Matcher-aware, like `closure_diagnostics` / the compile path — so `ckc check`
    // on an app with a claimed exotic literal sees its `TypedLit`, not a parse error.
    let (harness, claims, stdlib_files) =
        crate::matcher_eval::build_matcher_and_claims(stdlib_root);
    let matcher = crate::literal_lex::ClaimMatcher::new(&claims, &harness);
    // The type stage folded in below settles the app's `impl Literal<T>` claims
    // through the SAME compiled matcher this load already built — never a second
    // full stdlib harness build (a complete extra load + link + cascade).
    let load = closure_load_impl(
        app_root,
        stdlib_root,
        true,
        Some(&matcher),
        (Some(stdlib_files), Some(&*harness)),
    );
    let app_file_count = app_file_count(&load.loaded, app_root);
    let mut checked = CheckedClosure {
        app_file_count,
        diagnostics: load.diagnostics,
        stdlib: load.stdlib,
    };
    crate::door::add_footprint_refusals(&mut checked, &load.loaded, app_root, stdlib_root);
    checked
}

/// Run the whole front-end over the project closure rooted at `app_root`, with
/// the `stdlib_root` unit injected (**L6**), returning the [`LoadedProject`] and
/// the diagnostics for every **app-owned** module file, attributed to that file.
///
/// This is the closure form of [`front_end`]: rather than resolving one `.ck`
/// in isolation (where every cross-module floor ref and every `.ckh`-declared
/// type is an undeclared name), it loads the unit through [`load_project`] and
/// runs N2 effects + link + N3 bodies over the merged closure — exactly the
/// pipeline `ck_cktest`'s `load_link_resolve` proves end-to-end. Files belonging
/// to the injected stdlib (or any dependency) are linked so the app's refs
/// resolve, but their *own* diagnostics are not returned: each unit reconciles
/// against its own `trap.md`. When `app_root == stdlib_root` the stdlib **is**
/// the app under test, so its files are the app-owned ones.
///
/// Body resolution runs only for app-owned impl modules; link / effect / loader
/// diagnostics are kept when their span lands in an app-owned file. The result
/// is sorted by path for a deterministic sweep.
///
/// Resolution-only: the run path (`compile_project_object`) and the corpus
/// reconcile both consume this form; the type stage is folded in only through
/// [`closure_check_diagnostics`] (the `ckc check` command).
pub(crate) fn closure_load(app_root: &Path, stdlib_root: &Path) -> ClosureLoad {
    closure_load_impl(app_root, stdlib_root, false, None, (None, None))
}

/// Load the closure's files, **resuming** into `prior` when the caller already
/// read, lexed and parsed the injected stdlib for an earlier pass (the matcher
/// harness). Resuming appends only the app's own files, so the stdlib is read
/// and parsed ONCE per process instead of once per pass.
///
/// The resume is taken only when the app root is not itself the stdlib root: a
/// file `prior` already ingested keeps the lexing it was ingested with (the
/// harness lexes content-free), so `ckc check <stdlib>` — where the stdlib IS
/// the app whose exotic literals must lex to `TypedLit` — must take the fresh,
/// matcher-aware load instead.
fn closure_files(
    fs: DiskFs,
    app_root: &Path,
    stdlib_root: &Path,
    matcher: Option<&dyn LiteralMatcher>,
    prior: Option<LoadedProject>,
) -> LoadedProject {
    match prior {
        Some(prior) if app_root != stdlib_root => {
            ck_load::load_project_resumed(&fs, prior, app_root, matcher)
        }
        _ => match matcher {
            Some(m) => load_project_with_matcher(&fs, app_root, Some(stdlib_root), m),
            None => load_project(&fs, app_root, Some(stdlib_root)),
        },
    }
}

/// [`closure_load`], but with the exotic-literal `matcher` applied to the
/// app-owned files so their claimed literals (`2026-07-20`, `#12121200`) lex to
/// `TypedLit` tokens (`plan_literals` §5). The run path
/// ([`crate::compile::compile_project_object`]) uses this so the SAME
/// matcher-lexed closure it diagnoses is the one it emits — the fold's `TypedLit`
/// side-records line up with the emitted body's spans (both from this load).
pub(crate) fn closure_load_matched(
    app_root: &Path,
    stdlib_root: &Path,
    matcher: &dyn LiteralMatcher,
) -> ClosureLoad {
    closure_load_impl(app_root, stdlib_root, false, Some(matcher), (None, None))
}

/// [`closure_load_matched`], resuming into the `prior` load the matcher harness
/// already performed over the injected stdlib — so the run path reads, lexes and
/// parses the stdlib once, not once per pass. See [`closure_files`] for the
/// `app_root == stdlib_root` fallback.
pub(crate) fn closure_load_resumed(
    app_root: &Path,
    stdlib_root: &Path,
    matcher: &dyn LiteralMatcher,
    prior: LoadedProject,
) -> ClosureLoad {
    closure_load_impl(
        app_root,
        stdlib_root,
        false,
        Some(matcher),
        (Some(prior), None),
    )
}

/// The shared body of [`closure_load`] (resolution-only) and
/// [`closure_check_diagnostics`] (resolution + type stage). `typecheck` gates
/// the F5a fold; see the call site for the resolution-clean gate rationale.
/// `matcher` (when present) makes the app-owned files lex their exotic literals
/// to `TypedLit` tokens; the stdlib stays content-free either way.
///
/// `stdlib` bundles the two things a caller that already compiled the stdlib
/// closure can hand back: the `prior` [`LoadedProject`] to resume the file read
/// into, and the compiled matcher `harness` the folded-in type stage settles the
/// app's `impl Literal<T>` claims through. Both are pure reuse — passing `None`
/// only makes the pass rebuild what the caller already has.
fn closure_load_impl(
    app_root: &Path,
    stdlib_root: &Path,
    typecheck: bool,
    matcher: Option<&dyn LiteralMatcher>,
    stdlib: (Option<LoadedProject>, Option<&MatcherHarness>),
) -> ClosureLoad {
    let (prior, harness) = stdlib;
    let fs = DiskFs::new();
    let loaded = closure_files(fs, app_root, stdlib_root, matcher, prior);
    let mut interner = Interner::new();

    // N2 + link over the *whole* closure: what lets an app-owned ref bind a stdlib symbol.
    let effects = collect_project_effects(
        loaded.module_files().map(|f| ModuleSource {
            tree: &f.tree,
            src: &f.src,
        }),
        &mut interner,
    );
    let linked = link_project(
        loaded.module_files().map(|f| ModuleFile {
            tree: &f.tree,
            src: &f.src,
            role: match f.kind {
                LoadedKind::Module { is_header: true } => FileRole::Header,
                // Impl modules and (never-yielded) manifests both link as Impl;
                // `module_files()` excludes manifests, so this only sees `.ck`.
                _ => FileRole::Impl,
            },
        }),
        &mut interner,
    );

    // The whole-closure stages: a loader (L1/L2), effect or link diagnostic may
    // land in ANY file of the closure — app-owned or stdlib — so this pool feeds
    // BOTH partitions below rather than only the app's.
    let mut closure_diags: Vec<Diagnostic> = Vec::new();
    closure_diags.extend(loaded.diagnostics.iter().cloned());
    closure_diags.extend(effects.diagnostics.iter().cloned());
    closure_diags.extend(linked.diagnostics.iter().cloned());

    // The injected stdlib's OWN faults, settled BEFORE the app's pool is built —
    // a broken floor makes every downstream answer about the app unsound, so the
    // type stage below is skipped entirely when this is non-empty.
    let stdlib = stdlib_faults(&loaded, app_root, stdlib_root, &closure_diags);

    let mut diags = closure_diags;
    diags.extend(parse_diagnostics_under(&loaded, app_root));
    let (body_diags, interface_ops) =
        resolve_app_bodies(&loaded, app_root, &linked, &effects.table, &mut interner);
    diags.extend(body_diags);
    // F5a — the `ckc check` path additionally runs the type checker, exactly as
    // the run path does (`compile::compile_project_object` → the emit path's
    // `typecheck_app_closure`), so `ckc check` and `ckc run` agree on whether a
    // program is well-typed. The run path bails on any app-owned parse / resolve
    // / link diagnostic *before* the type stage, so the type checker only ever
    // sees a resolution-clean closure; mirror that gate here, or the checker
    // would manufacture cascade errors over a broken parse. The corpus
    // `trap.md` reconcile (`closure_diagnostics` → `closure_load`) keeps its
    // resolution-completeness contract untouched — only the check path
    // (`closure_check_diagnostics`) folds the type stage in.
    //
    // A stdlib fault gates it too: type-checking the app against a floor that
    // did not parse manufactures cascade errors that blame the app for the
    // stdlib's breakage.
    if typecheck && stdlib.is_empty() {
        let app_resolution_clean = !diags.iter().any(|d| {
            loaded
                .path_of(d.span.file)
                .is_some_and(|p| p.starts_with(app_root))
        });
        if app_resolution_clean {
            diags.extend(crate::compile::typecheck::app_type_diagnostics(
                &loaded,
                app_root,
                harness,
                &linked,
                &effects.table,
                &mut interner,
            ));
            diags.extend(provider_di_diagnostics(
                &loaded,
                app_root,
                &linked,
                &effects.table,
                interface_ops,
                &mut interner,
            ));
        }
    }
    let diagnostics = group_diagnostics(&loaded, &diags, |p| p.starts_with(app_root));
    ClosureLoad {
        loaded,
        diagnostics,
        stdlib,
    }
}

/// Provider DI (C4) at CHECK time — the SAME decision the emit path makes, over
/// the same provider table and the same environment config, fed from the
/// resolved HIR instead of lowered Floor IR
/// (`crate::dispatch::dispatch_diagnostics`).
///
/// It used to run on the emit path ALONE, so `ckc check` called a program clean
/// and `ckc run` then refused it — the two commands disagreeing about whether a
/// program is well-formed, which is precisely what the F5a type stage exists to
/// prevent. It also made the failure **untestable**: the capability matrix
/// declares what the front end says or what a run does, and had no form for
/// "clean, then the build fails".
///
/// Both halves of the provider story are reported here: **E0502 / E0507** from
/// building the table (an unknown effect; a provider supplying no `fn` for an
/// operation), and **E0503 / E0504 / E0505** from binding each call site.
///
/// Callers gate this on the app resolving cleanly, for the same reason the type
/// stage is gated: an op whose own name did not resolve has no `OpId` to
/// dispatch, and reporting "no provider" over a broken parse is cascade noise.
fn provider_di_diagnostics(
    loaded: &LoadedProject,
    app_root: &Path,
    linked: &ck_resolve::LinkedProject,
    effects: &ck_resolve::ProjectEffectTable,
    interface_ops: Vec<crate::dispatch::OpCall>,
    interner: &mut Interner,
) -> Vec<Diagnostic> {
    let actor_provides = crate::compile::build_actor_provides(loaded);
    let providers = ck_resolve::collect_project_providers(
        crate::compile::provider_sources(loaded, &actor_provides),
        linked,
        effects,
        interner,
    );
    let lowered = crate::compile::compiler_lowered_ops(effects, interner);
    let env = crate::config::load_env_config(app_root, crate::config::DEFAULT_ENV);
    let instances = crate::instances::ProviderInstances::build(loaded);
    let mut diags = providers.diagnostics;
    diags.extend(crate::dispatch::dispatch_diagnostics(
        interface_ops,
        &providers.table,
        &instances,
        &env,
        interner,
        &lowered,
    ));
    diags
}

/// The parse diagnostics of each module file under `root`, read off the load.
/// The loader excludes them from its own `diagnostics` (its contract is the
/// structural L1/L2 checks only — `loader.rs`), so without this the
/// lexer/parser diagnostics (E0036 statement-`match`, E0048, …) the single-file
/// [`front_end`] surfaced would silently vanish from the closure reconcile.
/// They are retained per file at ingest ([`ck_load::LoadedFile::parse_diagnostics`]),
/// so this reads the diagnostics of the very lexing the loader applied — a
/// claimed exotic literal (`2026-07-20`) is its `TypedLit` here too, and no file
/// is lexed or parsed a second time.
///
/// Called for the app root *and* for the injected stdlib root: this used to be
/// app-only (`app_parse_diagnostics`), which is precisely how a syntactically
/// destroyed stdlib could report the app "clean" — see [`stdlib_faults`].
fn parse_diagnostics_under(loaded: &LoadedProject, root: &Path) -> Vec<Diagnostic> {
    loaded
        .module_files()
        .filter(|f| f.path.starts_with(root))
        .flat_map(|f| f.parse_diagnostics.iter().cloned())
        .collect()
}

/// The diagnostics that fault the **injected stdlib itself**, grouped per stdlib
/// file — the floor the app was compiled against being broken, not the app.
///
/// Every filter in this module attributes by `starts_with(app_root)` and drops
/// what does not match, because each unit reconciles against its own `trap.md`.
/// That is right for a unit's *reconcile*, and was catastrophically wrong as the
/// only rule: `ckc check` reported a project "clean" while the stdlib it had
/// just compiled against was syntactically destroyed, because the stdlib's parse
/// diagnostics were never collected (app-only) and any whole-closure diagnostic
/// landing in a stdlib file was discarded when the app's pool was grouped. A
/// probe that copies the stdlib and edits it — the recipe `CLAUDE.md` prescribes
/// for establishing what the compiler refuses — could therefore return a false
/// green, which silently invalidates the project's primary verification method.
///
/// So these are carried OUT of the app's pool, on their own channel, and every
/// entry point reports them first and refuses to answer about the app.
///
/// Two exclusions, both load-bearing:
/// - `app_root == stdlib_root` — `ckc check <stdlib>` puts the stdlib under test
///   *as the app*; its files are the app-owned ones and are already reported as
///   such. Reporting them again here would double every diagnostic.
/// - a file under BOTH roots (an app nested inside the stdlib tree) is the app's,
///   so `starts_with(app_root)` wins — a fault there is the author's, not the
///   floor's.
///
/// Body resolution is deliberately NOT run over the stdlib here: it is the one
/// stage this pass does not already compute for non-app files, and adding it
/// more than doubles the cost of every check. `tests/stdlib_type_clean.rs` gates
/// the corpus stdlib's bodies by checking it as its own app instead.
fn stdlib_faults(
    loaded: &LoadedProject,
    app_root: &Path,
    stdlib_root: &Path,
    closure_diags: &[Diagnostic],
) -> Vec<FileDiagnostics> {
    if app_root == stdlib_root {
        return Vec::new();
    }
    let mut pool = parse_diagnostics_under(loaded, stdlib_root);
    pool.extend(closure_diags.iter().cloned());
    group_diagnostics(loaded, &pool, |p| {
        p.starts_with(stdlib_root) && !p.starts_with(app_root)
    })
}

/// Run N3 body resolution for the **app-owned impl** modules against the linked
/// closure, returning their diagnostics. The injected stdlib's (or a dep's) own
/// bodies are *not* resolved here: they reconcile against their own `trap.md`,
/// so emitting their diagnostics into this app's reconcile would be wrong.
fn resolve_app_bodies(
    loaded: &LoadedProject,
    app_root: &Path,
    linked: &ck_resolve::LinkedProject,
    effects: &ck_resolve::ProjectEffectTable,
    interner: &mut Interner,
) -> (Vec<Diagnostic>, Vec<crate::dispatch::OpCall>) {
    let mut diags = Vec::new();
    let mut ops = Vec::new();
    for f in loaded.module_files() {
        let is_impl = matches!(f.kind, LoadedKind::Module { is_header: false });
        if !is_impl || !f.path.starts_with(app_root) {
            continue;
        }
        let Some(name) = f.module_name() else {
            continue;
        };
        let Some(id) = linked.modules.module(interner.intern(name)) else {
            continue;
        };
        let Some(scope) = linked.modules.scope(id) else {
            continue;
        };
        let resolved =
            resolve_module_bodies(&f.tree, &f.src, scope, &linked.modules, effects, interner);
        ops.extend(interface_ops(&resolved, f));
        diags.extend(resolved.diagnostics);
    }
    (diags, ops)
}

/// Every `Effect::op` reference one module's resolved bodies made, with the
/// span it was written at — the raw material the check path's provider DI
/// decides over (`crate::dispatch::dispatch_diagnostics`).
///
/// Read off `ResolvedBody::resolutions`, the resolver's own span → resolution
/// map, so this is the SAME binding the emit path later lowers; it is not a
/// second, parallel notion of "an interface call". Field-default initializers
/// carry bodies of their own and are included — an effect call in one is a call.
fn interface_ops(
    resolved: &ck_resolve::ResolvedModule,
    file: &ck_load::LoadedFile,
) -> Vec<crate::dispatch::OpCall> {
    // Whether an actor RECEIVER is in scope in this body (owner ruling #37(b)):
    // one of the §2a desugar's receiver marks resolves to one of the body's own
    // locals. The emit path asks the same question of the lowered body
    // (`floor_ir::Body::has_receiver`), which the lowering answered from these
    // same marks — one fact, read at two stages, never two notions.
    let has_receiver = |b: &ck_resolve::ResolvedBody| {
        file.receiver_binders.iter().any(|&(lo, hi)| {
            let span = ck_span::Span::new(
                file.file,
                ck_span::BytePos(u32::try_from(lo).unwrap_or(u32::MAX)),
                ck_span::BytePos(u32::try_from(hi).unwrap_or(u32::MAX)),
            );
            b.locals.iter().any(|l| l.span == span)
        })
    };
    resolved
        .bodies
        .iter()
        .chain(resolved.field_defaults.values())
        .flat_map(|b| {
            let receiver = has_receiver(b);
            b.resolutions.iter().filter_map(move |(span, r)| match r {
                ck_resolve::Resolution::Op(op) => Some(crate::dispatch::OpCall {
                    op: *op,
                    span: *span,
                    has_receiver: receiver,
                }),
                _ => None,
            })
        })
        .collect()
}

/// Attribute each diagnostic to its source file via the span's [`FileId`], keep
/// only those whose path `keep` accepts, and group by path (the corpus harness
/// reconciles per file). A file with no diagnostics is omitted.
///
/// One law, two callers: the app's partition (`starts_with(app_root)`) and the
/// injected stdlib's ([`stdlib_faults`]). Parameterizing the predicate is what
/// keeps the two partitions from drifting into two different grouping rules.
fn group_diagnostics(
    loaded: &LoadedProject,
    diags: &[Diagnostic],
    keep: impl Fn(&Path) -> bool,
) -> Vec<FileDiagnostics> {
    let mut by_file: BTreeMap<PathBuf, Vec<Diagnostic>> = BTreeMap::new();
    for diag in diags {
        let Some(path) = loaded.path_of(diag.span.file) else {
            continue;
        };
        if !keep(path) {
            continue;
        }
        by_file
            .entry(path.to_path_buf())
            .or_default()
            .push(diag.clone());
    }
    by_file
        .into_iter()
        .map(|(path, diagnostics)| {
            let file = loaded.files.iter().find(|f| f.path == path);
            let src = file.map(|f| f.src.clone()).unwrap_or_default();
            let written_src = file.map(|f| f.written_src.clone()).unwrap_or_default();
            FileDiagnostics {
                path,
                src,
                written_src,
                diagnostics,
            }
        })
        .collect()
}

/// Resolve every body in the file's single module, surfacing the diagnostics
/// for the loader's gate and reporting which module the file declared. A single
/// file holds exactly one module — the loop visits at most one. The resolved
/// bodies are not retained: nothing consumes them yet (execution is the codegen
/// path, not yet landed), so only their diagnostics escape. Pulled out of
/// [`load_program`] to keep it under the architectural R4 function-LoC cap.
fn resolve_file_bodies(
    tree: &SyntaxNode,
    src: &str,
    linked: &ck_resolve::LinkedProject,
    effects: &ck_resolve::ProjectEffectTable,
    interner: &mut Interner,
) -> (Option<ModuleId>, Vec<Diagnostic>) {
    let mut body_diagnostics: Vec<Diagnostic> = Vec::new();
    let mut file_module_id: Option<ModuleId> = None;
    for &module_id in &linked.file_modules {
        if let Some(scope) = linked.modules.scope(module_id) {
            let resolved =
                resolve_module_bodies(tree, src, scope, &linked.modules, effects, interner);
            body_diagnostics.extend(resolved.diagnostics);
            file_module_id = Some(module_id);
        }
    }
    (file_module_id, body_diagnostics)
}
