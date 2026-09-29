//! **L2** — discover one unit's module files and pair `.ckh`/`.ck` by stem: a
//! filename that disagrees with its `mod Name` line is **E0603**; a header
//! that declares functions but has no impl file is **E0404**. Split from
//! `loader.rs` for the R3 file-LoC cap.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ck_diag::Diagnostic;
use ck_span::{FileId, Span};
use ck_syntax::{DeclHead, ModuleHeader, SyntaxNode, child_nodes};

use crate::FileSystem;

use super::{Ctx, LoadedKind};

impl Ctx<'_> {
    /// The page at `path`: the one already ingested, else read and ingested as
    /// `kind`, so a page the roster read ahead of the walk is not loaded twice.
    /// `None` when the file is absent.
    pub(crate) fn page(
        &mut self,
        fs: &dyn FileSystem,
        path: PathBuf,
        kind: LoadedKind,
    ) -> Option<FileId> {
        if let Some(f) = self.files.iter().find(|f| f.path == path) {
            return Some(f.file);
        }
        let src = fs.read(&path).ok()?;
        Some(self.ingest(path, src, kind))
    }
}

/// Discover and pair one unit's module files (L2). The module directory is
/// `<root>/src` when present, else `<root>`.
pub(super) fn discover_modules(fs: &dyn FileSystem, root: &Path, ctx: &mut Ctx<'_>) {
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

/// Ingest every `<root>/config.{env}.ck` of the ENTRY project as
/// [`LoadedKind::Config`], so each environment's file parses under the one
/// `config` production and reports its errors like any page. Which environment
/// is active is the driver's choice (`ck_driver::config`); a dependency's
/// environment files configure nothing and are not read.
pub(super) fn read_env_configs(fs: &dyn FileSystem, root: &Path, ctx: &mut Ctx<'_>) {
    let mut paths: Vec<PathBuf> = fs
        .read_dir(root)
        .into_iter()
        .flatten()
        .filter(|e| !e.is_dir)
        .map(|e| e.path)
        .filter(|p| {
            has_extension(p, "ck")
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("config."))
        })
        .collect();
    paths.sort();
    for path in paths {
        ctx.page(fs, path, LoadedKind::Config);
    }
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
/// the `project.ck` manifest nor a `config.{env}.ck`. Every other name is a
/// module, `Program.ck` included (owner ruling, 2026-09-29).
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
pub(super) fn module_header_name(tree: &SyntaxNode, src: &str) -> Option<(String, Span)> {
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
