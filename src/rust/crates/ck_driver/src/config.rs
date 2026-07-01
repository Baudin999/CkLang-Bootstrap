//! The per-environment resolution config — `config.{env}.ck`, the tie-breaker
//! that picks one provider when an interface effect has two or more (slice E1).
//!
//! `config.{env}.ck` is CkLang data (like the `project.ck` manifest — see
//! `crate::load`), and per [`docs/configuration.md`] it answers exactly one
//! question: *which implementation runs?* Its only content is
//! `config { Effect <- Provider (, …)* }` bindings — "inject this provider for
//! this interface, in this environment." The loader deliberately **excludes**
//! `config.*` from the module closure (`ck_load::loader::is_module_source`), so
//! this file parses it *separately*, the same way [`ck_load::manifest`] parses
//! `project.ck` — it is configuration, not a module.
//!
//! # Scope (E1)
//!
//! This reads *only* the `Effect <- Provider` resolution bindings, into a name→
//! name map the driver's compile-time DI ([`crate::dispatch::build_op_dispatch`])
//! consults to break a multi-provider tie. Per the locked algorithm
//! ([`docs/effects.md` · Resolving an effect to a provider], memory
//! `project_provider_binding_config`) config exists **only** to break the
//! two-or-more case; a sole-impl effect never consults it. The `.env` *values*
//! layer (`docs/configuration.md`) is a separate, later concern and is not
//! touched here.
//!
//! The parse is intentionally minimal and tolerant (mirroring the shallow
//! manifest extractor): it tokenises through the lexer — so comments and
//! whitespace fall away — and records every `Ident <- Ident` pair it sees. The
//! `<-` binding operator lexes as two tokens, [`SyntaxKind::LAngle`] then
//! [`SyntaxKind::Minus`] (the lexer has `->`/`=>` but no single `<-` token), so
//! the scan matches the four-token window `Ident LAngle Minus Ident`.

use std::collections::HashMap;
use std::path::Path;

use ck_lex::{SyntaxKind, Token, lex};
use ck_span::FileId;

/// The environment whose `config.{env}.ck` the run/test path reads.
///
/// Fixed to `dev` for the bootstrap: greeter (and the corpus) ship
/// `config.dev.ck`, and `docs/configuration.md` reserves `CK_ENV` / a
/// `ckc run --env <name>` flag for selecting another — both marked *pending
/// design* there. This constant is the single extension point: when CLI/env
/// selection lands, derive the active env here instead of hard-coding it.
pub(crate) const DEFAULT_ENV: &str = "dev";

/// The active environment's resolution bindings — `Effect <- Provider`, keyed by
/// effect **name**. Built by [`load_env_config`] from `config.{env}.ck`; empty
/// (and [`is_present`](Self::is_present) `false`) when the app ships no such
/// file. Consumed by [`crate::dispatch::build_op_dispatch`] to break a
/// multi-provider tie.
#[derive(Debug, Default, Clone)]
pub(crate) struct EnvConfig {
    /// Effect name → the provider name the environment selects for it.
    bindings: HashMap<String, String>,
    /// Whether a `config.{env}.ck` file existed — lets the ambiguity diagnostic
    /// distinguish "no config file" from "config present but silent on this
    /// effect".
    present: bool,
}

impl EnvConfig {
    /// The provider name this environment binds `effect` to, if any.
    #[must_use]
    pub(crate) fn provider_for(&self, effect: &str) -> Option<&str> {
        self.bindings.get(effect).map(String::as_str)
    }

    /// Whether a `config.{env}.ck` file was present for the app (regardless of
    /// whether it binds any particular effect).
    #[must_use]
    pub(crate) fn is_present(&self) -> bool {
        self.present
    }
}

