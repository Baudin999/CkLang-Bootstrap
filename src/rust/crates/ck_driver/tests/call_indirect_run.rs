//! The **LC7** gate (`docs/lowering.md` §4, the indirect-call ABI): a hoisted fn is
//! called **through a function pointer** — `FuncAddr` + `CallIndirect` under a
//! declared signature — and returns the expected value end-to-end in the
//! container, freestanding.
//!
//! LC7 is **synthetic-gate only** (no user-facing feature: LC8's closure
//! conversion is the first pass-side producer), so this test constructs the
//! Floor-core shape directly with the public [`BodyBuilder`] — the same
//! discipline as `ck_codegen`'s F2 goldens, extended to the full
//! object → freestanding link → container chain. The shape is deliberately the
//! **`FS7a` behavior-dispatch mechanism** (`Supervisor.ck`'s
//! call-compiled-behavior) under the LC8 closure calling convention
//! `CallIndirect(fn_ptr, [env_ptr, …args])`:
//!
//! - the hoisted fn `beh(env, x) -> Int { Load(env, 0) + x }` — the "compiled
//!   behavior", an ordinary emitted user fn;
//! - `main`: `FrameAlloc` an env frame, `Store` 10 into it, take
//!   `FuncAddr(beh)`, and return `CallIndirect(fn_ptr, [env_ptr, 32])`.
//!
//! **Exit == 42** proves the pointer was materialized, the declared signature
//! matched the callee's ABI, the env pointer crossed the indirect call, and
//! the callee's `Load` read the caller's frame — the whole two-word
//! `(fn_ptr, env_ptr)` closure convention, minus only LC8's front-end. (An
//! address is one machine word: the sole target's pointer type is x86-64's
//! `I64` — `ck_lower::layout::WORD_BYTES` — so the env word rides an
//! `Int`-repr signature slot.)
//!
//! An indirect call adds no runtime, so the freestanding "Done when"
//! properties mirror `match_payload_run.rs`: empty NEEDED, empty `nm -u`, no
//! libc/`ck_rt` symbols, low KB. Docker + host binutils are hard
//! requirements, so this is not `#[ignore]`d; a process-unique work name plus
//! a `Drop` guard keep it parallel-safe and leak-free.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

use ck_codegen::{
    AssertOps, BackendOpt, IntrinsicReshape, IntrinsicTargets, MemTypes, OpDispatch, UserFn,
    VariantTags, emit_fn_main_object_freestanding,
};
use ck_hir::{FnData, FnKind, Interner, LocalId, Resolution};
use ck_lower::floor_ir::{
    Body, BodyBuilder, ConstVal, ExprKind, IndirectSig, LetBinding, Stmt, StmtKind, Terminator,
};
use ck_lower::layout::{ValueRepr, WORD_BYTES};
use ck_span::{BytePos, FileId, Span};
use ck_types::Ty;

use ck_driver::container;
use ck_driver::link::{find_crt, link_executable_freestanding_at};
use ck_driver::run::{work_dir_for, work_root};

/// `Load(env, 0)` (10) + the passed `32` = the exit code.
const EXPECTED_EXIT: i32 = 42;

/// The synthetic gate's one source span — the bodies are constructed, not
/// parsed, so every node carries the same placeholder span (errors would
/// still render a real, if empty, location).
fn span() -> Span {
    Span::new(FileId(0), BytePos(0), BytePos(0))
}

/// The hoisted "compiled behavior": `beh(env, x) -> Int { Load(env, 0) + x }`.
/// Parameters bind `LocalId(0)` / `LocalId(1)` (the emitted user-fn ABI).
/// A fabricated default-int leaf id, registered on each synthetic body's
/// snapshot so the ABI reads its width by `TypeId`.
const INT_LEAF: ck_hir::TypeId = ck_hir::TypeId(9001);

fn int_ty() -> Ty {
    Ty::nominal(INT_LEAF, vec![])
}

fn test_leafs() -> ck_hir::LeafReprs {
    let mut l = ck_hir::LeafReprs::default();
    l.insert(INT_LEAF, ck_hir::LeafRepr::word_int());
    l.set_well_known(None, Some(INT_LEAF));
    l
}

