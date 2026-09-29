//! The project's configuration: the `config { … }` blocks of `project.ck` and
//! of the active environment's `config.{env}.ck` (owner rulings, 2026-09-29).
//!
//! Both files are parsed by the one `config` production and ingested by the
//! loader ([`LoadedKind::Config`], `ck_syntax::read_config`); this module reads the
//! two blocks off the [`LoadedProject`] and merges them. `project.ck` holds the
//! defaults and the environment file overrides them: a fixed key per key, a
//! provider binding per effect. Two things are read:
//!
//! - **Provider bindings**, `Effect <- Provider` ([`EnvConfig`]). The driver's
//!   compile-time DI ([`crate::dispatch::build_op_dispatch`]) consults them
//!   ONLY to break a tie between two or more providers of one effect
//!   ([`docs/effects.md` · Resolving an effect to a provider]); a sole-impl
//!   effect never reads config.
//! - **Fixed keys**, `key: value` ([`ProjectConfig::entry`]), typed by the
//!   stdlib's `record Config` (`Config.ckh`). Today that is the two roots,
//!   `init` and `main`, and `roots.rs` checks them: every key is a declared field
//!   (**E0609**), every value names a function as `Module::fn` (**E0612**)
//!   that exists (**E0610**) and whose lifted signature is the field's `Fn`
//!   type (**E0611**, in the type stage). Acting on them, running `init` at
//!   build time and entering at `main`, is a later step; the entry is still
//!   chosen by `ck_load`'s `app_entry`.

use std::collections::HashMap;
use std::path::Path;

use ck_load::{LoadedKind, LoadedProject};
use ck_syntax::{ConfigBlock, ConfigEntry};

#[path = "config/roots.rs"]
mod roots;
pub(crate) use roots::{check, root_signature_diagnostics};

/// The environment whose `config.{env}.ck` the run/test path reads.
///
/// Fixed to `dev` for the bootstrap: greeter (and the corpus) ship
/// `config.dev.ck`, and `docs/configuration.md` reserves `CK_ENV` / a
/// `ckc run --env <name>` flag for selecting another — both marked *pending
/// design* there. This constant is the single extension point: when CLI/env
/// selection lands, derive the active env here instead of hard-coding it.
pub(crate) const DEFAULT_ENV: &str = "dev";

/// The active environment's resolution bindings — `Effect <- Provider`, keyed by
/// effect **name**, `project.ck`'s defaults overridden by `config.{env}.ck`.
/// Empty (and [`is_present`](Self::is_present) `false`) when neither file holds
/// a `config` block. Consumed by [`crate::dispatch::build_op_dispatch`] to
/// break a multi-provider tie.
#[derive(Debug, Default, Clone)]
pub(crate) struct EnvConfig {
    /// Effect name → the provider name the environment selects for it.
    bindings: HashMap<String, String>,
    /// Whether any `config` block was present — lets the ambiguity diagnostic
    /// distinguish "no config" from "config present but silent on this effect".
    present: bool,
}

impl EnvConfig {
    /// The `env` environment's bindings for the app rooted at `app_root`.
    #[must_use]
    pub(crate) fn from_loaded(loaded: &LoadedProject, app_root: &Path, env: &str) -> Self {
        let config = ProjectConfig::read(loaded, app_root, env);
        Self {
            bindings: config.bindings,
            present: config.present,
        }
    }

    /// The provider name this environment binds `effect` to, if any.
    #[must_use]
    pub(crate) fn provider_for(&self, effect: &str) -> Option<&str> {
        self.bindings.get(effect).map(String::as_str)
    }

    /// Whether a `config` block was present for the app (regardless of whether
    /// it binds any particular effect).
    #[must_use]
    pub(crate) fn is_present(&self) -> bool {
        self.present
    }
}

/// The merged configuration of one app in one environment.
#[derive(Debug, Default, Clone)]
pub(crate) struct ProjectConfig {
    /// Every fixed-key entry as written, `project.ck`'s then the environment
    /// file's — the set E0609 checks, so an unknown key is refused in either.
    written: Vec<ConfigEntry>,
    /// The entry that holds for each key: the environment file's when it
    /// writes the key, else `project.ck`'s. Source order, one per key.
    effective: Vec<ConfigEntry>,
    bindings: HashMap<String, String>,
    present: bool,
}

