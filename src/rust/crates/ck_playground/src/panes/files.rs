//! File-tree pane. Walks the workspace root for `.ck` / `.cktest` files,
//! shows them in a collapsing tree on the left side, and loads the
//! clicked file into the buffer.
//!
//! State lives in the pane (mirrors `CktestPane`): the tree itself, the
//! set of expanded directories, the currently-loaded file path, and any
//! IO error from the last load attempt.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::file_tree::FileNode;
use crate::pane::{Pane, PaneCtx};

pub struct FilesPane {
    workspace_root: PathBuf,
    root: FileNode,
    expanded: HashSet<PathBuf>,
    current: Option<PathBuf>,
    /// Status message from the last load — error in red, success info
    /// (e.g. "page 1/3 of foo.cktest") in muted color.
    status: Option<Status>,
}

enum Status {
    Error(String),
    Info(String),
}

impl FilesPane {
    #[must_use]
    pub fn new(workspace_root: PathBuf) -> Self {
        let root = FileNode::build(&workspace_root);
        // Default-expand the root directory so the tree shows content on
        // first open without a click.
        let mut expanded = HashSet::new();
        expanded.insert(workspace_root.clone());
        Self {
            workspace_root,
            root,
            expanded,
            current: None,
            status: None,
        }
    }

    fn refresh(&mut self) {
        self.root = FileNode::build(&self.workspace_root);
    }

    fn load_into_buffer(&mut self, path: &Path, ctx: &mut PaneCtx<'_>) {
        let raw = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(err) => {
                self.status = Some(Status::Error(format!("{}: {err}", path.display())));
                return;
            }
        };

        // `.cktest` fixtures contain `# page:` / `# expected:` markers
        // that aren't CkLang — feeding the raw file to the lexer would
        // flood the diagnostics pane with E0001 on every `#`. Route
        // through the cktest parser and load just the first page's
        // source. Multi-page fixtures lose pages 2..N here; revisit if
        // the playground needs a page selector.
        let is_cktest = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("cktest"));

        if is_cktest {
            match ck_cktest::parse(&raw) {
                Ok(fixture) => {
                    if let Some(first) = fixture.pages.first() {
                        ctx.buffer.set_text(first.source.clone());
                        let total = fixture.pages.len();
                        self.status =
                            Some(Status::Info(format!("page 1/{total} — {}", first.path)));
                    } else {
                        ctx.buffer.set_text(String::new());
                        self.status = Some(Status::Info(
                            "cktest has no `# page:` blocks; buffer cleared".to_owned(),
                        ));
                    }
                }
                Err(err) => {
                    self.status = Some(Status::Error(format!("cktest parse failed: {err}")));
                    return;
                }
            }
        } else {
            ctx.buffer.set_text(raw);
            self.status = None;
        }
        self.current = Some(path.to_path_buf());
    }
}

impl Pane for FilesPane {
    fn id(&self) -> &'static str {
        "files"
    }
    fn title(&self) -> &'static str {
        "Files"
    }
    fn render(&mut self, ui: &mut egui::Ui, ctx: &mut PaneCtx<'_>) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(self.workspace_root.display().to_string())
                    .small()
                    .weak()
                    .monospace(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("⟳").on_hover_text("rescan").clicked() {
                    self.refresh();
                }
            });
        });
        ui.separator();

        // The tree itself. Collect click intent here, apply after the
        // walk so we don't hold a borrow of `self.root` while mutating
        // `self.current`. (`PendingAction` mirrors CkWriter's pattern.)
        let mut pending: Option<PendingAction> = None;
        egui::ScrollArea::vertical()
            .id_salt("files_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                draw_node(
                    &self.root,
                    0,
                    ui,
                    &self.expanded,
                    self.current.as_ref(),
                    &mut pending,
                );
            });

        match pending {
            Some(PendingAction::Toggle(path)) => {
                if !self.expanded.remove(&path) {
                    self.expanded.insert(path);
                }
            }
            Some(PendingAction::Open(path)) => {
                self.load_into_buffer(&path, ctx);
            }
            None => {}
        }

        match &self.status {
            Some(Status::Error(msg)) => {
                ui.add_space(4.0);
                ui.colored_label(egui::Color32::LIGHT_RED, msg);
            }
            Some(Status::Info(msg)) => {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(msg).small().weak());
            }
            None => {}
        }
    }
}

enum PendingAction {
    Toggle(PathBuf),
    Open(PathBuf),
}

fn draw_node(
    node: &FileNode,
    depth: usize,
    ui: &mut egui::Ui,
    expanded: &HashSet<PathBuf>,
    current: Option<&PathBuf>,
    pending: &mut Option<PendingAction>,
) {
    let is_open = expanded.contains(&node.path);
    let is_current = current == Some(&node.path);
    let indent = depth as f32 * 12.0;

    ui.horizontal(|ui| {
        ui.add_space(indent);
        if node.is_dir {
            let chevron = if is_open { "▾" } else { "▸" };
            let label = format!("{chevron} 📁 {}", node.name);
            if ui
                .add(
                    egui::Label::new(egui::RichText::new(label).strong())
                        .sense(egui::Sense::click()),
                )
                .clicked()
            {
                *pending = Some(PendingAction::Toggle(node.path.clone()));
            }
        } else {
            let label = format!("    📄 {}", node.name);
            let mut rt = egui::RichText::new(label).monospace();
            if is_current {
                rt = rt.color(egui::Color32::LIGHT_BLUE).strong();
            } else {
                rt = rt.weak();
            }
            if ui.selectable_label(is_current, rt).clicked() {
                *pending = Some(PendingAction::Open(node.path.clone()));
            }
        }
    });

    if node.is_dir && is_open {
        for child in &node.children {
            draw_node(child, depth + 1, ui, expanded, current, pending);
        }
    }
}
