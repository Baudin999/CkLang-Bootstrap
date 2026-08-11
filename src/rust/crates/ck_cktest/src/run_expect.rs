//! The ```` ```run ```` block: a corpus app's **runtime** contract, declared.
//!
//! `tests/corpus/` apps are compile-checked — [`crate::TrapLine`] reconciles
//! each one's diagnostics against its `trap.md`. That says nothing about what
//! happens when the program *runs*, and until now the answer lived in one
//! hand-written Rust integration test per app: 100 files, ~21,700 lines, of
//! which 98 copies were the same harness, 83 the same "no libc symbol" list,
//! 82 the same 100 KiB size bound, and 70 the same `EXPECTED_EXIT = 42`. The
//! per-app *information* in a typical one of those files was a single number.
//!
//! `tests/corpus_test_run/<app>/run.md` is that number, authored (never
//! blessed) exactly like [`crate::TrapLine`] and [`crate::Capability`]:
//!
//! ````text
//! # Run — fib_runs
//!
//! Prose about what the app proves. Ignored by the parser.
//!
//! ```run
//! exit: 55
//! ```
//! ````
//!
//! One `exit:` line is mandatory — an app in `corpus_test_run/` that declares
//! nothing is an app nobody decided the contract for. The rest are optional and
//! appear only where an app genuinely asserts more:
//!
//! | line | meaning |
//! |---|---|
//! | `exit: 42`                    | the process exits with exactly this code |
//! | `exit: nonzero`               | it must FAIL; the exact code is not the contract |
//! | `stdout: "counted to: 5\n"`   | stdout matches this string exactly (`""` = none) |
//! | `stdout_contains: "Draw."`    | stdout holds this substring; repeatable |
//! | `stderr_contains: "arena"`    | stderr holds this substring; repeatable |
//! | `binary_max: 204800`          | override the universal size bound, WITH a reason in the prose |
//!
//! **What is deliberately NOT declarable.** Every entry in `corpus_test_run/`
//! is held to the freestanding invariant — empty `NEEDED`, empty `nm -u`, no
//! `ck_rt` / `printf` / `malloc` / `__libc` symbol, and a binary under
//! [`DEFAULT_BINARY_MAX`] — and there is no key to switch that off. It was an
//! opt-in that 83 of 100 gates happened to copy; 13 silently did not, and
//! nothing said whether those 13 were exceptions or oversights. As a universal
//! it cannot be forgotten by the next app, which is the only form of a gate
//! that actually holds (`CLAUDE.md`: a rule that is opt-in is a rule that is
//! off). `binary_max:` is the one escape hatch, and per the allow-list rule it
//! is only honest with a written justification beside it.
//!
//! Reconciliation is **strict in both directions**, the policy
//! [`crate::reconcile_diagnostic_traps`] applies to `# trap` and
//! [`crate::Capability`] applies to the matrix: an app that starts exiting 0
//! where it declared 42 fails, and so does one that starts exiting 42 where it
//! declared 0. The declaration is therefore updated in the same commit as the
//! change that moved it — the ratchet rule, not a rubber stamp.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::ParseError;

/// The two corpus roots, in resolution order: `tests/corpus/` (apps that exist
/// to be READ) then `tests/corpus_test_run/` (apps that must WORK).
pub const CORPUS_ROOTS: [&str; 2] = ["corpus", "corpus_test_run"];

/// Resolve a corpus app by name across both roots.
///
/// Every gate that uses a corpus app as a fixture needs this, and before the
/// split each one open-coded `tests/corpus/<app>` — so moving an app between
/// trees broke five unrelated gates at once. Resolving by NAME instead of by
/// path means an app can move without touching a single test.
///
/// App names are unique across the roots (`corpus.rs` asserts it). An unknown
/// name resolves against the read tree so the resulting error names a real path.
#[must_use]
pub fn corpus_app_dir(repo_root: &Path, app: &str) -> PathBuf {
    let tests = repo_root.join("tests");
    CORPUS_ROOTS
        .iter()
        .map(|root| tests.join(root).join(app))
        .find(|candidate| candidate.is_dir())
        .unwrap_or_else(|| tests.join(CORPUS_ROOTS[0]).join(app))
}

