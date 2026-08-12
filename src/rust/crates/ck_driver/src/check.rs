//! `ckc check <dir>` rendered to **text**, not to the process's streams.
//!
//! `check_project` used to `println!` / `eprint!` as it went. That is fine for a
//! process that is the only thing running, and wrong for a resident compiler: the
//! `ckc serve` transaction that answers a `check` request runs in the *server's*
//! process, and its answer has to arrive at the *client's* stdout and stderr,
//! byte for byte, as if the client had compiled it itself.
//!
//! So the rendering is a function of its inputs and returns [`CheckText`]. The two
//! things a check's bytes depend on that are properties of the **caller's**
//! process, not the compiler's, are passed in explicitly rather than read from
//! ambient state:
//!
//! * **`bold`** — [`crate::load::stderr_style`] asks whether *stderr* is a
//!   terminal. In a server that is the server's terminal, so an interactive
//!   `ckc serve` would answer a piped client with ANSI bold in its diagnostics.
//! * **`cwd`** — the one path rule (`docs/impl/08-diagnostics.md`) prints a
//!   diagnostic's file relative to the current directory when it lies beneath it.
//!   The server's cwd is wherever it was started, which is not where the user is.
//!
//! The CLI passes its own two; the server passes the client's, carried in the
//! request. Neither path has a second copy of the rendering logic — which is the
//! point, and is why [`project_text`] is **public**: `tests/serve_equivalence.rs`
//! builds its fresh-process baseline through this exact function, so a served
//! check is compared against the real thing rather than against a second
//! rendering that could drift into agreeing with it.
//!
//! `bold` rather than a `ck_diag::Style` because that is what crosses the wire,
//! and because it keeps this entry spellable without naming a second crate.

use std::fmt::Write as _;
use std::path::Path;

use ck_diag::Style;

use crate::load;

/// What one `ckc check <dir>` produced: the exact bytes for each stream, and
/// whether the app checked clean.
///
/// Stream *order* is not modelled — stdout and stderr are separate destinations,
/// and the caller writes each whole. That is already how the pre-extraction code
/// behaved (its `rendered` stderr buffer was emitted after the loop that wrote
/// stdout), so this is a restatement, not a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckText {
    /// Everything bound for stdout: the trap blocks, or the "is clean" line.
    pub stdout: String,
    /// Everything bound for stderr: the rendered diagnostics, or the
    /// vacuous-green refusal.
    pub stderr: String,
    /// `true` when the app raised no diagnostic — the exit-0 condition.
    pub clean: bool,
}

/// Render the project-closure check for the app rooted at `dir` (app + injected
/// `stdlib`) to text.
///
/// `traps` selects the `trap.md` block form (resolution-only, the corpus
/// reconcile's contract) over the rendered-diagnostic form (resolution **plus**
/// the type checker, so `ckc check` agrees with `ckc run` on well-typedness) —
/// the same fork, and the same two loaders, the CLI has always taken.
///
/// `bold` and `cwd` are the caller's, never this process's; see the module note.
///
/// Guards against the vacuous-green failure mode (debt #58): a closure that
/// attributed zero app-owned files saw nothing of the app, so an empty diagnostic
/// list means "nothing was checked", not "clean".
#[must_use]
pub fn project_text(dir: &Path, stdlib: &Path, traps: bool, bold: bool, cwd: &Path) -> CheckText {
    let style = if bold { Style::Bold } else { Style::Plain };
    let closure = if traps {
        load::closure_diagnostics(dir, stdlib)
    } else {
        load::closure_check_diagnostics(dir, stdlib)
    };
    // The floor first. A stdlib that does not itself compile makes every answer
    // about the app unsound, so this is a hard refusal to report on the app at
    // all — not an extra diagnostic appended to the app's own. `traps` does not
    // exempt it: a `trap.md` reconciled against a broken floor is a recorded
    // lie. (This is the defect that let `ckc check` print "is clean" over a
    // syntactically destroyed stdlib — see `load::stdlib_faults`.)
    if let Some(rendered) = load::render_stdlib_faults(&closure.stdlib, style, Some(cwd)) {
        return CheckText {
            stdout: String::new(),
            stderr: rendered,
            clean: false,
        };
    }
    if closure.app_file_count == 0 {
        return CheckText {
            stdout: String::new(),
            stderr: format!(
                "ckc: check found no source files under `{}` — refusing to report a vacuous clean\n",
                dir.display()
            ),
            clean: false,
        };
    }
    let mut clean = true;
    let mut stdout = String::new();
    let mut stderr = String::new();
    for file in &closure.diagnostics {
        if file.diagnostics.is_empty() {
            continue;
        }
        clean = false;
        if traps {
            // Two passes, ONE trap block: a diagnostic anchored to the
            // author's WRITTEN text (`ck_load::is_desugar_native` — a
            // destructuring binder the desugar cannot splice, an unhandled
            // send, …) computes its `line, col` off `written_src`; anything
            // else (parser / resolver / type-checker) off the ordinary
            // `src` — the desugar's GENERATED text once this page declares
            // an actor. Concatenating keeps the ONE-heading trap.md shape.
            let (written, rest): (Vec<_>, Vec<_>) = file
                .diagnostics
                .iter()
                .cloned()
                .partition(|d| ck_load::is_desugar_native(d.code));
            let mut traps = ck_cktest::diagnostics_to_traps(&written, &file.written_src);
            traps.extend(ck_cktest::diagnostics_to_traps(&rest, &file.src));
            stdout.push_str(&trap_block(&file_label(&file.path), &traps));
        } else {
            // One blank line between rendered files, matching the blank line
            // between windows within one file.
            if !stderr.is_empty() {
                stderr.push('\n');
            }
            let path_str = load::display_path_from(&file.path, cwd);
            stderr.push_str(&load::render_file_split(
                &file.diagnostics,
                &path_str,
                &file.src,
                &file.written_src,
                style,
            ));
        }
    }
    if clean {
        // `write!` into a `String` is infallible; the `Result` is discarded for
        // the same reason `std` documents it as such.
        let _ = writeln!(stdout, "ckc: {} is clean", dir.display());
    }
    CheckText {
        stdout,
        stderr,
        clean,
    }
}

/// One `trap.md` block: a `### <File>` heading and a ```` ```trap ```` fence
/// holding the lowered `E####: line, col` lines (an empty fence = clean).
pub(crate) fn trap_block(file_name: &str, traps: &[ck_cktest::TrapLine]) -> String {
    let mut out = format!("### {file_name}\n\n```trap\n");
    for trap in traps {
        let _ = writeln!(out, "{trap}");
    }
    out.push_str("```\n\n");
    out
}

/// A path's file name for a `### <File>` heading, falling back to the full path.
pub(crate) fn file_label(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .map_or_else(|| path.display().to_string(), ToOwned::to_owned)
}
