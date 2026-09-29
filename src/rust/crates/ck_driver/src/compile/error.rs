//! [`CompileError`], split from `mod.rs` for the R3 file-LoC cap when the
//! build-time `init` program (`crate::init`) joined the compile entries.

use super::MonoError;

/// A failure to compile a `.ck` file to object bytes.
#[derive(Debug)]
pub enum CompileError {
    /// The file could not be read, or the front-end / type-check cascade raised
    /// diagnostics. Carries a rendered, ready-to-print message.
    FrontEnd(String),
    /// The file resolved cleanly but declares no `main` function to run.
    NoMain(String),
    /// A driver-level monomorphization / stamping failure (LC6): a generic call
    /// with no manifest instantiation, an unsubstituted type variable, a
    /// cross-instantiation self-recursion, or a stamp explosion. A *driver*
    /// decision, not a backend one — split out of [`Self::Codegen`] so that
    /// variant can carry the real `ck_codegen::CodegenError`. Carries the pass
    /// error **itself**, not its rendered text, for the same reason
    /// [`Self::Lowering`] does: the capability matrix pins the cell to
    /// [`MonoError::kind`], never to a substring of the message.
    Monomorphize(MonoError),
    /// F1 lowering (HIR → Floor IR) refused a construct. Carries the pass error
    /// **itself**, not its rendered text, so a caller can match on the reason
    /// (`ck_lower::LowerError::kind`) rather than on prose — the capability
    /// matrix (`tests/capability/`) pins cells to the variant.
    Lowering(ck_lower::LowerError),
    /// `main`'s body is outside the F2 Cranelift subset (or another codegen
    /// failure). Carries the backend error itself, for the same reason
    /// [`Self::Lowering`] does.
    Codegen(ck_codegen::CodegenError),
    /// A single `.ck` file declares an `actor`: the actor lifecycle is the
    /// stdlib's CkLang floor, which a single-file compile has no closure to
    /// resolve. (`ckc test` no longer lands here — the test path compiles
    /// again; see [`test_compile::compile_tests_object`].)
    ActorRuntimeRemoved,
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FrontEnd(m) | Self::NoMain(m) => write!(f, "{m}"),
            Self::Monomorphize(e) => write!(f, "{e}"),
            Self::Lowering(e) => write!(f, "ckc: lowering failed: {e}"),
            Self::Codegen(e) => write!(f, "ckc: codegen failed: {e}"),
            Self::ActorRuntimeRemoved => write!(
                f,
                "ckc: the actor runtime is being re-expressed in CkLang and does not run yet"
            ),
        }
    }
}

impl std::error::Error for CompileError {}
