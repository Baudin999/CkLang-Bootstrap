# `List<T, size: Size>` in the self-hosted compiler — implementation plan
(Authored by the planning agent, 2026-08-16. Worktree: /home/baudin/Projects/CkLang/.worktrees/list-vertical, branch list-vertical, base wip_v2 @ bec86ed7.)

## ⚠ OWNER RULING (2026-08-16, supersedes parts of §0 and §2 below)

**`tests/corpus_pure/` is the SELFHOST compiler's oracle ONLY. There is no
"shared oracle"; the bootstrap is tested separately.** The `bootstrap_verdict`
legs in `corpus_pure.rs::pure_oracle`/`input_oracle` contradict this ruling and
are a defect in the harness (a Rust-test fix, owned by the session lead, NOT by
any T1–T8 agent).

Consequences, binding on every task agent:

1. **V3 is DELETED. Never run cargo, never run any Rust test, for src/cklang-only
   changes.** Corpus verification is selfhost-only and cargo-free:
   `/tmp/claude-1000/-home-baudin-Projects-CkLang/f902fe72-82ee-4000-89d3-60c71e54654e/scratchpad/verify-corpus-selfhost.sh <worktree-root> [rows...]`
   (no rows = all rows). It replays exactly the harness's selfhost leg through
   the already-built ckc. Smoke-tested green on exit_42.ck and
   io_record_field_store.ck.
2. **Corpus rows need only the pin == the SELFHOST verdict.** The bootstrap's
   `ListLayout` refusal no longer gates any row. `exit_list_record_42.ck` and
   the owner's exit-32 record-element program become corpus rows as soon as the
   selfhost supports them (T5/T7) — BUT they land in the same commit as, or
   after, the session lead's harness fix (a row that fails the standing Rust
   harness would break the §7 gate). T6/T7 agents: write the rows, verify them
   with the script, and note in the report whether the harness fix has landed;
   if not, keep them staged in the commit but say so.
