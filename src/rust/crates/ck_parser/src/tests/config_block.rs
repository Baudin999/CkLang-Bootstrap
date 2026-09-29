//! `ConfigBlock` production tests: one production, two entry points.

use super::*;
use ck_lex::SyntaxKind;

fn codes(out: &ParseOutput) -> Vec<&'static str> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

fn parse_config_str(src: &str) -> ParseOutput {
    parse_config(FileId(0), lex(FileId(0), src))
}

#[test]
fn config_block_in_a_module_holds_keys_and_bindings() {
    let src = "mod Project\n\nconfig {\n  init: Setup::measure,\n  main: Program::start,\n  \
               Log <- StdoutLog,\n}\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let block = find_first(&out.tree, SyntaxKind::ConfigBlock).expect("ConfigBlock");
    let entries = block
        .children
        .iter()
        .filter(
            |c| matches!(c, ck_syntax::SyntaxChild::Node(n) if n.kind == SyntaxKind::ConfigEntry),
        )
        .count();
    assert_eq!(entries, 2);
    assert!(find_first(block, SyntaxKind::ConfigBinding).is_some());
}

#[test]
fn commas_between_entries_are_optional() {
    let out = parse_str("mod Project\nconfig {\n  main: Main::main\n  Log <- StdoutLog\n}\n");
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
}

#[test]
fn a_binding_may_name_qualified_paths() {
    // A folder's modules are named `folder::Module` (`docs/02-programs.md`).
    let src = "mod Project\nconfig {\n  compiler::Sources <- compiler::FileSystem\n  \
               console::Terminal <- console::Console\n}\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let block = ck_syntax::read_config(&out.tree, src);
    let pairs: Vec<(&str, &str)> = block
        .bindings
        .iter()
        .map(|b| (b.effect.as_str(), b.provider.as_str()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("compiler::Sources", "compiler::FileSystem"),
            ("console::Terminal", "console::Console")
        ]
    );
}

#[test]
fn an_entry_of_neither_shape_is_e0149_once() {
    let out = parse_str("mod Project\nconfig {\n  main Program::start,\n}\n");
    assert_eq!(codes(&out), vec!["E0149"]);
}

#[test]
fn a_binding_without_a_provider_is_e0150() {
    let out = parse_str("mod Project\nconfig {\n  Log <- ,\n}\n");
    assert_eq!(codes(&out), vec!["E0150"]);
}

#[test]
fn an_unclosed_block_is_e0151() {
    let out = parse_str("mod Project\nconfig {\n  main: Main::main,\n");
    assert_eq!(codes(&out), vec!["E0151"]);
}

#[test]
fn a_root_line_is_still_e0013() {
    // The `init X::f` line the rulings retired is not a block.
    let out = parse_str("mod Project\ninit Setup::measure\n");
    assert_eq!(codes(&out), vec!["E0013"]);
}

#[test]
fn an_environment_file_is_blocks_without_a_header() {
    let out = parse_config_str("// dev\nconfig {\n  Log <- StdoutLog\n}\n");
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert!(find_first(&out.tree, SyntaxKind::ConfigBinding).is_some());
}

#[test]
fn anything_else_in_an_environment_file_is_e0013() {
    let out = parse_config_str("mod Dev\nconfig {\n  main: Main::main,\n}\n");
    assert_eq!(codes(&out), vec!["E0013"]);
    assert!(find_first(&out.tree, SyntaxKind::ConfigEntry).is_some());
}

// -- the projection `ck_syntax::read_config` reads off this production --------

#[test]
fn read_config_reads_keys_as_paths_and_bindings_as_pairs() {
    let src =
        "mod Project\nconfig {\n  init: Setup::measure,\n  main: 3,\n  Log <- StdoutLog,\n}\n";
    let out = parse_str(src);
    let block = ck_syntax::read_config(&out.tree, src);
    assert_eq!(block.entries.len(), 2);
    assert_eq!(block.entries[0].key, "init");
    let path = block.entries[0].path.clone().expect("a plain path");
    assert_eq!(path, ["Setup", "measure"]);
    let v = block.entries[0].value_span;
    assert_eq!(&src[v.start.to_usize()..v.end.to_usize()], "Setup::measure");
    assert_eq!(block.entries[1].path, None, "a literal is not a path");
    assert_eq!(block.bindings[0].effect, "Log");
    assert_eq!(block.bindings[0].provider, "StdoutLog");
}

#[test]
fn read_config_skips_a_block_under_another_head_word() {
    let src = "mod Project\nsettings {\n  main: Main::main,\n}\n";
    let out = parse_str(src);
    assert!(out.diagnostics.is_empty(), "the parser sees the shape only");
    assert!(ck_syntax::read_config(&out.tree, src).entries.is_empty());
    let heads = ck_syntax::config_heads(&out.tree, src);
    let words: Vec<&str> = heads.iter().map(|(w, _)| *w).collect();
    assert_eq!(words, ["settings"]);
}
