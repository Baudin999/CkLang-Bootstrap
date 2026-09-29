//! `init` at build time (`docs/12-init.md`): run the root `project.ck`'s
//! `config` names as `init`, and write the record it returns below the fence.
//!
//! [`settle`] is the whole of it, and `build`, `run` and `outcome`'s run
//! entry call it before they compile `main`. `check`, `sizes` and `test` do
//! not: `check` answers what the source says as it stands and must neither run
//! a program nor write one, and a test run binds its own providers, where
//! `init` would reach the production ones.
//!
//! 1. Nothing happens unless `config` names `init` (owner ruling). The type
//!    checker is the gate: the fn exists (E0610) and answers a record
//!    `project.ck` declares (E0611). There is no comparison with the value
//!    already below the fence; the build writes what `init` returns.
//! 2. The init program is the project closure, with a reporter appended in
//!    memory to `init`'s page ([`answer`]) and entered there instead of at
//!    `main`. It is linked into a scratch directory and run natively, in the
//!    project directory, so `init` reads the files beside `project.ck`.
//! 3. A nonzero exit (a raise is 101) fails the build with `init`'s own
//!    output, and the fence is not touched.
//! 4. Otherwise the answer is written below the marker ([`fence`]), only when
//!    it differs from what is there, so a rebuild over unchanged inputs leaves
//!    `project.ck` byte-identical and its mtime alone.
//!
//! The bootstrap's limits are refused by name: a record field of a type other
//! than [`answer::ACCEPTED`], and a project that declares `instances`, whose
//! init program would need the boot the reporter does not run.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ck_codegen::BackendOpt;
use ck_load::{DiskFs, FileSystem, LoadedFile, LoadedKind, LoadedProject};
use ck_syntax::{DeclHead, FnDecl, child_nodes, written_text};

use crate::compile::{self, CompileError};
use crate::config::{DEFAULT_ENV, ProjectConfig};

#[path = "init/answer.rs"]
mod answer;
#[path = "init/fence.rs"]
mod fence;
pub use fence::MARKER;

use answer::{Field, Scalar};

/// What [`settle`] did.
#[derive(Debug)]
pub enum Settled {
    /// `config` names no `init`; nothing ran and nothing was written.
    NotNamed,
    /// `init` ran and its answer is below the fence.
    Ran {
        /// Whether `project.ck` was rewritten; `false` when the fence already
        /// held the answer.
        wrote: bool,
        /// What `init` itself wrote to standard output, the reporter's lines
        /// taken off.
        stdout: Vec<u8>,
        /// What `init` wrote to standard error.
        stderr: Vec<u8>,
    },
}

/// Why [`settle`] stopped the build. In every case `project.ck` is untouched.
#[derive(Debug)]
pub enum InitError {
    /// The init program did not compile. The front end's refusals are the
    /// same ones `main`'s compile would raise over the same closure.
    Compile(CompileError),
    /// `init` ran and exited nonzero: 101 for a raise, 128 + n for signal n.
    Failed {
        /// The root as `config` names it, `Setup::measure`.
        root: String,
        code: i32,
        stdout: String,
        stderr: String,
    },
    /// The build refused before running anything, or could not read the
    /// answer back; the message says which and why.
    Refused(String),
}

impl std::fmt::Display for InitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Compile(e) => write!(f, "{e}"),
            Self::Failed {
                root,
                code,
                stdout,
                stderr,
            } => {
                write!(
                    f,
                    "ckc: `init` ({root}) exited {code}, so the build stopped and the \
                     fence in `project.ck` is untouched"
                )?;
                for text in [stdout, stderr] {
                    if !text.trim().is_empty() {
                        write!(f, "\n{}", text.trim_end())?;
                    }
                }
                Ok(())
            }
            Self::Refused(m) => write!(f, "ckc: init: {m}"),
        }
    }
}

impl std::error::Error for InitError {}