/// The universal binary-size ceiling for a `corpus_test_run/` app: 100 KiB, the
/// bound 82 of the retired per-app gates each spelled out identically. An app
/// that needs more says so with `binary_max:` and explains why in its prose.
pub const DEFAULT_BINARY_MAX: u64 = 100 * 1024;

/// What the process is required to exit with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitExpect {
    /// Exactly this code.
    Code(i32),
    /// Any nonzero code — the app must fail, but which failure is not the
    /// contract (a provider tie-break that must not resolve, say, where the
    /// exact code is the driver's business and not the app's).
    NonZero,
}

impl ExitExpect {
    /// Whether an observed exit code satisfies this expectation.
    #[must_use]
    pub const fn accepts(self, actual: i32) -> bool {
        match self {
            Self::Code(want) => actual == want,
            Self::NonZero => actual != 0,
        }
    }
}

impl fmt::Display for ExitExpect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Code(code) => write!(f, "{code}"),
            Self::NonZero => f.write_str("nonzero"),
        }
    }
}

/// One corpus app's declared runtime outcome — the body of a ```` ```run ````
/// block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunExpect {
    /// The required exit status. Mandatory.
    pub exit: ExitExpect,
    /// Exact stdout, when the app's output IS the proof.
    pub stdout: Option<String>,
    /// Substrings stdout must carry. For apps whose output is long or carries a
    /// varying part (a self-play log, a rendered board) but whose *landmarks*
    /// are the contract. Repeatable, and composable with an exact `stdout:`
    /// only if both genuinely hold.
    pub stdout_contains: Vec<String>,
    /// Substrings stderr must carry — the crash-shaped apps, whose contract is
    /// "it died, and it said why". Repeatable: a crash report is typically the
    /// raised error's type name AND its mandatory hint, and asserting them as
    /// two independent substrings says which half is missing when one is.
    pub stderr_contains: Vec<String>,
    /// An override for [`DEFAULT_BINARY_MAX`], in bytes.
    pub binary_max: Option<u64>,
}

impl RunExpect {
    /// The size ceiling that applies to this app.
    #[must_use]
    pub const fn binary_ceiling(&self) -> u64 {
        match self.binary_max {
            Some(max) => max,
            None => DEFAULT_BINARY_MAX,
        }
    }
}

impl fmt::Display for RunExpect {
    /// Renders the block body, so a mismatch can print **the exact lines to
    /// write** rather than describing them. That is what makes the record
    /// impossible to leave stale: the failure hands you the fix.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "exit: {}", self.exit)?;
        if let Some(out) = &self.stdout {
            writeln!(f, "stdout: {}", quote(out))?;
        }
        for out in &self.stdout_contains {
            writeln!(f, "stdout_contains: {}", quote(out))?;
        }
        for err in &self.stderr_contains {
            writeln!(f, "stderr_contains: {}", quote(err))?;
        }
        if let Some(max) = self.binary_max {
            writeln!(f, "binary_max: {max}")?;
        }
        Ok(())
    }
}

/// Extract the single ```` ```run ```` fenced block from a `run.md` and parse
/// it. Prose and any other fenced block are ignored, so an example can be shown
/// in the file without being read as data — the same rule `trap.md` follows.
///
/// # Errors
/// Returns a [`ParseError`] when the file holds no ```` ```run ```` block, holds
/// more than one, or the block body is malformed.
pub fn parse_run_md(text: &str) -> Result<RunExpect, ParseError> {
    let mut body = String::new();
    let mut start = 0usize;
    let mut found = false;
    let mut inside = false;
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if inside {
            if trimmed.starts_with("```") {
                inside = false;
                continue;
            }
            body.push_str(line);
            body.push('\n');
        } else if trimmed == "```run" {
            if found {
                return Err(bad(
                    idx + 1,
                    "`run.md` must hold exactly one ```run block".to_owned(),
                ));
            }
            found = true;
            inside = true;
            start = idx + 2;
        }
    }
    if inside {
        return Err(bad(start, "unterminated ```run block".to_owned()));
    }
    if !found {
        return Err(bad(
            1,
            "`run.md` holds no ```run block; every app in `corpus_test_run/` \
             must declare its runtime contract"
                .to_owned(),
        ));
    }
    parse_run_block(&body, start)
}

