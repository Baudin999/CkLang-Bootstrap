//! All v0 panes. Each pane is a `Pane` impl; adding a new pane is one
//! file here + one entry in `App::register_panes`.

pub mod cktest;
pub mod cst;
pub mod diagnostics;
pub mod files;
pub mod module_header;
pub mod source;
pub mod tokens;
