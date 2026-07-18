//! F2 gating goldens for the `Floor IR → Cranelift → object → link → run` chain.
//!
//! Unlike F1's projection goldens, these execute: each fixture builds the typed
//! HIR a real front-end run would produce (with spans into a real source string,
//! since an `Int` literal's value is recovered from its span), lowers it to
//! Floor IR, emits a freestanding `ck_entry` object via Cranelift
//! ([`ck_codegen::emit_fn_main_object_freestanding`] — the one entry emit since
//! FS8), links it `-nostdlib -static` against the crt via the driver
//! ([`ck_driver::link::link_executable_freestanding_at`]), runs the resulting
//! binary *host-side* (no container — that's F3), and asserts the process exit
//! code. The hand-asm `_start` forwards `ck_entry`'s `i64` as the exit status —
//! so the exit code *is* the program's value.

use std::path::PathBuf;
use std::process::Command;

use ck_hir::{BinOp, Body, BodyBuilder, ExprKind, Lit};
use ck_span::{BytePos, FileId, Span};
use ck_types::{Ty, TypeckResults};

use ck_codegen::emit_fn_main_object_freestanding;
use ck_driver::link::{find_crt, link_executable_freestanding_at};
use ck_lower::lower_body;

/// Per-call out-dir counter (see `build_link_run`'s unique temp dirs).
static NEXT_OUT_DIR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn span(start: u32, end: u32) -> Span {
    Span::new(FileId(0), BytePos(start), BytePos(end))
}

/// A fabricated default-int leaf, registered on the `TypeckResults` snapshot
/// below so the pass and codegen read its repr by `TypeId`.
const INT_LEAF: ck_hir::TypeId = ck_hir::TypeId(9001);

fn int() -> Ty {
    Ty::nominal(INT_LEAF, vec![])
}

fn test_leafs() -> ck_hir::LeafReprs {
    let mut l = ck_hir::LeafReprs::default();
    l.insert(INT_LEAF, ck_hir::LeafRepr::word_int());
    l.set_well_known(None, Some(INT_LEAF));
    l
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

    let mut types = TypeckResults {
        leaf_reprs: test_leafs(),
        ..TypeckResults::default()
    };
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

    let mut types = TypeckResults {
        leaf_reprs: test_leafs(),
        ..TypeckResults::default()
    };
    for id in [l2, l3, inner, l4, sum, block] {
        types.types.insert(id, int());
    }

    assert_eq!(build_link_run(src, &hir, &types), 9);
}

/// Drive the whole chain and return the linked binary's process exit code.
fn build_link_run(src: &str, hir: &Body, types: &TypeckResults) -> i32 {
    let floor = lower_body(hir, types, src).expect("lower body");
    let object = emit_fn_main_object_freestanding(
        &floor,
        src,
        &ck_codegen::IntrinsicTargets::new(),
        &ck_codegen::OpDispatch::default(),
        &[],
        ck_codegen::AssertOps::default(),
        &ck_codegen::VariantTags::default(),
        &ck_codegen::MemTypes::new(),
        &ck_codegen::IntrinsicReshape::new(),
        true, // `-> Int`: the body value is the exit code
        None,
        ck_codegen::BackendOpt::default(), // the validated default (speed)
    )
    .expect("emit freestanding object");
    let crt = crt_object();
    // Per-call unique dir: the two fixtures run in parallel and must not
    // clobber each other's `program` binary.
    let seq = NEXT_OUT_DIR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let out_dir =
        std::env::temp_dir().join(format!("ck-codegen-golden-{}-{seq}", std::process::id()));
    std::fs::create_dir_all(&out_dir).expect("create temp out dir");
    let binary = link_executable_freestanding_at(&object, &crt, &out_dir, "program").expect("link");
    let status = Command::new(&binary).status().expect("run linked binary");
    status.code().expect("binary exited with a status code")
}

/// Locate the freestanding crt (`ck_start.o`) near the test binary; build the
/// driver (whose `build.rs` assembles it) if the scheduler hasn't yet.
fn crt_object() -> PathBuf {
    if let Some(found) = find_crt() {
        return found;
    }
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root from ck_codegen manifest dir")
        .to_path_buf();
    let built = Command::new(env!("CARGO"))
        .args(["build", "-p", "ck_driver"])
        .current_dir(&workspace)
        .status()
        .is_ok_and(|s| s.success());
    assert!(built, "failed to build ck_driver (assembles ck_start.o)");
    find_crt().expect("ck_start.o after building ck_driver")
}