/// Parse the body of a ```` ```run ```` block: `key: value` lines, blank lines
/// ignored, `exit:` mandatory, each key at most once.
///
/// # Errors
/// Returns a [`ParseError`] when a line is not `key: value`, names an unknown
/// key, repeats a key, carries an unreadable payload, or when `exit:` is absent.
pub fn parse_run_block(body: &str, first_line: usize) -> Result<RunExpect, ParseError> {
    let mut exit = None;
    let mut stdout = None;
    let mut stdout_contains: Vec<String> = Vec::new();
    let mut stderr_contains: Vec<String> = Vec::new();
    let mut binary_max = None;

    for (offset, raw) in body.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let lineno = first_line + offset;
        let (key, payload) = line.split_once(':').ok_or_else(|| {
            bad(
                lineno,
                format!("a ```run line must be `<key>: <value>`, got `{line}`"),
            )
        })?;
        let payload = payload.trim();
        match key.trim() {
            "exit" => {
                once(exit.as_ref(), "exit", lineno)?;
                exit = Some(parse_exit(payload, lineno)?);
            }
            "stdout" => {
                once(stdout.as_ref(), "stdout", lineno)?;
                stdout = Some(unquote(payload, "stdout", lineno)?);
            }
            // Repeatable by design — see the field docs.
            "stdout_contains" => stdout_contains.push(unquote(payload, "stdout_contains", lineno)?),
            "stderr_contains" => stderr_contains.push(unquote(payload, "stderr_contains", lineno)?),
            "binary_max" => {
                once(binary_max.as_ref(), "binary_max", lineno)?;
                binary_max = Some(payload.parse::<u64>().map_err(|_| {
                    bad(
                        lineno,
                        format!("`binary_max:` needs a byte count, got `{payload}`"),
                    )
                })?);
            }
            other => {
                return Err(bad(
                    lineno,
                    format!(
                        "unknown ```run key `{other}`; expected one of \
                         exit / stdout / stdout_contains / stderr_contains / binary_max"
                    ),
                ));
            }
        }
    }

    let exit = exit.ok_or_else(|| {
        bad(
            first_line,
            "a ```run block must declare `exit:` — an app whose exit nobody \
             decided is an app nobody gated"
                .to_owned(),
        )
    })?;
    Ok(RunExpect {
        exit,
        stdout,
        stdout_contains,
        stderr_contains,
        binary_max,
    })
}

/// `exit: 42` / `exit: nonzero`.
fn parse_exit(payload: &str, lineno: usize) -> Result<ExitExpect, ParseError> {
    if payload == "nonzero" {
        return Ok(ExitExpect::NonZero);
    }
    payload.parse::<i32>().map(ExitExpect::Code).map_err(|_| {
        bad(
            lineno,
            format!("`exit:` needs an integer code or `nonzero`, got `{payload}`"),
        )
    })
}

/// Reject a repeated key rather than letting the last one silently win.
fn once<T>(slot: Option<&T>, key: &str, lineno: usize) -> Result<(), ParseError> {
    if slot.is_some() {
        return Err(bad(lineno, format!("`{key}:` given more than once")));
    }
    Ok(())
}

/// Read a `"..."` payload, honouring the `\n` / `\t` / `\\` / `\"` escapes an
/// expected-output string actually needs.
fn unquote(payload: &str, key: &str, lineno: usize) -> Result<String, ParseError> {
    let inner = payload
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or_else(|| {
            bad(
                lineno,
                format!("`{key}:` must be a double-quoted string, got `{payload}`"),
            )
        })?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some(other) => {
                return Err(bad(
                    lineno,
                    format!("`{key}:` has an unknown escape `\\{other}`"),
                ));
            }
            None => return Err(bad(lineno, format!("`{key}:` ends in a lone backslash"))),
        }
    }
    Ok(out)
}