impl ProjectConfig {
    /// Read `<app_root>/project.ck`'s block and `<app_root>/config.{env}.ck`'s
    /// off the load, the environment's overriding.
    #[must_use]
    pub(crate) fn read(loaded: &LoadedProject, app_root: &Path, env: &str) -> Self {
        let manifest = block_of(loaded, app_root, "project.ck", LoadedKind::Manifest);
        let env_file = block_of(
            loaded,
            app_root,
            &format!("config.{env}.ck"),
            LoadedKind::Config,
        );
        let mut out = Self::default();
        for block in [&manifest, &env_file].into_iter().flatten() {
            out.present = true;
            out.written.extend(block.entries.iter().cloned());
            for entry in &block.entries {
                match out.effective.iter_mut().find(|e| e.key == entry.key) {
                    Some(slot) => *slot = entry.clone(),
                    None => out.effective.push(entry.clone()),
                }
            }
            for binding in &block.bindings {
                out.bindings
                    .insert(binding.effect.clone(), binding.provider.clone());
            }
        }
        out
    }

    /// The entry that holds for `key`, as written in whichever file won: where
    /// the driver reads a root (`init`, `main`) when it comes to act on it.
    #[must_use]
    pub(crate) fn entry(&self, key: &str) -> Option<&ConfigEntry> {
        self.effective.iter().find(|e| e.key == key)
    }
}

/// The `config` block of the file `name` directly in `app_root`, if the load
/// holds that file as `kind`.
fn block_of(
    loaded: &LoadedProject,
    app_root: &Path,
    name: &str,
    kind: LoadedKind,
) -> Option<ConfigBlock> {
    let path = app_root.join(name);
    let file = loaded
        .files
        .iter()
        .find(|f| f.kind == kind && f.path == path)?;
    let block = ck_syntax::read_config(&file.tree, &file.src);
    (!block.entries.is_empty() || !block.bindings.is_empty()).then_some(block)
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
    use std::path::PathBuf;

    use ck_load::MemFs;

    use super::*;

    const MANIFEST: &str =
        "mod Project\nconst name: String = \"app\";\nconst deps: List<String> = [];\n";

    fn load(files: &[(&str, &str)]) -> LoadedProject {
        let fs: MemFs = files
            .iter()
            .map(|(p, s)| (PathBuf::from(p), (*s).to_owned()))
            .collect();
        ck_load::load_project(&fs, Path::new("/app"), None)
    }

    #[test]
    fn reads_bindings_from_the_environment_file() {
        let loaded = load(&[
            ("/app/project.ck", MANIFEST),
            (
                "/app/config.dev.ck",
                "config {\n  Log <- FileLog,\n  Sql <- PgClient,\n}\n",
            ),
        ]);
        let cfg = EnvConfig::from_loaded(&loaded, Path::new("/app"), "dev");
        assert!(cfg.is_present());
        assert_eq!(cfg.provider_for("Log"), Some("FileLog"));
        assert_eq!(cfg.provider_for("Sql"), Some("PgClient"));
    }

    #[test]
    fn the_environment_overrides_the_manifest() {
        let manifest = format!("{MANIFEST}config {{\n  main: A::a,\n  Log <- StdoutLog,\n}}\n");
        let loaded = load(&[
            ("/app/project.ck", &manifest),
            (
                "/app/config.dev.ck",
                "config {\n  main: B::b,\n  Log <- FileLog\n}\n",
            ),
        ]);
        let cfg = ProjectConfig::read(&loaded, Path::new("/app"), "dev");
        let main = cfg.entry("main").expect("main");
        assert_eq!(
            main.path.as_deref(),
            Some(&["B".to_owned(), "b".to_owned()][..])
        );
        assert_eq!(cfg.written.len(), 2, "both writings are checked");
        assert_eq!(cfg.bindings.get("Log").map(String::as_str), Some("FileLog"));
    }

    #[test]
    fn another_environment_file_is_not_read() {
        let loaded = load(&[
            ("/app/project.ck", MANIFEST),
            ("/app/config.prod.ck", "config {\n  Log <- FileLog\n}\n"),
        ]);
        let cfg = EnvConfig::from_loaded(&loaded, Path::new("/app"), "dev");
        assert!(!cfg.is_present());
        assert_eq!(cfg.provider_for("Log"), None);
    }
}
