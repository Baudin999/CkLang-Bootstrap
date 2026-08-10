//! Unit tests for the size query's **honesty-critical** pure helpers: how a
//! [`TypeSize`] becomes a node value, and how an unbounded component becomes a
//! node. Neither compiles CkLang; the whole-app fold is covered end-to-end by
//! `tests/sizes_query.rs`.

use ck_types::{TypeSize, UnboundedComponent, UnboundedReason};

use crate::query::{Node, kind};

use super::fns::measured_value;
use super::{bytes_value, size_value, unbounded_children};

#[test]
fn a_bounded_size_is_reported_as_exact_bytes() {
    assert_eq!(
        size_value(&TypeSize {
            bounded_bytes: 17,
            unbounded: Vec::new(),
        }),
        "17 B"
    );
    assert_eq!(bytes_value(0), "0 B");
}

#[test]
fn an_unbounded_size_never_reports_a_bare_total() {
    // The bounded part is real (a `String`'s two-word handle); the content is
    // not. The value must say so rather than pass 16 off as the whole answer.
    let value = size_value(&TypeSize {
        bounded_bytes: 16,
        unbounded: vec![UnboundedComponent {
            path: "name".to_owned(),
            ty: "String".to_owned(),
            reason: UnboundedReason::StringContent,
        }],
    });
    assert_eq!(value, "16 B + unbounded");
}

/// The two honesty markers are orthogonal and both survive: `+ unbounded` says
/// what could not be *bounded*, the scope says what was not *looked at*.
#[test]
fn a_fn_value_states_its_measurement_scope_alongside_any_unbounded_part() {
    assert_eq!(
        measured_value(&TypeSize::default()),
        "0 B (frame slots; body allocations not counted)",
        "the value never implies it counted a term it did not"
    );
    assert_eq!(
        measured_value(&TypeSize {
            bounded_bytes: 33,
            unbounded: vec![UnboundedComponent {
                path: "call.1.0".to_owned(),
                ty: "String".to_owned(),
                reason: UnboundedReason::StringContent,
            }],
        }),
        "33 B + unbounded (frame slots; body allocations not counted)"
    );
}

#[test]
fn each_unbounded_component_becomes_a_node_naming_path_type_and_reason() {
    let mut node = Node::new(kind::RECORD, "record Greeting");
    unbounded_children(
        &[
            UnboundedComponent {
                path: "who".to_owned(),
                ty: "String".to_owned(),
                reason: UnboundedReason::StringContent,
            },
            UnboundedComponent {
                path: String::new(),
                ty: "List".to_owned(),
                reason: UnboundedReason::ListWithoutBound,
            },
        ],
        &mut node,
    );
    let labels: Vec<&str> = node.children.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "who: String — bare String content",
            "<root>: List — List<T> without a static bound",
        ],
        "path, type label and reason, in the order `ck_types` reported them"
    );
    assert!(
        node.children.iter().all(|c| c.value.is_none()),
        "an unbounded component carries NO number — that is the whole point"
    );
    assert!(
        node.children
            .iter()
            .all(|c| c.kind == Some(kind::UNBOUNDED)),
        "each is styled as unbounded"
    );
}