/// Render a string back into the quoted form [`unquote`] reads, so a mismatch
/// message prints a line that can be pasted straight into the `run.md`.
fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn bad(line: usize, message: String) -> ParseError {
    ParseError { line, message }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_common_case_is_one_line() {
        let md = "# Run — fib_runs\n\nprose\n\n```run\nexit: 55\n```\n";
        let got = parse_run_md(md).expect("parses");
        assert_eq!(got.exit, ExitExpect::Code(55));
        assert_eq!(got.stdout, None);
        assert_eq!(got.binary_ceiling(), DEFAULT_BINARY_MAX);
    }

    #[test]
    fn stdout_escapes_survive_a_round_trip() {
        let md = "```run\nexit: 0\nstdout: \"counted to: 5\\n\"\n```\n";
        let got = parse_run_md(md).expect("parses");
        assert_eq!(got.stdout.as_deref(), Some("counted to: 5\n"));
        assert_eq!(
            got.to_string(),
            "exit: 0\nstdout: \"counted to: 5\\n\"\n",
            "Display must re-emit the exact line an author would paste back"
        );
    }

    #[test]
    fn nonzero_accepts_any_failure_but_not_success() {
        let got = parse_run_md("```run\nexit: nonzero\n```").expect("parses");
        assert!(got.exit.accepts(1) && got.exit.accepts(101));
        assert!(!got.exit.accepts(0));
    }

    #[test]
    fn a_missing_exit_is_an_error_not_a_default() {
        // The whole point: silence must not read as "exit 0 is fine".
        let err = parse_run_md("```run\nstdout: \"hi\"\n```").expect_err("no exit");
        assert!(err.message.contains("must declare `exit:`"), "{err}");
    }

    #[test]
    fn an_absent_block_is_an_error() {
        let err = parse_run_md("# Run\n\njust prose\n").expect_err("no block");
        assert!(err.message.contains("no ```run block"), "{err}");
    }

    #[test]
    fn stderr_contains_is_repeatable_so_each_half_of_a_crash_report_is_named() {
        // The crash-shaped apps assert the raised type AND its hint; as two
        // substrings the failure says which half went missing.
        let md = "```run\nexit: 101\nstdout: \"\"\n\
                  stderr_contains: \"RingFull::NoFreeBlock\"\n\
                  stderr_contains: \"ring is full\"\n```";
        let got = parse_run_md(md).expect("parses");
        assert_eq!(
            got.stderr_contains,
            vec!["RingFull::NoFreeBlock", "ring is full"]
        );
        assert_eq!(got.stdout.as_deref(), Some(""), "`\"\"` means: no output");
        assert_eq!(
            got.to_string(),
            "exit: 101\nstdout: \"\"\nstderr_contains: \"RingFull::NoFreeBlock\"\n\
             stderr_contains: \"ring is full\"\n"
        );
    }

    #[test]
    fn a_repeated_key_is_rejected_rather_than_last_one_wins() {
        let err = parse_run_md("```run\nexit: 0\nexit: 42\n```").expect_err("dup");
        assert!(err.message.contains("more than once"), "{err}");
    }

    #[test]
    fn an_unknown_key_names_the_ones_that_exist() {
        let err = parse_run_md("```run\nexit: 0\nexit_code: 3\n```").expect_err("unknown");
        assert!(err.message.contains("unknown ```run key"), "{err}");
    }

    #[test]
    fn other_fenced_blocks_are_prose_not_data() {
        let md = "```text\nexit: 999\n```\n\n```run\nexit: 42\n```\n";
        assert_eq!(
            parse_run_md(md).expect("parses").exit,
            ExitExpect::Code(42),
            "a ```text example must not be read as the declaration"
        );
    }

    #[test]
    fn two_run_blocks_are_ambiguous_and_rejected() {
        let err =
            parse_run_md("```run\nexit: 0\n```\n```run\nexit: 42\n```").expect_err("two blocks");
        assert!(err.message.contains("exactly one"), "{err}");
    }
}
