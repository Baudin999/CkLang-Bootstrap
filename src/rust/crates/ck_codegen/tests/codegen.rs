//! F2 gating goldens for the `Floor IR → Cranelift → object → link → run` chain.
//!
//! Unlike F1's projection goldens, these execute: each fixture builds the typed
//! HIR a real front-end run would produce (with spans into a real source string,
//! since an `Int` literal's value is recovered from its span), lowers it to Floor
//! IR, emits a host object via Cranelift ([`ck_codegen::emit_object`]),
//! links it against the `ck_rt` floor static library via the driver
//! ([`ck_driver::link::link_executable`]), runs the resulting binary *host-side*
//! (no container — that's F3), and asserts the process exit code. The emitted
//! `main` hands its `Int` result to the floor's `ck_rt_exit_code`, which returns
//! it as the exit status — so the exit code *is* the program's value.

use std::path::PathBuf;
use std::process::Command;

use ck_hir::{BinOp, Body, BodyBuilder, ExprKind, Lit};
use ck_span::{BytePos, FileId, Span};
use ck_types::{Primitive, Ty, TypeckResults};

use ck_codegen::emit_object;
use ck_driver::link::link_executable;
use ck_lower::lower_body;

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

fn int() -> Ty {
    Ty::Primitive(Primitive::Int)
}

/// `fn main() -> Int { 42 }` → emit → link → run → exit code `42`.
#[test]
fn literal_binary_exits_with_the_literal() {
    // Byte offsets into `fn main() -> Int { 42 }`.
    let src = "fn main() -> Int { 42 }";
    let lit_span = span(19, 21); // `42`
    let block_span = span(17, 23); // `{ 42 }`

    let mut b = BodyBuilder::new();
    let lit = b.alloc(ExprKind::Lit(Lit::Int), lit_span);
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: Some(lit),
        },
        block_span,
    );
    let hir: Body = b.finish(block);

    let mut types = TypeckResults::default();
    types.types.insert(lit, int());
    types.types.insert(block, int());

    assert_eq!(build_link_run(src, &hir, &types), 42);
}

/// `fn main() -> Int { 2 + 3 + 4 }` → `iconst`/`iadd` chain → exit code `9`.
#[test]
fn arith_binary_exits_with_the_sum() {
    // Byte offsets into `fn main() -> Int { 2 + 3 + 4 }`.
    let src = "fn main() -> Int { 2 + 3 + 4 }";
    let two = span(19, 20);
    let three = span(23, 24);
    let four = span(27, 28);
    let inner_span = span(19, 24); // `2 + 3`
    let sum_span = span(19, 28); // `2 + 3 + 4`
    let block_span = span(17, 30); // `{ 2 + 3 + 4 }`

    let mut b = BodyBuilder::new();
    let l2 = b.alloc(ExprKind::Lit(Lit::Int), two);
    let l3 = b.alloc(ExprKind::Lit(Lit::Int), three);
    let inner = b.alloc(
        ExprKind::BinaryOp {
            op: BinOp::Add,
            lhs: l2,
            rhs: l3,
        },
        inner_span,
    );
    let l4 = b.alloc(ExprKind::Lit(Lit::Int), four);
    let sum = b.alloc(
        ExprKind::BinaryOp {
            op: BinOp::Add,
            lhs: inner,
            rhs: l4,
        },
        sum_span,
    );
    let block = b.alloc(
        ExprKind::Block {
            stmts: vec![],
            tail: Some(sum),
        },
        block_span,
    );
    let hir: Body = b.finish(block);

    let mut types = TypeckResults::default();
    for id in [l2, l3, inner, l4, sum, block] {
        types.types.insert(id, int());
    }

    assert_eq!(build_link_run(src, &hir, &types), 9);
}

/// Drive the whole chain and return the linked binary's process exit code.
fn build_link_run(src: &str, hir: &Body, types: &TypeckResults) -> i32 {
    let floor = lower_body(hir, types, src).expect("lower body");
    let object = emit_object(&floor).expect("emit object");
    let lib = floor_static_lib();
    let binary = link_executable(&object, &lib).expect("link executable");
    let status = Command::new(&binary).status().expect("run linked binary");
    status.code().expect("binary exited with a status code")
}

/// Locate `libck_rt.a` (the floor static library) near the test binary; build it
/// if `cargo test`'s scheduler hasn't emitted it yet.
fn floor_static_lib() -> PathBuf {
    if let Some(found) = find_static_lib() {
        return found;
    }
    // The staticlib is one of ck_rt's `[lib] crate-type`s; a member build emits
    // it, but it is not a dependency of this test binary, so the scheduler may
    // not have produced it yet. Build it explicitly, then look again.
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root from ck_lower manifest dir")
        .to_path_buf();
    let built = Command::new(env!("CARGO"))
        .args(["build", "-p", "ck_rt"])
        .current_dir(&workspace)
        .status()
        .is_ok_and(|s| s.success());
    assert!(built, "failed to build the ck_rt static library");
    find_static_lib().expect("libck_rt.a after building ck_rt")
}

fn find_static_lib() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .map(|dir| dir.join("libck_rt.a"))
        .find(|candidate| candidate.is_file())
}
