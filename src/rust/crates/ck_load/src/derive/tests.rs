//! The `Equals` auto-derive unit tests (`super::EqualsDerive`) — the pass in
//! isolation, over hand-parsed pages. The end-to-end proof that the expansion
//! links and runs is the capability cell `auto_derived_equals_on_a_record`.

use ck_parser::parse;
use ck_span::FileId;
use ck_syntax::SyntaxNode;

use super::EqualsDerive;

/// Parse one page and rewrite it through the pass, returning the regenerated
/// source. A page the pass leaves alone comes back byte-identical.
fn expand(src: &str) -> String {
    expand_closure(&[src]).remove(0)
}

/// Parse a whole closure and rewrite every page — the multi-page form, for the
/// facts that are project-global (an `impl` in another module, a `type` alias
/// declared elsewhere).
fn expand_closure(sources: &[&str]) -> Vec<String> {
    let trees: Vec<SyntaxNode> = sources
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let file = FileId(u32::try_from(i).expect("test file count fits u32"));
            parse(file, ck_lex::lex(file, s)).tree
        })
        .collect();
    let pages: Vec<(usize, &str, &SyntaxNode)> = sources
        .iter()
        .enumerate()
        .map(|(i, s)| (i, *s, &trees[i]))
        .collect();
    let edits = EqualsDerive::scan(&pages).edits();
    let mut out: Vec<String> = sources.iter().map(|s| (*s).to_owned()).collect();
    for edit in edits {
        out[edit.file] = edit.apply(sources[edit.file]);
    }
    out
}

/// The Prelude fragment every test leans on: the one hand-written `Equals` the
/// derive's ground truth is made of, plus the `Int` alias that reaches it.
const GROUND: &str = "mod Prelude\n\
     type Int = i64\n\
     impl Equals<i64> { fn equals(a: i64, b: i64) -> Bool = a fn not_equals(a: i64, b: i64) -> Bool = a }\n";

#[test]
fn derives_a_record_of_comparable_fields() {
    let out = expand_closure(&[
        GROUND,
        "mod Main\nrecord Pt composes Equals { x: Int, y: Int }\n",
    ])
    .remove(1);
    // The clause is consumed — the expansion IS the impl it asked for.
    assert!(out.contains("record Pt { x: Int, y: Int }"), "{out}");
    assert!(out.contains("impl Equals<Pt>"), "{out}");
    assert!(
        out.contains("fn equals(a: Pt, b: Pt) -> Bool = (a.x == b.x && a.y == b.y)"),
        "{out}"
    );
    assert!(
        out.contains("fn not_equals(a: Pt, b: Pt) -> Bool = !((a.x == b.x && a.y == b.y))"),
        "{out}"
    );
}

#[test]
fn a_field_with_no_equals_is_left_alone() {
    // `List` carries no hand-written `impl Equals`, so the pass declines and
    // the page keeps its clause — and with it today's E0711 from `ck_types`.
    let out = expand_closure(&[
        GROUND,
        "mod Main\nrecord P composes Equals { id: Int, body: List<Int, 8> }\n",
    ])
    .remove(1);
    assert!(out.contains("composes Equals"), "{out}");
    assert!(!out.contains("impl Equals<P>"), "{out}");
}

#[test]
fn a_data_typed_field_is_not_comparable() {
    // The `Log.ckh` shape: `data … composes Equals` holds a coherence row that
    // no `==` can reach, so a generated body over it would not resolve. The
    // pass must not be fooled by the clause the way E0711 is.
    let out = expand_closure(&[
        GROUND,
        "mod Main\n\
         data Level composes Equals { Low, High }\n\
         record Line composes Equals { level: Level, n: Int }\n",
    ])
    .remove(1);
    assert!(!out.contains("impl Equals<Line>"), "{out}");
}

#[test]
fn derives_transitively_through_a_derived_record() {
    let out = expand_closure(&[
        GROUND,
        "mod Main\n\
         record Inner composes Equals { a: Int }\n\
         record Outer composes Equals { i: Inner, b: Int }\n",
    ])
    .remove(1);
    assert!(out.contains("impl Equals<Inner>"), "{out}");
    assert!(
        out.contains("fn equals(a: Outer, b: Outer) -> Bool = (a.i == b.i && a.b == b.b)"),
        "{out}"
    );
}