/// Run `init` for the project at `app_root` (canonical) and write its answer
/// below the fence, as the module docs describe.
///
/// # Errors
/// [`InitError`]; `project.ck` is untouched whenever one is returned.
pub fn settle(app_root: &Path, stdlib_root: &Path, opt: BackendOpt) -> Result<Settled, InitError> {
    let loaded = ck_load::load_project(&DiskFs, app_root, None);
    let config = ProjectConfig::read(&loaded, app_root, DEFAULT_ENV);
    let Some(entry) = config.entry("init") else {
        return Ok(Settled::NotNamed);
    };
    let Some([module, func]) = entry.path.as_deref() else {
        return Err(front_end_refusal(app_root, stdlib_root, opt));
    };
    let root = format!("{module}::{func}");
    let Some((page, decl)) = init_page(&loaded, app_root, module, func) else {
        return Err(front_end_refusal(app_root, stdlib_root, opt));
    };
    let Some((record, fields)) = answered_record(&loaded, page, decl)? else {
        return Err(front_end_refusal(app_root, stdlib_root, opt));
    };
    if !loaded.roster.is_empty() {
        return Err(InitError::Refused(format!(
            "`{root}` cannot run: this project declares `instances`, and the bootstrap \
             runs `init` without the boot that starts them"
        )));
    }
    // A fence the build could not write is refused before anything runs.
    read_manifest(app_root).and_then(|text| {
        fence::rewrite(&text, "")
            .map(drop)
            .map_err(InitError::Refused)
    })?;
    if compile::find_fn(&page.tree, &page.src, answer::REPORTER).is_some() {
        return Err(InitError::Refused(format!(
            "`{module}` declares `fn {}`, the name the build gives the fn that runs `init`",
            answer::REPORTER
        )));
    }
    let on_disk = std::fs::read_to_string(&page.path).map_err(|e| {
        InitError::Refused(format!("could not read `{}`: {e}", page.path.display()))
    })?;
    let overlay = Overlay {
        page: page.path.clone(),
        text: on_disk + &answer::reporter(func, &fields),
    };
    let files = crate::load::Files {
        tests: false,
        fs: &overlay,
    };
    let entry = (module.clone(), answer::REPORTER.to_owned());
    let object = compile::compile_closure(app_root, stdlib_root, opt, Some((files, entry)))
        .map_err(InitError::Compile)?
        .object;
    let output = run_native(&object, app_root)?;
    if output.code != 0 {
        return Err(InitError::Failed {
            root,
            code: output.code,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    let answer = answer::parse(&output.stdout, &fields).map_err(InitError::Refused)?;
    let values: Vec<(String, String)> = fields
        .into_iter()
        .map(|f| f.name)
        .zip(answer.values)
        .collect();
    let wrote = write_fence(app_root, &fence::render(&record, &values))?;
    Ok(Settled::Ran {
        wrote,
        stdout: answer.own_output,
        stderr: output.stderr,
    })
}

/// [`settle`] for the verbs a person runs (`build`, `run`): `init`'s own
/// output is passed through, and a rewritten fence is said on stderr.
///
/// # Errors
/// As [`settle`].
pub fn settle_and_echo(
    app_root: &Path,
    stdlib_root: &Path,
    opt: BackendOpt,
) -> Result<(), InitError> {
    use std::io::Write as _;
    if let Settled::Ran {
        wrote,
        stdout,
        stderr,
    } = settle(app_root, stdlib_root, opt)?
    {
        let _ = std::io::stdout().write_all(&stdout);
        let _ = std::io::stderr().write_all(&stderr);
        if wrote {
            eprintln!(
                "ckc: init wrote the fence in {}",
                app_root.join("project.ck").display()
            );
        }
    }
    Ok(())
}

/// The app-owned impl page declaring `module`'s `fn func`, and that fn.
fn init_page<'a>(
    loaded: &'a LoadedProject,
    app_root: &Path,
    module: &str,
    func: &str,
) -> Option<(&'a LoadedFile, FnDecl<'a>)> {
    loaded
        .module_files()
        .filter(|f| {
            matches!(f.kind, LoadedKind::Module { is_header: false })
                && f.path.starts_with(app_root)
                && f.module_name() == Some(module)
        })
        .find_map(|f| Some((f, compile::find_fn(&f.tree, &f.src, func)?)))
}

/// The record `decl` answers, read off its declaration in `project.ck`, with
/// each field's scalar. `Ok(None)` when it is not such a record: that is the
/// type checker's E0611, which the caller surfaces.
///
/// # Errors
/// [`InitError::Refused`] for a field of a type the bootstrap cannot carry.
fn answered_record(
    loaded: &LoadedProject,
    page: &LoadedFile,
    decl: FnDecl<'_>,
) -> Result<Option<(String, Vec<Field>)>, InitError> {
    let Some(ret) = decl.return_type() else {
        return Ok(None);
    };
    let written = written_text(ret.node(), &page.src);
    let name = written.rsplit("::").next().unwrap_or(&written).to_owned();
    let Some(manifest) = loaded.files.iter().find(|f| f.kind == LoadedKind::Project) else {
        return Ok(None);
    };
    let src = &manifest.src;
    let Some(record) = child_nodes(&manifest.tree).find_map(|n| match DeclHead::from_node(n) {
        Some(DeclHead::Record(r)) if r.name().is_some_and(|t| t.text(src) == name) => Some(r),
        _ => None,
    }) else {
        return Ok(None);
    };
    let mut fields = Vec::new();
    for field in record.fields() {
        let (Some(field_name), Some(ty)) = (field.name(), field.ty()) else {
            return Ok(None);
        };
        let written = written_text(ty.node(), src);
        let Some(scalar) = Scalar::from_written(&written) else {
            let line = src[..field_name.span.start.0 as usize].lines().count();
            return Err(InitError::Refused(format!(
                "`project.ck` line {line}: the bootstrap writes a fence field of type {}, \
                 and `{}: {written}` is not one",
                answer::ACCEPTED,
                field_name.text(src)
            )));
        };
        fields.push(Field {
            name: field_name.text(src).to_owned(),
            scalar,
        });
    }
    Ok(Some((name, fields)))
}

/// The front end's own refusal of a `config` whose `init` does not name a
/// record-answering fn: compile the program as `main`'s build would, and
/// hand back what it raises.
fn front_end_refusal(app_root: &Path, stdlib_root: &Path, opt: BackendOpt) -> InitError {
    match compile::compile_project_program(app_root, stdlib_root, opt) {
        Err(e) => InitError::Compile(e),
        Ok(_) => InitError::Refused(
            "`init` names no fn answering a record `project.ck` declares, and the front \
             end raised nothing; this is a defect in `ckc`"
                .to_owned(),
        ),
    }
}

/// Write `rendered` below the fence of `<app_root>/project.ck` when it is not
/// what is there already. Returns whether the file was written.
fn write_fence(app_root: &Path, rendered: &str) -> Result<bool, InitError> {
    let path = app_root.join("project.ck");
    let text = read_manifest(app_root)?;
    match fence::rewrite(&text, rendered).map_err(InitError::Refused)? {
        None => Ok(false),
        Some(new) => std::fs::write(&path, new)
            .map(|()| true)
            .map_err(|e| InitError::Refused(format!("could not write `{}`: {e}", path.display()))),
    }
}

/// `<app_root>/project.ck`, as the disk holds it now.
fn read_manifest(app_root: &Path) -> Result<String, InitError> {
    let path = app_root.join("project.ck");
    std::fs::read_to_string(&path)
        .map_err(|e| InitError::Refused(format!("could not read `{}`: {e}", path.display())))
}

/// The finished init process.
struct Output {
    code: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Link `object` into a scratch directory, run it with `cwd` as its working
/// directory and no stdin, and remove the scratch directory.
fn run_native(object: &[u8], cwd: &Path) -> Result<Output, InitError> {
    use std::os::unix::process::ExitStatusExt as _;
    /// One scratch directory per init program this process links.
    static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let crt = crate::link::find_crt().ok_or_else(|| {
        InitError::Refused(
            "the freestanding crt `ck_start.o` was not found next to `ckc`".to_owned(),
        )
    })?;
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let scratch = std::env::temp_dir().join(format!("ck-init-{}-{seq}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch)
        .map_err(|e| InitError::Refused(format!("could not create a scratch dir: {e}")))?;
    let ran = crate::link::link_executable_freestanding_at(object, &crt, &scratch, "init")
        .map_err(|e| InitError::Refused(e.to_string()))
        .and_then(|binary| {
            Command::new(binary)
                .current_dir(cwd)
                .stdin(Stdio::null())
                .output()
                .map_err(|e| InitError::Refused(format!("could not run the init program: {e}")))
        });
    let _ = std::fs::remove_dir_all(&scratch);
    let out = ran?;
    Ok(Output {
        code: out
            .status
            .code()
            .unwrap_or_else(|| 128 + out.status.signal().unwrap_or(0)),
        stdout: out.stdout,
        stderr: out.stderr,
    })
}

/// The disk, except for one page read as `text`: `init`'s page with the
/// reporter appended. Nothing is written; the page on disk is the author's.
struct Overlay {
    page: PathBuf,
    text: String,
}

impl FileSystem for Overlay {
    fn read(&self, path: &Path) -> std::io::Result<String> {
        if path == self.page {
            Ok(self.text.clone())
        } else {
            DiskFs.read(path)
        }
    }

    fn read_dir(&self, dir: &Path) -> std::io::Result<Vec<ck_load::DirEntry>> {
        DiskFs.read_dir(dir)
    }
}

#[cfg(test)]
#[path = "init/tests.rs"]
mod tests;