fn behavior_body() -> Body {
    let mut b = BodyBuilder::new(span());
    b.set_leaf_reprs(test_leafs());
    let env = b.alloc(ExprKind::Ref(Resolution::Local(LocalId(0))), span());
    let captured = b.alloc(
        ExprKind::Load {
            addr: env,
            offset: 0,
            repr: ValueRepr::Int,
        },
        span(),
    );
    let x = b.alloc(ExprKind::Ref(Resolution::Local(LocalId(1))), span());
    let sum = b.alloc(
        ExprKind::ScalarOp {
            op: ck_lower::floor_ir::ScalarBinOp::Add,
            ty: ck_hir::LeafRepr::word_int(),
            a: captured,
            b: x,
        },
        span(),
    );
    b.terminate(b.entry(), Terminator::Return(Some(sum)));
    b.finish()
}

/// `main`: build the env frame, store the captured `10`, take `FuncAddr(beh)`,
/// and return `CallIndirect(fn_ptr, [env_ptr, 32])` — the LC8 closure calling
/// convention, constructed synthetically.
fn main_body(beh: ck_hir::FnId) -> Body {
    let env_local = LocalId(0);
    let fn_ptr_local = LocalId(1);
    let mut b = BodyBuilder::new(span());
    let entry = b.entry();

    // let env = FrameAlloc(one word);
    let frame = b.alloc(ExprKind::FrameAlloc { size: WORD_BYTES }, span());
    b.push_stmt(
        entry,
        Stmt {
            kind: StmtKind::Let {
                binding: LetBinding::Simple(Some(env_local)),
                value: frame,
            },
            span: span(),
        },
    );

    // Store(env, 0, 10);
    let env_ref = b.alloc(ExprKind::Ref(Resolution::Local(env_local)), span());
    let ten = b.alloc(ExprKind::Const(ConstVal::int_word(10)), span());
    let store = b.alloc(
        ExprKind::Store {
            addr: env_ref,
            offset: 0,
            value: ten,
        },
        span(),
    );
    b.push_stmt(
        entry,
        Stmt {
            kind: StmtKind::Expr(store),
            span: span(),
        },
    );

    // let f = FuncAddr(beh);
    let fn_addr = b.alloc(ExprKind::FuncAddr { func: beh }, span());
    b.push_stmt(
        entry,
        Stmt {
            kind: StmtKind::Let {
                binding: LetBinding::Simple(Some(fn_ptr_local)),
                value: fn_addr,
            },
            span: span(),
        },
    );

    // return CallIndirect(f, sig (word, word) -> word, [env, 32]);
    let fn_ptr = b.alloc(ExprKind::Ref(Resolution::Local(fn_ptr_local)), span());
    let env_arg = b.alloc(ExprKind::Ref(Resolution::Local(env_local)), span());
    let thirty_two = b.alloc(ExprKind::Const(ConstVal::int_word(32)), span());
    let call = b.alloc(
        ExprKind::CallIndirect {
            fn_ptr,
            sig: IndirectSig {
                params: vec![ValueRepr::Int, ValueRepr::Int],
                ret: Some(ValueRepr::Int),
            },
            args: vec![env_arg, thirty_two],
        },
        span(),
    );
    b.terminate(entry, Terminator::Return(Some(call)));
    b.finish()
}

/// Construct the shape, emit the freestanding object, link against the crt,
/// and run it in the shared container — exit 42, with the FS ELF properties.
#[test]
fn hoisted_fn_called_through_call_indirect_returns_the_value_freestanding() {
    build_toolchain();
    let name = unique_name("ck-call-indirect");
    let guard = Teardown::new(&name);

    let binary = emit_and_link(&name);

    // (1) exit code == the value returned through the indirect call, from
    // inside the container.
    container::ensure(container::TEST_CONTAINER, &work_root()).expect("container up");
    let exit = container::exec(container::TEST_CONTAINER, &name, "call_indirect")
        .expect("docker exec the linked binary");
    assert_eq!(
        exit, EXPECTED_EXIT,
        "the CallIndirect main should exit with the behavior's returned value ({EXPECTED_EXIT})"
    );

    // (2)–(5) the freestanding ELF properties.
    assert_freestanding_elf(&binary);

    drop(guard);
}

