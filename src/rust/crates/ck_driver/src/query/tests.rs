//! Unit tests for the generic labelled tree's two renderers. Both are pure
//! functions of a hand-built [`Node`], so nothing here compiles CkLang.

use super::{Node, Span, kind, to_json, to_text};

/// A small three-level tree exercising every optional field.
fn sample() -> Node {
    let mut root = Node::new(kind::PROJECT, "project x");
    let mut file = Node::new(kind::FILE, "Main.ck");
    file.push(
        Node::new(kind::RECORD, "record Point")
            .with_value("16 B")
            .with_span(Span {
                file: "Main.ck".to_owned(),
                line: 3,
                col: 1,
            }),
    );
    file.push(Node::new(kind::NOTE, "a note with no value"));
    root.push(file);
    root
}

#[test]
fn span_at_is_one_based_line_and_column() {
    let src = "mod Main\n\nrecord Point {\n";
    // Byte 10 is the `r` of `record` — line 3, column 1.
    let at = ck_span::Span::new(
        ck_span::FileId(0),
        ck_span::BytePos(10),
        ck_span::BytePos(16),
    );
    assert_eq!(
        Span::at("Main.ck", src, at),
        Span {
            file: "Main.ck".to_owned(),
            line: 3,
            col: 1,
        },
        "the one span conversion is 1-based on both axes"
    );
}

#[test]
fn json_envelope_carries_exactly_schema_generator_and_root() {
    let json = to_json("ckc sizes", &Node::new(kind::PROJECT, "p"));
    assert_eq!(
        json,
        "{\n  \"schema\": 1,\n  \"generator\": \"ckc sizes\",\n  \"root\": {\n    \
         \"label\": \"p\",\n    \"kind\": \"project\"\n  }\n}\n",
        "the envelope is fixed and absent optionals are omitted: {json}"
    );
}

#[test]
fn json_nests_children_and_emits_the_span_object() {
    let json = to_json("ckc sizes", &sample());
    assert!(json.contains("\"children\": ["), "children array: {json}");
    assert!(
        json.contains("\"span\": {\"file\": \"Main.ck\", \"line\": 3, \"col\": 1}"),
        "1-based span object: {json}"
    );
    assert!(json.contains("\"value\": \"16 B\""), "value: {json}");
    // The valueless note carries no `value` key at all — never an empty string.
    let note_at = json.find("a note with no value").expect("note present");
    assert!(
        !json[note_at..].contains("\"value\""),
        "a valueless node omits the key: {json}"
    );
}

#[test]
fn json_escapes_every_mandatory_and_control_character() {
    let label = "quote \" back \\ tab \t newline \n cr \r bell \u{7} bs \u{8} ff \u{c} é";
    let json = to_json("g", &Node::new(kind::NOTE, label));
    assert!(
        json.contains("quote \\\" back \\\\"),
        "quote + backslash: {json}"
    );
    assert!(
        json.contains("tab \\t newline \\n cr \\r"),
        "short forms: {json}"
    );
    assert!(
        json.contains("bell \\u0007 bs \\b ff \\f"),
        "control + short forms: {json}"
    );
    assert!(
        json.contains(" é"),
        "non-ASCII passes through as UTF-8: {json}"
    );
    // No raw control byte survives into the output.
    assert!(
        !json.chars().any(|c| u32::from(c) < 0x20 && c != '\n'),
        "only the pretty-printer's own newlines are raw: {json}"
    );
}

#[test]
fn json_is_byte_identical_for_an_identical_tree() {
    assert_eq!(
        to_json("ckc sizes", &sample()),
        to_json("ckc sizes", &sample()),
        "identical input must produce identical bytes"
    );
}

#[test]
fn text_indents_two_spaces_per_level_and_aligns_values_in_one_column() {
    let text = to_text(&sample());
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "project x", "root carries no value: {text}");
    assert_eq!(lines[1], "  Main.ck", "one level in: {text}");
    assert!(
        lines[2].starts_with("    record Point  "),
        "two levels in, then the padded value column: {text}"
    );
    assert!(lines[2].ends_with("16 B"), "value at the line end: {text}");
    assert_eq!(
        lines[3], "    a note with no value",
        "a valueless row is not padded: {text}"
    );
}

#[test]
fn text_column_is_sized_from_the_widest_labelled_row() {
    let mut root = Node::new(kind::PROJECT, "p");
    root.push(Node::new(kind::FN, "short").with_value("1 B"));
    root.push(Node::new(kind::FN, "a much longer label").with_value("2 B"));
    let text = to_text(&root);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[1].len(),
        lines[2].len(),
        "both values land in the same column: {text}"
    );
    assert!(
        lines[1].ends_with("1 B") && lines[2].ends_with("2 B"),
        "{text}"
    );
}

#[test]
fn text_and_json_preserve_child_order() {
    let mut root = Node::new(kind::PROJECT, "p");
    for label in ["c", "a", "b"] {
        root.push(Node::new(kind::NOTE, label));
    }
    let text = to_text(&root);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        &lines[1..],
        ["  c", "  a", "  b"],
        "order is the caller's: {text}"
    );
    let json = to_json("g", &root);
    let (c, a, b) = (
        json.find("\"c\"").expect("c"),
        json.find("\"a\"").expect("a"),
        json.find("\"b\"").expect("b"),
    );
    assert!(c < a && a < b, "JSON preserves the same order: {json}");
}
