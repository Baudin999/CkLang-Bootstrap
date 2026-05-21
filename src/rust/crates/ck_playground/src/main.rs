//! Entry point. Throwaway dev-time inspector for the bootstrap compiler.
//! See `Cargo.toml` for scope rationale; see `docs/editor.md` for what
//! this is *not* (it is not `ck edit`).

// Crate-root lint allowances. Every entry justifies *why* this crate is
// exempt; the workspace defaults (`clippy::all = deny`,
// `clippy::pedantic = deny`) stay in force everywhere else.
//
//   needless_pass_by_value:
//     `eframe::App::update` takes `&mut eframe::Frame` by an unused mut
//     ref by trait contract; some pane helpers pass owned `egui::RichText`
//     values into builder calls where the borrow checker can't help.
//   missing_errors_doc, missing_panics_doc:
//     UI code never returns `Result`; `# Panics` docs on rendering
//     helpers add noise without telling the reader anything they don't
//     already know from the rest of the codebase.
//   module_name_repetitions:
//     `panes::source::SourcePane` is the established convention here —
//     a stutter on purpose, so grep and pane registry stay symmetric.
//   too_many_lines:
//     `eframe::App::update` and the cktest pane intentionally hold the
//     full layout in one function; splitting per-pane makes the layout
//     map harder to read.
//   cast_precision_loss, cast_possible_truncation:
//     Pixel math and grid sizing convert `usize`/`u32` to `f32` in
//     egui's natural API; values are bounded by viewport size.
//   default_trait_access:
//     Some panes call `T::default()` explicitly for readability of the
//     registry; pedantic prefers `<_>::default()` which is worse here.
//   match_same_arms, struct_excessive_bools:
//     Stylistic; this crate is throwaway and a few duplicate match arms
//     read more clearly than a refactor.
#![allow(
    clippy::needless_pass_by_value,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::module_name_repetitions,
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::default_trait_access,
    clippy::match_same_arms,
    clippy::struct_excessive_bools
)]

mod app;
mod buffer;
mod cktest_pane_state;
mod file_tree;
mod pane;
mod panes;
mod selection;
mod snapshot;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let workspace_root = locate_workspace_root();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("ck_playground"),
        ..Default::default()
    };
    eframe::run_native(
        "ck_playground",
        options,
        Box::new(move |_cc| Ok(Box::new(app::PlaygroundApp::new(workspace_root.clone())))),
    )
}

/// Walk up from the current dir looking for a `tests/` directory next
/// to a workspace `Cargo.toml`. Falls back to `.` if nothing is found —
/// the cktest pane will then show an empty list, which is the right
/// behavior for "ran outside the repo."
fn locate_workspace_root() -> PathBuf {
    let mut dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    loop {
        if dir.join("tests").is_dir() && dir.join("Cargo.toml").is_file() {
            return dir;
        }
        if dir.join("tests").is_dir() && dir.join("src/rust/Cargo.toml").is_file() {
            return dir;
        }
        if !dir.pop() {
            return std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        }
    }
}