/// Mint the behavior fn, build both synthetic bodies, emit the freestanding
/// object, and link it into the per-run work dir — the compile half of the
/// gate, split out under the R4 function-LoC cap.
fn emit_and_link(name: &str) -> PathBuf {
    // The hoisted behavior fn, minted through the interner exactly as the
    // driver mints fn identities (the emitted symbol is keyed by the FnId).
    let mut interner = Interner::default();
    let beh_name = interner.intern("beh");
    let beh = interner.alloc_fn(FnData {
        name: beh_name,
        span: span(),
        kind: FnKind::Regular,
    });

    let beh_body = behavior_body();
    // The env parameter is one machine word (an address; x86-64's pointer
    // type is I64), the payload an Int — both single `i64` slots.
    let beh_params = [int_ty(), int_ty()];
    let user_fns = [UserFn {
        fn_id: beh,
        body: &beh_body,
        src: "",
        params: &beh_params,
        ret: int_ty(),
        param_base: 0,
    }];

    let main = main_body(beh);
    let object = emit_fn_main_object_freestanding(
        &main,
        "",
        &IntrinsicTargets::default(),
        &OpDispatch::default(),
        &user_fns,
        AssertOps::default(),
        &VariantTags::default(),
        &MemTypes::default(),
        &IntrinsicReshape::default(),
        true,
        // The synthetic LC7 shape allocates nothing — no arena install.
        None,
        BackendOpt::default(),
    )
    .expect("the LC7 shape emits (FuncAddr + CallIndirect are mechanical)");

    let crt = find_crt().expect("ck_start.o next to the test executable (build ck_driver)");
    let out_dir = work_dir_for(name);
    std::fs::create_dir_all(&out_dir).expect("create the per-run work dir");
    link_executable_freestanding_at(&object.bytes, &crt, &out_dir, "call_indirect")
        .expect("freestanding link")
}

/// The freestanding acceptance properties (`docs/stdlib.md` §7), asserted over the
/// linked binary: empty NEEDED, no undefined symbols, no libc/`ck_rt`
/// symbols, low KB — an indirect call is one instruction, not a runtime.
fn assert_freestanding_elf(binary: &Path) {
    let dynamic = readelf_d(binary);
    assert!(
        !dynamic.contains("NEEDED"),
        "a freestanding static ELF must have no `NEEDED` entries; `readelf -d` was:\n{dynamic}"
    );
    let undefined = nm_undefined(binary);
    assert!(
        undefined.trim().is_empty(),
        "a freestanding binary must have no undefined symbols; `nm -u` was:\n{undefined}"
    );
    let symbols = nm_all(binary);
    for forbidden in ["ck_rt", "printf", "malloc", "__libc"] {
        assert!(
            !symbols.contains(forbidden),
            "a freestanding binary must reference no `{forbidden}` symbol; `nm` contained it"
        );
    }
    let size = std::fs::metadata(binary).expect("binary metadata").len();
    assert!(
        size < 100 * 1024,
        "a freestanding indirect-call binary should be low KB, was {size} bytes"
    );
}

// -- harness -----------------------------------------------------------------

/// `readelf -d <binary>` output (the dynamic section; empty NEEDED is the FS
/// property). Requires host binutils.
fn readelf_d(binary: &Path) -> String {
    let out = Command::new("readelf")
        .arg("-d")
        .arg(binary)
        .output()
        .expect("spawn `readelf`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `nm -u <binary>` output (undefined symbols; empty is the FS property).
fn nm_undefined(binary: &Path) -> String {
    let out = Command::new("nm")
        .arg("-u")
        .arg(binary)
        .output()
        .expect("spawn `nm -u`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `nm <binary>` output (all symbols; scanned for forbidden libc/`ck_rt` names).
fn nm_all(binary: &Path) -> String {
    let out = Command::new("nm").arg(binary).output().expect("spawn `nm`");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Removes this run's work subdir on drop. The shared container persists across
/// gates (many share it), so teardown only reclaims this run's per-run state.
struct Teardown {
    name: String,
}

impl Teardown {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
        }
    }
}

impl Drop for Teardown {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(work_dir_for(&self.name));
    }
}

/// A process-unique work name so concurrent tests never contend.
fn unique_name(prefix: &str) -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", std::process::id())
}

/// Build (once) the crt object + floor library the freestanding link needs —
/// `ck_driver`'s build script assembles `ck_start.o` into the profile target
/// dir; building the `ckc` + `ck_rt` pair guarantees both are present next to
/// the test executable.
fn build_toolchain() {
    static BUILD: Once = Once::new();
    BUILD.call_once(|| {
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("workspace root from ck_driver manifest dir")
            .to_path_buf();
        let ok = Command::new(env!("CARGO"))
            .args(["build", "-p", "ckc"])
            .current_dir(&workspace)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "failed to build the `ckc` binary");
    });
}
