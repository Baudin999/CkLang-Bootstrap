use super::*;
use ck_span::{BytePos, FileId};

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

fn plain(diags: &[Diagnostic], file: &str, src: &str) -> String {
    render_file(diags, file, src, Style::Plain)
}

#[test]
fn render_single_error_window_is_stable() {
    let src = "mod M\nlet a = 1;\nlet @ = 2;\nlet b = 3;\nlet c = 4;\n";
    let diag = Diagnostic::error("E0001", "unrecognized character `@`", span(21, 22));
    assert_eq!(
        plain(&[diag], "M.ck", src),
        concat!(
            "error[E0001]: unrecognized character `@`\n",
            " --> M.ck:3:5\n",
            "  |\n",
            "1 | mod M\n",
            "2 | let a = 1;\n",
            "3 | let @ = 2;\n",
            "  |     ^ E0001\n",
            "4 | let b = 3;\n",
            "5 | let c = 4;\n",
        )
    );
}

#[test]
fn render_zero_length_span_is_a_single_caret() {
    let src = "mod M\nfn f(a: Int, b: ) -> Int { a }\n";
    let diag = Diagnostic::error("E0019", "expected type", span(22, 22));
    assert_eq!(
        plain(&[diag], "M.ck", src),
        concat!(
            "error[E0019]: expected type\n",
            " --> M.ck:2:17\n",
            "  |\n",
            "1 | mod M\n",
            "2 | fn f(a: Int, b: ) -> Int { a }\n",
            "  |                 ^ E0019\n",
        )
    );
}

#[test]
fn two_errors_at_the_same_spot_stack_their_caret_lines() {
    // The calc shape: E0048 + E0062 share one EOF position — one shared
    // excerpt, two keyed marks (and the EOF span clamps to the last real
    // line, one past its end).
    let src = "mod M\nfn f() {\n";
    let a = Diagnostic::error("E0048", "expected expression", span(15, 15));
    let b = Diagnostic::error("E0062", "expected `}` to close match body", span(15, 15));
    assert_eq!(
        plain(&[a, b], "M.ck", src),
        concat!(
            "error[E0048]: expected expression\n",
            "error[E0062]: expected `}` to close match body\n",
            " --> M.ck:2:9\n",
            "  |\n",
            "1 | mod M\n",
            "2 | fn f() {\n",
            "  |         ^ E0048\n",
            "  |         ^ E0062\n",
        )
    );
}

#[test]
fn nearby_errors_share_one_window_far_errors_get_their_own() {
    // Lines 3 and 5 sit within one context window; line 12 is its own,
    // separated by one blank line.
    let mut src = String::new();
    for i in 1..=12 {
        let _ = writeln!(src, "line {i:02}");
    }
    // Each line is 8 bytes (`line NN\n`); byte 16 starts line 3.
    let a = Diagnostic::error("E0001", "first", span(16, 20));
    let b = Diagnostic::error("E0002", "second", span(32, 36));
    let c = Diagnostic::error("E0003", "third", span(88, 92));
    assert_eq!(
        plain(&[a, b, c], "M.ck", &src),
        concat!(
            "error[E0001]: first\n",
            "error[E0002]: second\n",
            " --> M.ck:3:1\n",
            "  |\n",
            "1 | line 01\n",
            "2 | line 02\n",
            "3 | line 03\n",
            "  | ^^^^ E0001\n",
            "4 | line 04\n",
            "5 | line 05\n",
            "  | ^^^^ E0002\n",
            "6 | line 06\n",
            "7 | line 07\n",
            "\n",
            "error[E0003]: third\n",
            "  --> M.ck:12:1\n",
            "   |\n",
            "10 | line 10\n",
            "11 | line 11\n",
            "12 | line 12\n",
            "   | ^^^^ E0003\n",
        )
    );
}

#[test]
fn marks_render_in_source_order_regardless_of_bag_order() {
    let src = "aa\nbb\n";
    let late = Diagnostic::error("E0002", "second in source", span(3, 5));
    let early = Diagnostic::error("E0001", "first in source", span(0, 2));
    assert_eq!(
        plain(&[late, early], "M.ck", src),
        concat!(
            "error[E0001]: first in source\n",
            "error[E0002]: second in source\n",
            " --> M.ck:1:1\n",
            "  |\n",
            "1 | aa\n",
            "  | ^^ E0001\n",
            "2 | bb\n",
            "  | ^^ E0002\n",
        )
    );
}