3. §0.1's bootstrap-surface table stays useful ONLY as bootstrap-capability
   facts (what the selfhost's own source may use); it no longer constrains
   corpus rows. §0.2's point 3 and T9's corpus-gating rationale are VOID.
   Probes P1/P2 (§0.4) against the bootstrap are no longer required for corpus
   admission — the selfhost verdict is the only verdict. What remains true:
   the selfhost compiler's OWN SOURCE must stay within bootstrap-accepted
   surface (the bootstrap still compiles src/cklang).

## 0. What the machine already says (probed by cells + source, not guessed)

### 0.1 The Rust oracle's list surface TODAY (corpus rows must pass it)

`ckc` binary exists and is fresh: `/home/baudin/Projects/CkLang/src/rust/target/debug/ckc`. Container `ck-test` is up. No rebuild needed; if it ever is: `cd src/rust && cargo build -p ck_driver`.

The cells are the lookup (CLAUDE.md §3). Verdicts, each with its cell:

| surface | verdict | cell |
|---|---|---|
| `let xs: List<Int,4> = [40,2,0,0]; xs[0]+xs[1]` | **runs** | `tests/capability/let_slot_coerces_a_list_at_its_own_bucket.cktest` |
| literal shorter than the bound (`List<Int,8> = [40,2]`) | **runs** | `list_bound_is_a_maximum.cktest` |
| index in `[len, bound)` → **reads the reservation's zero slot** | **runs 42** | `list_index_past_the_written_length.cktest` |
| `let mut xs: List<Int,4> = […]` | **runs** | `let_mut_list_local_binds.cktest` |
| `xs[i] with mut v;` then read | **runs** | `list_element_store_writes_its_slot.cktest`, `…_leaves_its_neighbours.cktest` |
| store at an index past the written length, inside the bound | **runs** | `list_element_store_past_the_written_length.cktest` |
| list as a **fn parameter**, indexed in the callee | **runs** | `list_param_index.cktest`, `descriptor_list_len_across_fn.cktest` |
| index past the **bound** (read or store) | **E0756** | `list_index_past_the_bound_refuses.cktest`, `list_element_store_past_the_bound_refuses.cktest` |
| store into a plain (non-`mut`) `let` | **refuses** `WithMutTarget` | `list_element_store_into_a_plain_let_refuses.cktest` |
| **record ELEMENTS in a list local** (`let ns: List<Node,2>=[…]; ns[1].id`) | **REFUSES** `lower: ListLayout` | `record_as_list_element.cktest`; code at `src/rust/crates/ck_lower/src/lower/list_lower.rs:428` (`ListShape::Scalar` else `ListLayout`) and `list_store.rs:118`; carrier `src/rust/crates/ck_driver/src/door.rs:93` |
| `let mut xs: List<…> = <a call>` | **REFUSES** `ListLayout` | `let_mut_list_local_from_a_call_does_not_lower.cktest` |
| `xs with mut ys` (whole-value rebind) | **REFUSES** `WithMutTarget` | `list_local_whole_value_rebind_does_not_lower.cktest` |
| a fn **returning** a list, result indexed | **unproven** (nearest cell `list_concat_bound_narrows_through_a_let_slot` is `codegen: Unsupported`) | — |

### 0.2 Consequences for the owner's target program — it must be re-spelled

The owner's example, as written, is **not** compilable by either compiler. Four exact defects, all derived:

1. `l[2] = Person { … };` is not CkLang. The one mutation operator is `with mut` aimed at a projection: **`l[2] with mut Person { … };`** (`docs/values.md` · Mutation; `list_element_store_writes_its_slot`). And the binding must be **`let mut l`** (`list_element_store_into_a_plain_let_refuses`).
2. `IsMale: Bool` is outside the selfhost's field roster: a field's type is `Int` or an already-registered record (`src/cklang/compiler/Eval.ck:1211-1226`, `field_ty_ok`), and an 8-bit field would fail the word-aligned layout law (`Lower.ck:161`, `rec_words` refuses a non-word width). Spell it `Alive: Int` — or Bool fields become their own slice.
3. **Record elements in a list local refuse in the Rust bootstrap** (`record_as_list_element`). Since `tests/corpus_pure/` asserts *pin == bootstrap exit == selfhost exit* (`src/rust/crates/ck_driver/tests/corpus_pure.rs:174-198`), the record-element program **cannot be a corpus row** until the bootstrap's `ListLayout` carrier retires. It lands as **selfhost cells** instead (Law 3 is satisfied by a runnable cell, and `compile_str` cells are runnable cells).
4. `makePersonList() -> List<Person,4>` — a fn *returning* a list is unproven on the bootstrap and is the largest selfhost surface (signatures currently admit `Int` only: `Recognize.ck:149`, `Eval.ck` `fn_body_of`:1092). The **parameter** direction is proven on both sides and is what the corpus row uses.

**The re-spelling that keeps the owner's semantics inside what both compilers can prove** (exit 32, literal-of-1 into capacity 4, store at index 2, read back):

```
mod Main
record Person { Age: Int, Alive: Int }
fn main() -> Int {
   let mut people: List<Person, 4> = [ Person { Age: 42, Alive: 1 } ];
   people[2] with mut Person { Age: 32, Alive: 0 };
   people[2].Age
}
```
This is a **selfhost cell** (T7), not a corpus row, until the bootstrap gap closes.

### 0.3 The gate that runs corpus_pure

`src/rust/crates/ck_driver/tests/corpus_pure.rs` — three tests: `the_oracle_agrees_on_every_corpus_program`, `every_spelling_of_one_value_emits_one_image` (pure rows sharing a pin must emit byte-identical images — automatic for pure rows, which all fold to the fixed 132-byte exit image, `Gen.ck:212-215`), `an_input_program_compiles_to_the_same_image_twice`.

**Run ONLY that gate:** `cd /home/baudin/Projects/CkLang/src/rust && cargo test -p ck_driver --test corpus_pure`
No Rust source changes ⇒ **no full suite** (§5/§7). Adding a `.ck` file to `tests/corpus_pure/` is the whole wiring — programs are discovered (`corpus_pure.rs:63-95`), `EXCLUDED` is empty and stays empty.

### 0.4 Two probes that MUST be run before T6

Both halves of each are cell-proven; only the *combination* is unprobed. Recipe per CLAUDE.md §3:

```
mkdir -p /tmp/probe && cd /tmp/probe
printf 'mod Project\n\nconst name: String = "probe"\nconst deps: List<String> = []\n' > project.ck
# Main.ck = the candidate corpus row, verbatim
/home/baudin/Projects/CkLang/src/rust/target/debug/ckc check . \
   --stdlib /home/baudin/Projects/CkLang/tests/corpus/stdlib
/home/baudin/Projects/CkLang/src/rust/target/debug/ckc --container ck-test --work probe \
   run . --stdlib /home/baudin/Projects/CkLang/tests/corpus/stdlib ; echo "exit=$?"
```
- **P1** = `io_list_element_store.ck` (§3, row 5): the carve prologue + `let mut` list + `xs[i] with mut (Bytes::at(buf,0))::Int % 100;` in one body. Feed input with `--interactive` and a pipe.
- **P2** = `exit_list_param_42.ck` (§3, row 4): identical to `list_param_index` except the four-element literal — expect exit 42.
Each probe that reveals a refusal **becomes a capability cell in the same commit** (§3).

### 0.5 The design source

`src/cklang/stdlib/Types.ck:86-104` is the design: `List` carries the **same two-word descriptor** `String` does — `(| position: usize, len: usize |)` — `T` and `size` are **compile-time only**, fixing the **stride** and the **reservation**, never the two words a list value occupies. `usize = u64` (`stdlib/Floor.ckh`), so the descriptor is 128 bits. `docs/values.md:115-121`: `N` is a **maximum**, not a size.

---

## 1. The derived design (nothing here is a choice the Laws left open)

### 1.1 The row — kind 5, structural identity

Extend the coherence table exactly as `Table.ckh` already predicted ("data will take the next kind, exactly as **monomorphization later inserts instances here**… coherence in the real sense, which is why the row carries `size` from the first day").

```
kind 5   list instantiation   one row per distinct concrete `List<T, N>`
```
- `code` = 0 — no scalar spelling names a list value (the record row's own convention, `Table.ck:159`).
- `size` = **the value's declared width in bits = 128** — `2 × ty_size(10)`, read off `Types.ck:104`'s two-word descriptor and `Floor.ckh`'s `type usize = u64`. Same meaning `size` has on every other row (`Table.ckh`: "that type's DECLARED WIDTH IN BITS").
- `at` = **-1** — the declaration this row reads is `stdlib/Types.ck`'s, not this program's; the seeded-scalar row's own justification (`Table.ck:165-168`).
- **new field** `erow: Int` — the element's row index, **-1 for the `Int` leaf** (the `Field.row` convention, `Eval.ckh:162`).
- **new field** `n: Int` — the declared bound.
- **stride, reservation and element offset are computed where asked, never stored** — the seeded-row law (`Table.ck:163-165`):
  ```
  stride(e)   = 64                      erow < 0        (Table::ty_size(1))
              = row_of(tb, e.erow).size  otherwise      — field_w's law, one axis over
  res(e)      = stride(e) · e.n          BITS — the reservation, Law 1's number
  off(e, i)   = stride(e) · i           BITS — the Σ-offset law's uniform case
  ```
- **Identity is structural, not spelled.** Two spellings of `List<Int,4>` are ONE row; `List<Int,4>` and `List<Int,8>` are two. So the name lookup (`Table::index_named`/`lookup`) **skips kind-5 rows** — a structural row has no name — and `list_insert` is the monomorphisation law: an existing `(erow, n)` returns its index (idempotent, **not** err 9), a new one appends.

Why STORED and not computed-where-asked like a seeded scalar: a frame binding carries a **row index** (`Eval.ckh:321` `Slots.r`, `Lower.ckh:57` `GSlots.r`), and a computed row has no index to carry. That is what forces registration.

### 1.2 The memory law (Law 1, and it matches the oracle)

For an emitted (`io`) `let mut xs: List<T,N>` local:
- The descriptor's two words are **numbers the compiler computes** — `position` = the local's first element word's absolute address, `len` = the literal's element count — so **they occupy no memory** (the folded-let precedent, `Gen.ckh:45-49`: "a folded scalar let occupies no memory").
- Only the **element storage** is a field of the plex: `words(L) = res(row)/64`, one more row of the Σ-law `Gen.ckh:19-34` already states.
- The binder lays **all N slots**: the literal's elements, then **zero** to the bound. This is not a choice — `list_element_store_past_the_written_length` proves the reservation follows the **bound**, and `gen_lit_field` (`Lower.ck:250-260`) already stores every field *even where the leaf folds*, for exactly this reason. Consequence: every index in `0..N-1` is a compiler-computed value; the fold path answers `0` for an in-bound unwritten element, which is **byte-for-byte the bootstrap's verdict** (`list_index_past_the_written_length`, runs 42).
- An index outside `0..N-1` is **err 15** — the existing "a carve, read length or byte index outside its declared envelope" row (`Gen.ckh:61-63`, driver code 78). One diagnostic, one fact; **no new error code for indexing** (Law 2).

### 1.3 New error codes (mirroring the record pair exactly)

`16 record count > 4` / `17 field count > 4` gets its list twin:
- **19** — list instantiations > `MAX_LISTS` (refused in `reg_lists`), driver code **82**;
- **20** — a list bound outside `1..=MAX_LIST_N`, driver code **83**.

`Main.ck:19-38`'s comment table is extended; **no code change in `Main.ck`** — the mapping is the generic `63 + err` (`Main.ck:58`). The Rust harness's error prose (`corpus_pure.rs:341-349`) is already stale at 78 and is not asserted; leave it (touching it = a Rust change = full suite).

### 1.4 Envelopes

`Table.ckh`: `MAX_LISTS = 4`, `MAX_LIST_N = 16`, `MAX_ROWS = ((MAX_CONSTS + MAX_FNS) + MAX_RECORDS) + MAX_LISTS = 24`. `Table` grows to `e0..e23`. `MAX_LIST_N = 16` matches the existing `rec<16>` idiom (`Eval.ck:1413`) so the element walks respell an existing literal, and the respelling carries the same comment as `rec<20>` in `Table.ck:221` (handoff bill 1: `rec<N>` takes only an integer literal).

---

## 2. Task list — each sized for one sub-agent run

**Every task T1–T8 touches `src/cklang/**` and `tests/corpus_pure/**` ONLY. No Rust file is edited anywhere in T1–T8 ⇒ the full suite (`./scripts/test-rotate.sh`) is NOT required for any of them.**

Standing verification (run at the end of every task, from the worktree root):

```
V1  /home/baudin/Projects/CkLang/src/rust/target/debug/ckc check src/cklang/compiler \
       --stdlib tests/corpus/stdlib                                   # must be silent
V2  /home/baudin/Projects/CkLang/src/rust/target/debug/ckc --container ck-test \
       --work sh-T<N> test src/cklang/compiler --stdlib tests/corpus/stdlib
       # baseline: 228 passed, 0 failed (handoff.md:36) — must rise by the task's own cells,
       # and NO pre-existing cell may change what it asserts
V3  cd src/rust && cargo test -p ck_driver --test corpus_pure          # the 60 existing rows
```

---

### T1 — the list instantiation row (Table only)
**Files:** `src/cklang/compiler/Table.ckh`, `src/cklang/compiler/Table.ck`. Nothing else.

1. `Entry` gains `erow: Int, n: Int` (`Table.ckh:~70`). Update all five constructors — `no_entry` (`Table.ck:135`), `const_row` (147), `fn_row` (152), `record_row` (159), `seed_row` (165) — each with `erow: 0-1, n: 0`.
2. `ty_size(10) = 64` (`Table.ck:112-125`), commented as `usize` reading its own row in `stdlib/Floor.ckh` (`type usize = u64` → the `u64` newtype's `size: 64`). **`scalar_of` is untouched** — `usize` remains unspellable as a declared type, and the cell `the_scalar_roster_names_every_spelling_and_nothing_else` (`Table.ck:274`) keeps asserting `code_of("usize") == -1`.
3. `fn desc_bits() -> Int = 2 * ty_size(10)` — the descriptor width, spelled once, read off `Types.ck:104`. (A fn, not a `const`: the bootstrap does not fold a call in a const initializer — handoff bill 2.)
4. `const MAX_LISTS: Int = 4;` `const MAX_LIST_N: Int = 16;` beside `MAX_FIELDS`; `MAX_ROWS` becomes the four-term sum; `Table` grows `e16..e23`; `add_row` (175) and `row_of` (190) extend.
5. `fn list_row(erow: Int, n: Int) -> Entry` — kind 5, `code 0`, `size desc_bits()`, `at 0-1`.
6. `fn list_stride(tb, e) -> Int`, `fn list_res(tb, e) -> Int`, `fn list_off(tb, e, i) -> Int` — §1.1's three formulas, each one line, each citing `Eval::field_w`'s law.
7. `fn is_named(kind: Int) -> Bool = kind != 5` and use it in `index_named` (`Table.ck:221`) so a structural row answers no name.
8. `fn list_index(src, tb, erow, n) -> Int` (structural lookup over kind-5 rows) and `fn list_insert(src, tb, erow, n) -> Reg` (monomorphisation: existing → same table err 0; new → `add_row`; past `MAX_ROWS` → err 1 defensive).

**Idiom to follow:** `Table.ck:159-168` (`record_row` + `seed_row`) established both halves — a stored row carries the Σ-total and WHERE, a constant row is computed where it is asked. `Table.ckh`'s row paragraph is the doc template.

**Cells (in `Table.ck`, beside `a_record_row_carries_its_layout_total_and_where_its_fields_stand`, line 314):**
- `a_list_row_carries_its_stride_and_its_reservation` — `List<Int,4>`: size 128, stride 64, res 256, off(2) = 128; over a record row of size 128: stride 128, res 512, off(2) = 256.
- `one_instantiation_is_one_row_however_often_it_is_spelled` — two `list_insert(…, -1, 4)` → `tb.n == 1`, same index; `(…, -1, 8)` → a second row.
- `a_structural_row_answers_no_name` — `index_of` over a table holding only list rows is -1; a later `record_row` named anything still inserts (no phantom duplicate).
- extend `the_table_holds_exactly_the_declaration_envelope` (284) to the four-term sum, and `a_declared_width_is_the_leafs_own_size_field` (277) with `ty_size(10) == 64`.

**Verify:** V1, V2.

---

### T2 — the list TYPE spelling, one walk; the skip learns the surface
**Files:** `src/cklang/compiler/Eval.ckh`, `Eval.ck`, `Recognize.ck` (comment/roster only).

1. `record ListTy { err: Int, erow: Int, n: Int, after: Int }` + `fn list_ty_at(src, len, tb, pos) -> ListTy` — `'List' '<' NAME ',' INTLIT '>'` (kinds: Ident 1, Lt 48, Comma 53, IntLit 2, Gt 49 — `Lexer.ck:396-405`). The element name is `Int` (`erow = -1`) or a **registered record row** (`Table::index_of` + `kind == 4`) — the same TYPE law `field_ty_ok` states (`Eval.ck:1221`). `n` outside `1..=Table::MAX_LIST_N` is **err 20**.
   *This is THE one walk*: registration, the fold's binder, Lower's binder and Recognize's skip all read it — the `parse_fields` precedent (`Eval.ck:1108-1111`: "ONE walk spells the field grammar… read by Recognize's pass 1 and by registration alike").
2. `skip_binder` (`Eval.ck:829`) becomes `('mut')? NAME (':' TYPE)?` where TYPE is one Ident **or** a list-type spelling. Keep the existing law: `mut` requires the annotation (a mutable local is memory and must be sized before the first instruction).
3. `skip_atom_at` (`Eval.ck:620`) gains the LBracket arm: `'[' expr (',' expr)* ']'`, `rec<16>` — the skip is a declared **superset** (`Eval.ckh:101-106`), so it admits the literal wherever an atom stands and eval decides.
4. The index postfix: in `skip_atom_at`'s Ident arm (line 626-637), `k2 == 44` → `'[' expr ']'` then fall into `skip_dots` (so `xs[2].Age` skips as one atom).
5. `store_path_at` (`Eval.ck:868`) admits `NAME '[' expr ']' ('.' NAME)*` as a store target — the D1 law, "one operator, two projections, no second spelling" (`list_element_store_writes_its_slot.cktest`).
6. Error-table docstrings: `Eval.ckh:60-65`, `Recognize.ckh:48-54`, `Gen.ckh:61-64` gain rows 19/20; `Main.ck:19-38`'s comment table gains 82/83.

**Cells (in `Recognize.ck`, beside `a_field_type_is_int_or_a_record_already_registered`, line 854):** the shape pass walks a body carrying `let xs: List<Int,4> = [1,2];`, `xs[0]`, `xs[0] with mut 3;`; a bound of 0 and of 17 are err 20; `List<Nope,4>` is err 1.

**Verify:** V1, V2.

---

### T3 — registration: the instantiations become rows
**Files:** `src/cklang/compiler/Eval.ck` (`register`, `Eval.ckh` docstring).

`reg_lists` runs **between** `reg_records` and `reg_consts` (`Eval.ck:1045-1076`): walk the declarations with `Recognize::next_decl`, and for each `kind == 2` (fn) walk its body's `let` binders, registering each annotated list type through `Table::list_insert`. Bounded by `MAX_FNS × MAX_LETS` — `rec<8>` over decls, `rec<4>` over lets, the same pigeonhole `reg_fns` uses. A fifth distinct instantiation is **err 19**. Order is the law, verbatim from `Eval.ck:1040-1044`: the element's record row must already exist when the instantiation is read.

**Cells (in `Eval.ck` or `Recognize.ck`):** two lets of `List<Int,4>` in two fns → one row; `List<Int,4>` + `List<Int,8>` → two; a list whose element is a record declared *after* it → err 1; five distinct instantiations → err 19.

**Verify:** V1, V2.

---

### T4 — the fold: the literal binder and the index read (pure path)
**Files:** `src/cklang/compiler/Eval.ck`, `Eval.ckh`.

1. **Read the elements in place — never a copy** (the `Lit`/`parse_lit` law, `Eval.ck:1284-1288`, but positional): `fn elem_len_at(src,len,at) -> Int` and `fn elem_pos_at(src,len,at,i) -> Int`, both `rec<16>` walks from just after `[`.
2. `eval_body_at` (`Eval.ck:2003`) gains the annotated binder beside `lit_row_at`'s record arm (2024): a `':' List<…>` annotation → resolve the row with `Table::list_index`, check the literal (element count ≤ `n`, else err 1 — over-cover is as wrong as under, Law 4), fold every written element at its declared width (`eval_leaf_at` for `Int`, `fold_lit_at` for a record element — `Eval.ck:1401`), then `with_bind_rec(cx, nm, <position after '['>, row)`. **Exactly** `eval_rec_let_at`'s shape (`Eval.ck:1984-1998`).
3. The index atom: `NAME '[' <expr> ']'` where the binding's `slot_row` is a kind-5 row. The index must **fold** (Law 1); `i` outside `0..n-1` → **err 15**; `i < elem_len` → fold that element (`Int` leaf, or `eval_path_at` from the element's own literal for `('.' NAME)+` — `Eval.ck:1455`, unchanged); `elem_len ≤ i < n` → **0** (§1.2).
4. An annotated scalar let (`let x: Int = 41;`) rides `eval_const_init` (`Eval.ckh:227`) — one law, no per-type arm.

**Cells (in `Recognize.ck`, beside `a_record_declaration_and_its_literal_fold_to_one_number`, line 817, using `recognize_str`):** the literal + two index reads fold to 42; a literal longer than its bound is err 1; `xs[4]` on `List<Int,4>` is err 15; `xs[5]` on `List<Int,8> = [40,2]` folds to 0; a record-element list's `xs[1].Age` folds; `xs[0]` where `xs` is a number is err 1; a bare list name in number position is err 1 (the `a_record_is_not_one_number` law, line 836).

**Verify:** V1, V2.

---

### T5 — the emitted path: the `let mut` binder, the store, the load
**Files:** `src/cklang/compiler/Lower.ck`, `Lower.ckh`, `Gen.ckh` (the law paragraph only).

1. `GSlots` kind **5** — a runtime LIST local: `v` = its first ELEMENT word's slot index, `r` = its row, `[lo,hi]` ONE interval over every element word (the kind-4 paragraph, `Lower.ckh:48-60`, extended by one line).
2. `slot_words` (`Lower.ck:130`) gains `else if k == 5 { gmax(0, rec_words(Table::list_res(tb, grow(f,i)))) }` — the reservation only; the descriptor's two words are folded numbers (§1.2).
3. `gen_let_mut` (`Lower.ck:1465`) gains the list arm: `list_ty_at` → row; lay each written element at `base + rec_words(Table::list_off(tb,e,i))` (an `Int` element via `e_imm`+`e_store` exactly as `gen_lit_field` line 253-260; a record element via `gen_lit_at` at that base — **unchanged**), then `gen_elem_zero` stores 0 into every slot from `elem_len` to `n`. Bind `gbind(…, 5, base, row, lo, hi)` with 0 joined into the interval.
4. `gen_index_load` — the receiver's slot index + `rec_words(list_off(…, i))`, then **`gpath_at` unchanged** (`Lower.ck:177`) for any `('.' NAME)+` tail with the element's row. `e_load(cx, at, slot_addr(cx, word))`, interval = the local's own — the `gen_field_load` law (`Lower.ck:203-210`) verbatim.
5. `gen_store_at` (`Lower.ck:1518`) gains the index target: `gkind == 5` → the same word computation as (4), the same `e_store`, the same `gnarrow` interval join. One address law for the load and the store — the point `list_element_store_leaves_its_neighbours` pins.
6. `Gen.ckh:19-34`'s plex paragraph gains one line: `words(L) = res(R)/64  —  L is \`let mut NAME: List<T,N> = […]\``.

**Cells (in `Gen.ck`, driven by `compile_str`/`compile_twice`, beside `a_folded_tail_still_walks_the_input_path`, line 346):** an input program with a list local — `err == 0`, the plex word count is `carve + 2 (n's slot) + res/64`, two compiles agree byte-for-byte (`compile_twice`), and the store's image differs from the same program without it.

**Verify:** V1, V2, V3.

---

### T6 — the corpus rows (tests/corpus_pure only)
**Files:** new files under `tests/corpus_pure/` (§3 below, EXCEPT `exit_list_record_42.ck` which is held back for T9, and `exit_list_param_42.ck` which needs T8). No compiler change. **Run probes P1/P2 (§0.4) first — a probe that reveals a refusal becomes a capability cell in the same commit, and the corpus row is held back with the reason recorded.**

**Verify:** `cd src/rust && cargo test -p ck_driver --test corpus_pure` — all rows, 0 failures.

---

### T7 — the record-element list, as selfhost cells (the owner's exit-32 program)
**Files:** `src/cklang/compiler/Gen.ck` (cells only), possibly `Recognize.ck` cells.

The §0.2 re-spelling driven through `compile_str` and asserted: `err == 0`, and — since the pure path cannot carry a store — the exit-32 shape is asserted as an **io** program (carve prologue, the store's value derived from the input byte) with the emitted image's plex reserving `4 × 128 bits = 8 words` for the elements. This is where the owner's program is proven by a machine; it becomes a corpus row the day T9 lands.

**Verify:** V1, V2.

---

### T8 — the fn boundary (list parameters) — the largest, and last
**Files:** `Recognize.ck` (`walk_params`, line 140-158), `Eval.ck` (`parse_params`/`params_from` 976-1005, `Args` 1522, `build_frame`), `Lower.ck` (`callee_frame` 1019, `folded_frame` 1029, `copy_args`).

A parameter's declared type becomes `Int` **or** a list-type spelling (one roster, read by `list_ty_at` — no second grammar). An argument that is a list binding crosses as its **row + element base**, both compiler-computed numbers, so the folded call path (`gen_call_at`, `Lower.ck:1061-1065`) carries it with no runtime cost. `Args`/`GArgs` gain the per-argument row the way `Slots` gained `r` (`Eval.ckh:315-321`).

**Cells:** the `exit_list_param_42.ck` shape through `recognize_str` (folds to 42) and a param-arity/type mismatch refusing. Then land `tests/corpus_pure/exit_list_param_42.ck` (probe P2 first).
**Verify:** V1, V2, V3.

---

### T9 — DEFERRED (owner decision pending): retire the Rust `ListLayout` carrier
Not part of this campaign's execution. Named for the record: `src/rust/crates/ck_lower/src/lower/list_lower.rs:428`, `list_store.rs:117`, `door.rs:91-95`; would flip `record_as_list_element.cktest` to `runs:` and admit `exit_list_record_42.ck` into corpus_pure; requires the full `./scripts/test-rotate.sh` gate.

---

## 3. The corpus files, verbatim

`tests/corpus_pure/exit_list_42.ck`
```
// exit: 42
mod Main

fn main() -> Int {
   let xs: List<Int, 4> = [40, 2, 0, 0];
   xs[0] + xs[1]
}
```

`tests/corpus_pure/exit_list_gap_42.ck`
```
// exit: 42
mod Main

fn main() -> Int {
   let xs: List<Int, 8> = [40, 2];
   (xs[0] + xs[1]) + xs[5]
}
```
*(pins the bound-is-not-the-length law from both compilers: `xs[5]` is inside the reservation and outside the elements — `list_index_past_the_written_length`, `list_bound_is_a_maximum`.)*

`tests/corpus_pure/exit_list_record_42.ck` — **HELD BACK until T9** (bootstrap refuses record elements: `record_as_list_element` → `lower: ListLayout`)
```
// exit: 42
mod Main

record Person { Age: Int, Alive: Int }

fn main() -> Int {
   let people: List<Person, 4> = [ Person { Age: 40, Alive: 1 }, Person { Age: 2, Alive: 1 } ];
   people[0].Age + people[1].Age
}
```

`tests/corpus_pure/exit_list_param_42.ck`  *(needs T8; probe P2 first)*
```
// exit: 42
mod Main

fn head2(xs: List<Int, 4>) -> Int { xs[0] + xs[1] }

fn main() -> Int {
   let xs: List<Int, 4> = [40, 2, 0, 0];
   head2(xs)
}
```

`tests/corpus_pure/io_list_element_store.ck`  *(probe P1 first)*
```
// io: [0] -> 40
// io: [2] -> 42
// io: [1 250] -> 41
// io: [255] -> 95
// io: [] -> 40
mod Main

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let mut xs: List<Int, 4> = [4, 40, 0, 0];
   xs[0] with mut (Bytes::at(buf, 0))::Int % 100;
   Floor::munmap(base, (K)::usize);
   xs[0] + xs[1]
}
```
*(the same five pins `io_record_field_store.ck` carries, one projection over: 255 % 100 = 55, 55 + 40 = 95. Four lets = `MAX_LETS`; one store.)*

`tests/corpus_pure/io_list_store_past_the_written_length.ck`
```
// io: [0] -> 30
// io: [12] -> 42
// io: [] -> 30
mod Main

const K: Int = 4;

fn main() -> Int {
   let base = Floor::mmap((K)::usize);
   let buf = Region { offset: base, size: (K)::usize };
   let n = Floor::read_bytes(0, buf, K);
   let mut xs: List<Int, 4> = [30];
   xs[2] with mut (Bytes::at(buf, 0))::Int % 100;
   Floor::munmap(base, (K)::usize);
   xs[0] + xs[2]
}
```
*(**this row is the owner's semantics** with scalar elements: a literal of length 1 in a capacity-4 slot, a store at index 2, the read back. Bootstrap-proven by `list_element_store_past_the_written_length`.)*

---

## 4. Sequencing

```
T1 → T2 → T3 → T4 → T5 → T6 → T7 → T8      (executed strictly sequentially, one agent per task)
T9 deferred (owner decision).
```