/// Load the `env` environment's resolution bindings for the app rooted at
/// `app_root`. Reads `<app_root>/config.{env}.ck`; an **absent** file yields an
/// empty [`EnvConfig`] (a sole-impl app needs no config, so absence is not an
/// error here — the ambiguity is diagnosed later, only if a multi-provider tie
/// actually needs breaking). A present-but-malformed file simply contributes the
/// well-formed `Ident <- Ident` pairs it does contain.
#[must_use]
pub(crate) fn load_env_config(app_root: &Path, env: &str) -> EnvConfig {
    let path = app_root.join(format!("config.{env}.ck"));
    let Ok(src) = std::fs::read_to_string(&path) else {
        return EnvConfig::default();
    };
    EnvConfig {
        bindings: parse_bindings(&src),
        present: true,
    }
}

/// Extract every `Effect <- Provider` binding from a `config.{env}.ck` source.
///
/// Tokenises `src` (dropping trivia — whitespace and the file's `//` prose) and
/// records each four-token window `Ident LAngle Minus Ident` as
/// `effect → provider`. This is deliberately shape-driven rather than a full
/// grammar: the file's only meaningful content is those bindings, so matching the
/// `A <- B` window reads them all without a parser for the `config { … }` block.
fn parse_bindings(src: &str) -> HashMap<String, String> {
    let lexed = lex(FileId(0), src);
    let significant: Vec<&Token> = lexed.tokens.iter().filter(|t| !is_trivia(t.kind)).collect();
    let text = |t: &Token| src[t.span.start.to_usize()..t.span.end.to_usize()].to_owned();

    let mut bindings = HashMap::new();
    for window in significant.windows(4) {
        if window[0].kind == SyntaxKind::Ident
            && window[1].kind == SyntaxKind::LAngle
            && window[2].kind == SyntaxKind::Minus
            && window[3].kind == SyntaxKind::Ident
        {
            bindings.insert(text(window[0]), text(window[3]));
        }
    }
    bindings
}

/// Whether `kind` is trivia (whitespace, newline, or any comment) — content the
/// binding scan skips. Mirrors `ck_syntax`'s private `is_trivia`; the config
/// scan needs a contiguous significant-token stream so the `A <- B` window is not
/// split by an intervening comment or newline.
const fn is_trivia(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace
            | SyntaxKind::Newline
            | SyntaxKind::LineComment
            | SyntaxKind::BlockComment
            | SyntaxKind::DocComment
            | SyntaxKind::ProseBlock
    )
}

#[cfg(test)]
impl EnvConfig {
    /// Build an [`EnvConfig`] directly from `(effect, provider)` pairs, for the
    /// dispatch-algorithm unit tests (which exercise the tie-break without a
    /// real `config.{env}.ck` on disk).
    pub(crate) fn for_test(bindings: &[(&str, &str)], present: bool) -> Self {
        Self {
            bindings: bindings
                .iter()
                .map(|(effect, provider)| ((*effect).to_owned(), (*provider).to_owned()))
                .collect(),
            present,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_single_binding() {
        let map = parse_bindings("config {\n  Log <- StdoutLog\n}\n");
        assert_eq!(map.get("Log").map(String::as_str), Some("StdoutLog"));
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn reads_multiple_comma_separated_bindings() {
        let map = parse_bindings("config {\n  Log <- FileLog,\n  Sql <- PgClient,\n}\n");
        assert_eq!(map.get("Log").map(String::as_str), Some("FileLog"));
        assert_eq!(map.get("Sql").map(String::as_str), Some("PgClient"));
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn comments_and_whitespace_do_not_split_a_binding() {
        // The greeter-shaped file: heavy `//` prose around one binding.
        let src =
            "// a comment\nconfig {\n  // among { StdoutLog, FileLog }\n  Log <- StdoutLog\n}\n";
        let map = parse_bindings(src);
        assert_eq!(map.get("Log").map(String::as_str), Some("StdoutLog"));
        assert_eq!(map.len(), 1, "prose lines contribute no spurious bindings");
    }

    #[test]
    fn absent_file_yields_empty_not_present() {
        let cfg = load_env_config(Path::new("/nonexistent-app-dir"), "dev");
        assert!(!cfg.is_present());
        assert_eq!(cfg.provider_for("Log"), None);
    }
}