#[test]
fn render_empty_source_does_not_panic() {
    let diag = Diagnostic::error(
        "E0009",
        "file must start with `mod <Name>` header",
        span(0, 0),
    );
    assert_eq!(
        plain(&[diag], "M.ck", ""),
        concat!(
            "error[E0009]: file must start with `mod <Name>` header\n",
            " --> M.ck:1:1\n",
            "  |\n",
            "1 |\n",
            "  | ^ E0009\n",
        )
    );
}

#[test]
fn render_multi_line_span_clamps_to_first_line_and_notes_extent() {
    let src = "record R {\n  a: Int,\n}\n";
    let diag = Diagnostic::error("E0999", "example", span(0, 22));
    assert_eq!(
        plain(&[diag], "M.ck", src),
        concat!(
            "error[E0999]: example\n",
            " --> M.ck:1:1\n",
            "  |\n",
            "1 | record R {\n",
            "  | ^^^^^^^^^^ E0999 (spans 3 lines)\n",
            "2 |   a: Int,\n",
            "3 | }\n",
        )
    );
}

#[test]
fn render_with_secondary_label_emits_note_mark_and_head() {
    let src = "record Order { }\nnew\nrecord Order { }\n";
    let diag = Diagnostic::error(
        "E0304",
        "duplicate top-level declaration `Order`",
        span(28, 33),
    )
    .with_label(span(7, 12), "`Order` first declared here as a type");
    assert_eq!(
        plain(&[diag], "/src/M.ck", src),
        concat!(
            "error[E0304]: duplicate top-level declaration `Order`\n",
            "  note: `Order` first declared here as a type\n",
            " --> /src/M.ck:3:8\n",
            "  |\n",
            "1 | record Order { }\n",
            "  |        ^^^^^ note\n",
            "2 | new\n",
            "3 | record Order { }\n",
            "  |        ^^^^^ E0304\n",
        )
    );
}

#[test]
fn render_column_counts_chars_not_bytes() {
    // `é` is two bytes, one column: the caret sits at column 9, not 10.
    let src = "let é = @;\n";
    let diag = Diagnostic::error("E0001", "unrecognized character `@`", span(9, 10));
    assert_eq!(
        plain(&[diag], "M.ck", src),
        concat!(
            "error[E0001]: unrecognized character `@`\n",
            " --> M.ck:1:9\n",
            "  |\n",
            "1 | let é = @;\n",
            "  |         ^ E0001\n",
        )
    );
}

#[test]
fn bold_style_wraps_marked_source_and_caret_lines_in_sgr_bold() {
    let src = "let @ = 1;\n";
    let diag = Diagnostic::error("E0001", "unrecognized character `@`", span(4, 5));
    assert_eq!(
        render_file(std::slice::from_ref(&diag), "M.ck", src, Style::Bold),
        concat!(
            "error[E0001]: unrecognized character `@`\n",
            " --> M.ck:1:5\n",
            "  |\n",
            "1 | let \u{1b}[1m@\u{1b}[0m = 1;\n",
            "  |     \u{1b}[1m^ E0001\u{1b}[0m\n",
        )
    );
    // The plain form of the same bag carries no escape codes at all.
    assert!(!plain(std::slice::from_ref(&diag), "M.ck", src).contains('\u{1b}'));
}

#[test]
fn aggregator_groups_overlapping_context_windows() {
    let src = "a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl\nm\nn\no\np\nq\nr\ns\nt\n";
    // Lines 1, 2, and 11 (0-based 0, 1, 10): the first two share a window,
    // the third stands alone.
    let diags = [
        Diagnostic::error("E0001", "a", span(0, 1)),
        Diagnostic::error("E0002", "b", span(2, 3)),
        Diagnostic::error("E0003", "k", span(20, 21)),
    ];
    let lines = line_table(src);
    let marks = collect_marks(&diags, src, &lines);
    let windows = group_windows(&marks, lines.len());
    assert_eq!(windows.len(), 2);
    assert_eq!((windows[0].first, windows[0].last), (0, 3));
    assert_eq!(windows[0].marks, vec![0, 1]);
    assert_eq!((windows[1].first, windows[1].last), (8, 12));
    assert_eq!(windows[1].marks, vec![2]);
}

#[test]
fn line_col_counts_lines_and_columns_1_based() {
    assert_eq!(line_col("abc\ndef", 5), (2, 2)); // the 'e'
    assert_eq!(line_col("abc\ndef", 0), (1, 1)); // the 'a'
}

#[test]
fn line_col_clamps_past_end_to_final_position() {
    assert_eq!(line_col("abc", 100), (1, 4)); // one past the last char
    assert_eq!(line_col("a\nb\n", 4), (3, 1)); // EOF after a trailing newline
}
