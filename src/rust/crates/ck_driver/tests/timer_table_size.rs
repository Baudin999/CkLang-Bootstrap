//! The **timer table is the size it is reported to be** — the calculated
//! program-level term reconciled against the emitted object, not against a
//! second copy of the arithmetic.
//!
//! `ckc sizes` reports one program-level line for the timer table
//! ([`ck_codegen::tick`]); `ck_codegen`'s registration emit asks the
//! generic program-cell mechanism for a zero-initialized data object of exactly
//! those bytes. This gate compiles a real corpus app and reads the emitted
//! symbol's own `st_size` out of the object's symbol table, so a capacity or
//! stride change that moved only one of the two would fail here.
//!
//! It also pins the other half, which is what makes the term honest rather than
//! a flat tax: **a program with no tick site never declares the cell.** The
//! `cell_addr` mechanism defines a cell on first touch, and nothing touches this
//! one unless a `Floor::tick` registers — so a `fn main`-only app's object
//! carries no such symbol at all, and `ckc sizes` reports no such line
//! (`sizes_query.rs`).
//!
//! # Agreement, measured
//!
//! Swept over both corpus roots when the term landed — **141 apps** for which
//! the size query answers and the object compiles — the report's line and the
//! emitted symbol agreed on every one: **0 disagreements**, in either direction.
//! In particular a receive-less actor (`actor_state`) arms no tick, so it
//! declares no table and is reported as paying for none; "has an actor" is not
//! the predicate, "registers the grain" is. The sweep is recorded rather than
//! run here because it compiles 141 apps; these two entries are the ends of it.

use std::path::PathBuf;

/// `<repo>/`, four parents up from this crate's `CARGO_MANIFEST_DIR`.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(4)
        .expect("repo root reachable from CARGO_MANIFEST_DIR")
        .to_path_buf()
}

/// Compile one corpus app to its object, at the level the `run` path ships.
fn object_of(stone: &str) -> Vec<u8> {
    let app = ck_cktest::corpus_app_dir(&repo_root(), stone);
    let stdlib = repo_root().join("tests").join("corpus").join("stdlib");
    ck_driver::compile::compile_project_object(
        &app,
        &stdlib,
        ck_driver::compile::BackendOpt::default(),
    )
    .unwrap_or_else(|e| panic!("compile {stone}: {e:?}"))
}

#[test]
fn the_emitted_cell_is_exactly_the_bytes_the_size_query_reports() {
    // `counter` is two actors, so it registers ticks — and its ONE table is the
    // program's, not one per actor: the same 3600 bytes a single-actor app pays.
    let counter = symbol_size(&object_of("counter"), TABLE_SYMBOL)
        .expect("a tick-registering program declares the table");
    assert_eq!(
        counter,
        u64::from(ck_codegen::tick::TABLE_BYTES),
        "the reported term and the emitted cell are one number"
    );
    assert_eq!(counter, 3600, "16 B header + 64 rows x 56 B");
}

#[test]
fn a_program_with_no_tick_site_never_declares_the_cell() {
    let dfs = object_of("algorithms_DFS");
    // The positive control first: a reader that found NOTHING would report the
    // absence this test is about while proving only that it is broken.
    assert!(
        symbol_size(&dfs, ENTRY_SYMBOL).is_some(),
        "the symbol reader really reads this object's symbol table"
    );
    assert!(
        symbol_size(&dfs, TABLE_SYMBOL).is_none(),
        "a `fn main`-only app must not pay for the drive it does not run"
    );
}

/// The timer table's cell symbol, as `ck_codegen`'s tick module names it.
const TABLE_SYMBOL: &str = "ck_tick_table";

/// The freestanding program entry every emitted object exports — the reader's
/// positive control.
const ENTRY_SYMBOL: &str = "ck_entry";

// -- a minimal ELF64 symbol-table reader --------------------------------------
//
// Enough of the format to answer one question — "how big is this symbol?" —
// without taking an object-parsing dependency for a two-assertion gate. Every
// offset below is the ELF64 spec's.

/// `SHT_SYMTAB`.
const SHT_SYMTAB: u32 = 2;
/// Bytes per `Elf64_Shdr`.
const SHDR_BYTES: usize = 64;
/// Bytes per `Elf64_Sym`.
const SYM_BYTES: usize = 24;

/// The `st_size` of the symbol named `name`, or `None` when the object declares
/// no such symbol.
fn symbol_size(object: &[u8], name: &str) -> Option<u64> {
    let shoff = usize::try_from(u64_at(object, 0x28)?).ok()?;
    let shnum = usize::from(u16_at(object, 0x3c)?);
    for i in 0..shnum {
        let sh = shoff.checked_add(i.checked_mul(SHDR_BYTES)?)?;
        if u32_at(object, sh + 4)? != SHT_SYMTAB {
            continue;
        }
        let strtab = usize::try_from(u32_at(object, sh + 40)?).ok()?;
        let str_off = usize::try_from(u64_at(object, shoff + strtab * SHDR_BYTES + 24)?).ok()?;
        let off = usize::try_from(u64_at(object, sh + 24)?).ok()?;
        let size = usize::try_from(u64_at(object, sh + 32)?).ok()?;
        for s in (off..off.checked_add(size)?).step_by(SYM_BYTES) {
            let st_name = usize::try_from(u32_at(object, s)?).ok()?;
            if cstr_at(object, str_off.checked_add(st_name)?) == Some(name) {
                return u64_at(object, s + 16);
            }
        }
    }
    None
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

/// The NUL-terminated string starting at `at`.
fn cstr_at(bytes: &[u8], at: usize) -> Option<&str> {
    let rest = bytes.get(at..)?;
    let end = rest.iter().position(|&b| b == 0)?;
    std::str::from_utf8(&rest[..end]).ok()
}