#[test]
fn an_explicit_impl_is_not_expanded_over() {
    // Clause + hand-written impl is the same claim twice — E0709's business,
    // and the pass must leave the clause in place for it to fire.
    let out = expand_closure(&[
        GROUND,
        "mod Main\n\
         record Pt composes Equals { x: Int }\n\
         impl Equals<Pt> { fn equals(a: Pt, b: Pt) -> Bool = a fn not_equals(a: Pt, b: Pt) -> Bool = a }\n",
    ])
    .remove(1);
    assert!(out.contains("composes Equals"), "{out}");
    assert_eq!(out.matches("impl Equals<Pt>").count(), 1, "{out}");
}

#[test]
fn the_cut_keeps_every_other_composed_trait() {
    for (clause, kept) in [
        ("composes Equals, Show", "composes Show"),
        ("composes Show, Equals", "composes Show"),
        ("composes Show, Equals, Ord", "composes Show, Ord"),
        ("composes Sized<Pt, n>, Equals", "composes Sized<Pt, n>"),
    ] {
        let src = format!("mod Main\nrecord Pt {clause} {{ x: Int }}\n");
        let out = expand_closure(&[GROUND, &src]).remove(1);
        assert!(out.contains(kept), "clause `{clause}` -> {out}");
        assert!(!out.contains("Equals,"), "clause `{clause}` -> {out}");
        assert!(
            out.contains("impl Equals<Pt>"),
            "clause `{clause}` -> {out}"
        );
    }
}

#[test]
fn a_generic_record_is_refused() {
    // `impl Equals<Box<T>>` would claim one coherence row for every
    // instantiation; the pass declines rather than pick one.
    let out = expand_closure(&[
        GROUND,
        "mod Main\nrecord Box<T> composes Equals { v: Int }\n",
    ])
    .remove(1);
    assert!(out.contains("composes Equals"), "{out}");
    assert!(!out.contains("impl Equals<Box>"), "{out}");
}

#[test]
fn a_fieldless_record_is_equal_to_itself() {
    let out = expand_closure(&[GROUND, "mod Main\nrecord Unit composes Equals {}\n"]).remove(1);
    assert!(
        out.contains("fn equals(a: Unit, b: Unit) -> Bool = true"),
        "{out}"
    );
    assert!(
        out.contains("fn not_equals(a: Unit, b: Unit) -> Bool = !(true)"),
        "{out}"
    );
}

#[test]
fn a_page_with_nothing_to_derive_is_untouched() {
    let src = "mod Main\nrecord Pt { x: Int }\nfn main() -> Int = 42\n";
    assert_eq!(expand(src), src);
}

#[test]
fn three_fields_are_parenthesised_left() {
    // CkLang has no universal associativity: `a && b && c` is E0146. Two
    // fields need no parentheses and so prove nothing — this is the shape
    // `todo_effect`'s `Task` and `Dijkstra`'s `Arc` have.
    let out = expand_closure(&[
        GROUND,
        "mod Main\nrecord T composes Equals { a: Int, b: Int, c: Int }\n",
    ])
    .remove(1);
    assert!(
        out.contains("-> Bool = ((a.a == b.a && a.b == b.b) && a.c == b.c)"),
        "{out}"
    );
}

#[test]
fn an_impl_in_another_module_makes_a_field_comparable() {
    // The reason the scan is project-global: `Money`'s equality is declared on
    // a page the record never mentions.
    let out = expand_closure(&[
        GROUND,
        "mod Types\nnewtype Money = i64 composes Equals\n\
         impl Equals<Money> { fn equals(a: Money, b: Money) -> Bool = a fn not_equals(a: Money, b: Money) -> Bool = a }\n",
        "mod Main\nrecord Row composes Equals { paid: Money, n: Int }\n",
    ])
    .remove(2);
    assert!(out.contains("impl Equals<Row>"), "{out}");
}
