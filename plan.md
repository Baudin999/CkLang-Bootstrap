# plan.md — the bootstrap's queue

**Status of this file.** CLAUDE.md §1 says this repo "has no roadmap of its
own", and that still governs: work happens here only when `ckc.ck` needs it.
This is not a roadmap. It is the **queue** — what is measured, what is open, and
what the owner has already ruled — written down so the next session does not
re-derive it. Numbers are stamped with the date and commit they were measured
at; a number without a measurement behind it does not belong in this file
(Law 3). The ledger table in §1 was last reconciled against the live constants
on **2026-08-19**, over `dde13e39` plus the marker retrofit in the working tree;
the §4 sections carry their own stamps, and an older stamp is a re-measure
waiting to happen, not a fact.

---

## 0. Where work lands

**`master`. There is no unmerged work and no long-lived branch.**

`wip_v2` was fast-forwarded into `master` on 2026-08-18 and is finished as a
place to work; `master` is the trunk again. The dozens of `slice-*` and
`worktree-agent-*` refs still in `git branch` are spent — every one of them is
an ancestor of `master` or was abandoned. Do not resume one; branch fresh from
`master` if a slice needs isolation at all.

This section used to say branch `worktree-agent-a7936c96325d2015b` (`ec179d8a`)
was NOT merged and had never been observed by the capability gate. **Both halves
were false by the time they were read**: it merged in `d9492c2e`, and the gate
has since run all 475 cells green over it many times. What it carried — the
sixth `Capability` form `monomorphize: NoInstantiation`, and **E0757** split out
of E0742 so one code stops carrying two disjoint admissible sets — is simply in
the tree now, and is described where it belongs: the outcome forms in
`tests/capability/README.md`, the diagnostic in `ck_types::param_args`.

---

## 1. Where the tree stands

Gate: `./scripts/test.sh` — three legs, invoked directly, each computing the
rotating mask itself; it PRINTS what it does not yet cover, so a green there is
a green over part of the tree. `cargo fmt` and `clippy --workspace
--all-targets -D warnings` are not legs and are run separately.

**Last run, 2026-08-18 at `c7ecf99a`:** three legs **ALL GREEN** — unit 1354
passed / 0 ignored, corpus 106 apps, capability 440 cells (475 today). `fmt` clean, `clippy`
**0 warnings**. The uncovered set was swept too (`cargo test --workspace
--tests`): **1610 passed across 74 binaries, one red** —
`architecture::r3_no_file_exceeds_loc_cap`, `ck_driver/src/lib.rs` at 1323 lines
against a cap of 862. That red was **standing, not new**: it reproduced on an
unmodified tree, and it was the one open item this file did not otherwise track.

**RESOLVED, 2026-08-18.** The driver root is split: `outcome.rs` (323 lines —
the `outcome` verb, its args, and the three observers that classify where a
compile stopped) and `run_cmd.rs` (335 — `run` and `test`, which share
`RunArgs`, plus its parser's tests and the `--mem` report). `lib.rs` is 695
against the unchanged 862 cap, and `MAX_FILE_LOC` did not move: the cap was
already tight against `ck_lex/src/syntax_kind.rs` at exactly 862, so this split
earns no ratchet, only the entry's deletion. `test-integration.sh`'s `KNOWN_RED`
is now empty.

| Ledger | Value | Direction |
|---|---|---|
| `CELL_COUNT` | 475 | equality |
| `BROKEN_CELL_COUNT` | 78 | down on a fix, up to pin a new bug |
| `UNMARKED_CELL_COUNT` | 0 | closed — a new cell arrives marked |
| unbounded inventory | 22 components / 10 apps | shrink only |
| `door::CARRIER_COUNT` | 10 | shrink only |
| corpus apps | 36 | — |

**The effect-row law landed, 2026-08-18.** A written `effect` row is now
reconciled against what the body incurs, in both directions — **E0413**
under-declaring, **E0509** over-declaring — so `docs/10-effects.md`'s DELIVERED
claim is true of the compiler and not only of the book. The law is
`ck_effects::rows`, reading the graph ruling #30 reserved for it and using the
`ck_diag` edge that crate had declared and never used; `ck_resolve::effect_rows`
collects rows off `module_fns`, and the driver's `effect_rows::Frames` feeds the
fixpoint from `ResolvedBody::resolutions` — the same map `interface_ops` reads,
so DI and the effect graph cannot disagree about what a call is.

The migration was **273 declarations**: 267 rows added, 6 removed. All six
removals were the same shape — a row restating an effect a callee incurs — and
`tests/corpus_test_run/greeter` was the fixture that had carried it deliberately
all along. `ck_driver/src/lib.rs` went 1322 → 1323 (one `mod` line); that red was
still the standing one at the time of this entry. The driver-root split has
since landed — see §1.

**`--test capability` HAS now been run** (2026-08-18, on the merged tree). It is
no longer the standing debt §6 describes: the peer session's perf pass
(`ed1248a1`) made the gate run the cells 12-way under an optimized compiler
instead of one at a time unoptimized, which is what turned an authorised
6-minute event into an ordinary verification step.

The run came back **RED on 2 targets**, and every failure was real:

- `grammar_structure` — M4's site row read `Types.ck:468`, the corpus measured
  `:467`. The header was the defect; fixed in `22f92ea0`.
- `--test capability` — **3 cells of 440** (475 today), none of them a regression on correct
  code:
  - `const_generic_fn_call` moved FORWARD (`typecheck: E0760` → `codegen:
    Unsupported`);
  - `impl_method_signature_size_param` stopped at a stage **the matrix has no
    outcome form for** — a monomorphisation refusal, which is a real pipeline
    stage with no verb in `Capability`'s five;
  - `money_unknown_currency_tag_is_accepted` went `runs: 42` → `typecheck:
    E0742`, which is the bug the cell documents being **fixed** (`Money<ZZZ>` is
    now refused, and `Money<USD>` still compiles clean — measured). E0742's text
    explains a *tag*-slot refusal in terms of numbers, so the refusal is right
    and the diagnostic carries the wrong fact (Law 2).

The five `money_*` / `tag_newtype_*` cells §6 was worried about were **already
green at `b5668540`** and had simply never been observed. The BROKEN ledger was
overstating by five for that reason alone — which is the cost of the constraint,
now quantified.

---

## 2. What landed this round

Five slices, merged from worktrees into `wip_v2`:

- **`30cb2264`** — a type-level value expression in a value slot folds, and the
  slot cursor advances for *every* argument node. `Pair2<1 + 1, Int>` no longer
  blames `Int` for `size`'s E0742. Evaluator went into `ck_resolve::const_values`
  as a second entry point, not a third evaluator.
- **`2237a6a4`** — value generic binders. `GenericParam` carries a kind
  (`Type { var }` / `Value { ty }`) mirroring `ck_hir::ParamKind`; binders are
  collected from every enclosing generic scope including an impl head; the
  position-specific carve-out that skipped `ImplDecl`'s argument list is
  **deleted**. One rule at every slot: *a name in a value slot is legal iff it
  is bound.*
- **`4a421ced`** — `with mut` over a whole record local is a copy over its own
  frame, not a rebind (a rebind aliases two live records onto one frame).
  Discharged 23 rows from the unbounded inventory.
- **`5ccda797`** — `match` over an `or`-union return lowers. This one also fixed
  a **silent miscompile**: `abi_layout_of` was picking the first member with a
  layout row, so a `Refusal` return was flattening as a `Tally` base.
  `UnsupportedMatch` upstream was the only thing preventing a wrong answer.
- **`1659d9e4`** — the stdlib slice, whose brief was wrong (see §3).
- **`87a25d1b`** — `ml_othello` deleted (owner), and the eight gates that leaned
  on it settled rather than edited-to-compile.
- **`0659629d`** — the merge regression fix (§4).

---

## 3. Owner rulings already given — do not re-litigate

1. **`Collection<T, size: Size>` in `Types.ck` is canonical.** `List.ckh:77`'s
   five-method `Collection<C, T>` is the one that renames. **Not yet done.**
2. **Every BROKEN cell is to be fixed.** The bootstrap must reach 0 errors; it
   is the tool the real application gets built with.
3. **`ml_othello` is deleted.** Done.
4. **The list-literal `max 128` is bad design if it is real.** It was not real —
   a 200-item literal checked clean. **It is real now** (2026-08-18): the parser
   counts, the 129th element is **E0148**, `ck_parser::LIST_LIT_MAX_ITEMS` is
   reconciled against `Grammar.ckx` by `grammar_stage1.rs`, and two capability
   cells pin both directions. The other 28 `max N` bounds in `Grammar.ckx` are
   still declared-and-unenforced.
5. **No new agents** without asking. **One container run at a time**, asked for
   each time.

---

## 4. Open — highest value first

### 4a. Size is carried by the representation — a LAW, not a queue item

**Owner ruling, 2026-08-18.** This section used to read "the monomorphised size
table" and describe a walk that should consume stamps. That framing is retired.
The owner's words:

> I want our coherence table to carry the sizes of the types themselves. I also
> want every let, every function, every const, every lambda, etc to carry its
> size and reference to the coherence table in the representation. This allows
> for easy size lookup and plex definitions.

and, on the three objections raised against it:

> 1. `String<64>` is not `String<128>` if that is not clear. It's a bug.
> 2. Every type should have a row. every newtype, every type, every record,
>    every data. **We are monomorphic**
> 3. They don't exist, but it needs to exist

All three objections dissolved under investigation, and the code's own comments
are the evidence.

**Monomorphisation is not end-to-end, and the boundary is sharp.** Generic `fn`s
are stamped (`compile/mono.rs:316-361`, a worklist fixpoint). Generic **impls**,
generic **records** (`compile/maps.rs:216-233`) and generic **`data`**
(`compile/maps.rs:236-238`, "LC6 stamped generic **fns** only") are not. So the
coherence key's size wildcarding is not a design — it is the workaround for the
impl stamp that was never minted. `capture_env` (`ck_types/src/method_call.rs:468`)
already binds `sa = 4` from `String<4>` against `String<sa>`: an impl
monomorphiser that runs per call site, mints nothing, and discards its result.

**One defect, three faces — all "computed, then thrown away":**

| face | discards | who already computes it |
|---|---|---|
| the coherence key | the size argument, from the key | `capture_env` (`method_call.rs:468`) |
| the size walk | the substituted frame | `user_fns.rs:375` `types.substituted(subst)` |
| the frame plex | per-slot `(offset, size)` | `frame_layout` (`arena_size/frame.rs:60`) |

Faces 1 and 2 are the same sentence with `impl` swapped for `fn`. The old §4a
saw only face 2 and called it orthogonal to the table; it is not.

**Un-wildcarding is cheaper than it sounds.** 15 impls carry a symbolic value
parameter, all stdlib; **230 of 245 key identically** un-wildcarded; no corpus
app declares one. Of 7 reader sites, three (`fields.rs:425`,
`predicate_check.rs:107`, `mono.rs:208`) *already hold the full applied `Ty` and
discard its value arguments before probing* — the same collapse in three more
places, not a dependency on it. And a stamped impl mints a **row, not a body**:
`Prelude.ck:478-483` states the rule (the head is size-generic and carries the
arithmetic; the method signature is bare, because the bound is a type-level fact
and not a runtime one), so every stamped row maps to the same method `FnId`.

**Measured, on `ml_tictactoe` — the head arithmetic already folds to exact
numbers and is already discarded:**

```
Concat[String<64>,  String<64>, String<128>]
Concat[String<128>, String<64>, String<192>]
Concat[String<192>, String<64>, String<256>]
Concat[String<256>, String<64>, String<320>]
```

The Law 1 payoff: `Prelude.ck:457`'s `Alloc::os_acquire(total::usize)` is one of
the 13 condemned allocation sites in the M1 inventory, and its destination bound
`sa + sb` is a compile-time number the head computes and the key throws away.

#### Landed (2026-08-18)

- **Slice 1** — cascade reordered (`build_field_types` / `build_payload_types`
  above `lift_signatures`; the only real edge is `coherence ← trait_methods`);
  `ProjectSizeTable` added as a `BTreeMap<Ty, TypeSize>` memo over `type_size`,
  keyed on `Ty` because `String<64>` ≠ `String<128>` is the ruling. Verified
  inert: 146 apps, both corpus roots, 584 files byte-identical, against a
  two-baseline noise floor. Architecture rule **S1**: a `TypeSize` may only be
  constructed inside `arena_size/`.
- **Slice 2** — `frame_size` deleted; the per-slot `(offset, size)` layout is
  stored on the fn that owns it (`LoweredUserFn.declared_frame`), **not** in a
  cascade-filled `Tables.frames`: the set `FrameReport::join` walks is the
  *lowered* set including mono stamps minted during lowering, so a cascade table
  would need a lookup-with-fallback — two paths that must agree, the exact shape
  of the §6 regression.
- **Slice 3** — impl instantiations recorded (`TypeckResults::impl_insts`),
  nothing reads them yet.

None of the three moved a ratchet. That is what zero-behaviour-change looks like.

#### Next: slice 4 — un-wildcard the key

`tag_of_arg` (`coherence_key.rs:85-96`) returns `Some` for `ConstValue::Int` as
it already does for `ConstValue::Tag`; `decide` / `impl_of` / `implements` take
the full `Ty`; concrete rows are minted from `impl_insts`. **`capture_and_subst`
must become a table read, not stay beside the row** — otherwise there are two
answers to "what does `sa` bind to here", which is the failure `const_fold.rs:5-10`
exists to make visibly hard.

Confirmed implementable (slice 3's finding): the output substitution
`String<sa+sb>` → `String<6>` is computed by `subst_and_eval_ty`, already lands
in `subst_map`, and is simply discarded.

Two things slice 4 must decide first, from the same probe:
- some rows carry `Ty::Unknown` (`Add[_, u64, _]`) — fail-soft captures;
- some rows carry a **bare, un-instantiated head** (`Collection[List, i64]`,
  `Sliceable[List]`). That is §4f's `Collection::at` defect in the new data. An
  un-instantiated generic impl head has no size; decide what it means before
  minting a row from one.

The cell that makes the ruling machine-checked:
`sizeof::<String<128>>() - sizeof::<String<64>>()` must exit **64**. A key that
collapses the two returns 0 and cannot pass.

Remaining slices: 5 (size graph consumes fn stamps — the 14 rows; retires 4
`door::CARRIERS`), 6 (readers convert; E0761 names its unbounded component
instead of inferring it from a missing map entry), 7 (generic records and
generic `data` — the last two monomorphisation faces).

### 4b. The `Collection` rename (ruling 1)

```ck
// Types.ck:93 today — passes the ELEMENT where the collection belongs
newtype List<T, size: Size> composes Collection<T, size>, …
newtype Map<K, V, size: Size> composes Collection<V, size>, …

// after — matching String's already-correct shape at Types.ck:61
newtype List<T, size: Size> composes Collection<List, size>, …
```

Blocked on one thing: `size_of` only becomes *implementable* once a value binder
can be read in a method body. Today both spellings are compiler walls —
`fn size_of(c: List) -> Size = n` is **E0301** (the impl head binds `n`, the body
cannot read it) and `= c.size` is **E0718**. So the rename and that body-side
binder work land together, or `size_of` stays E0728 with a tidier trait name.

Note `composes` clauses were **never read back** by the compiler — measured. A
clause with no matching impl checked clean. That is no longer true of the one
clause the docs promise a body for: since 2026-08-18 `record … composes Equals`
is expanded by `ck_load::derive` into a real `impl Equals<…>` (§4c). Every OTHER
composed trait is still a clause nothing reads back, and that is still a hole
worth a cell.

### 4c. The 77 BROKEN cells (ruling 2)

**`Ord<String<n>>` was written, 2026-08-20: 475 → 478 cells, 78 → 77 BROKEN.**
`string_ord_is_composed_but_never_implemented` is closed by carrying out its own
BROKEN text — "lexicographic order is writable today … nothing is blocked; the
block was never written." Zero Rust changed. `str_cmp` in `Prelude.ck` is the
`Equals<String<n>>` walk a hundred lines up with a three-way verdict instead of
a two-way one: `Bytes::at` over the common prefix until the byte difference is
non-zero, then `la - lb` for the tie. The cursor is a `let mut` pair, not the
scratch region `Bytes::byte_eq` allocates for its counter, so rule M1's
`Prelude.ck` row stays at 13.

Three WORKS cells landed with it because the fixed cell cannot discriminate:
`"ab" < "ac"` is equal-length and differs in the last byte, so an implementation
that never read a length passes it, and `le` / `gt` / `ge` were four lines of
stdlib that nothing executed. The three pin the length tie-break, the rule that
a differing byte outranks a length, and the strict/weak split on equal operands.
Same discipline as the character sweep two commits back, and it found one thing:
`a && b && c` is E0146, so the four-glyph cell parenthesises in pairs.

**Wave 0 was read end to end in the same hour, and it is five cells, not nine**
(`problems.md`). Two `size_of` cells moved to Wave 5 — `= size` reads a
head-bound parameter as a value and no scope binds it. The composed-`Error`
field moved behind Wave 1: its one-line-looking fix would paint the cell green
over a value at offset 0 of a frame whose ABI row has zero slots. `return` and
`s[i]` stay in Wave 0 and are real slices. "One wall, two spellings" for
`collection_len` and `s[i]` is refuted: different refusal sites, different
stages, different fixes; the gate keys on the error variant, which is why two
defects looked like one.


**The string surface, swept, 2026-08-20: 467 → 475 cells, 75 → 78 BROKEN.** Not
a feature and not a fix: the character and byte surface MEASURED, after the
audit that followed `String::from_chars` found how little of it any gate ran.
Five green cells cost the BROKEN ratchet nothing and are the point of the sweep
— `Char`'s six operators (four were run by nothing), `c::Int` and back,
`Show<Char>` at all four UTF-8 widths (the 4-byte branch was run by nothing),
`from_chars` at `len == size` with every character four bytes wide, and
`==`/`!=` between two computed strings (every other string equality
in the repo has a literal on one side, and `!=` had no run at all). Three are
BROKEN and all three predate this commit: `string_chars_view_has_no_method`
(the read half, E0728, previously a sentence in three files and a number in
none), `string_index_read_does_not_lower` (`s[i]` checks clean and dies at
`codegen: Unsupported`), and `collection_at_on_a_string_does_not_lower`
(`lower: MissingVariantTag`, where the same call on a `List` is
`lower: PayloadLayout` — two receivers, one library function, two refusals).
Reading a string now has three spellings on the board and each stops somewhere
different; what runs is `Bytes::at(Bytes::of_str(s), i)`.

**The character surface, 2026-08-19: one closed, two opened, 74 → 75.**
`string_char_surface` is fixed. `String::from_chars` is in the bootstrap stdlib
and encodes UTF-8 through `Show<Char>`, so lexing a string in CkLang is
writable and the one cell on record as blocking `ckc.ck` no longer does. Zero
Rust changed: the construction route is the one `impl Concat<String, String>`
already ran. Landing it meant crossing a union return and a union match, and
both crossings were wrong. `a_union_return_from_a_bare_tail_carries_no_tag`
records a `fn` tail that returns a union member with no tag, so the caller
traps on the residual `ud2` after a clean check (exit 132 is 128 + SIGILL).
`a_bare_capitalized_match_arm_is_a_catch_all_binder` records a bare
`EmptyString ->` arm binding a local instead of testing a type, returning 7
where the source says 42. The second is the one that costs today:
`corpus_parked/route/Parser.ck` writes the bare spelling four times, so its
whole error path is miscompiled.


**Closed 2026-08-18, 43 → 42: an effect's mock was mandatory and unenforced.**
`effect_declaration_without_a_test_block` is fixed and keeps its name — it names
the position, and the position is what it still pins, now as a refusal. The
tempting misreading is that the grammar settles it: `effect_decl` admits
`effect_member{0,64}`, so a blockless effect PARSES. It parses because the
grammar bounds what parses, and never claimed to bound what is well-formed. The
rule was already written down one accessor away —
`ck_syntax::EffectDecl::test_block`: "every effect *must* declare one …
enforcing the rule is a resolver-stage concern, not the parser's." The cell was
pinning a promise the tree made and no pass kept.

**E0510** (`ck_resolve::effects`) is that refusal, anchored at the effect's own
name. It runs inside `collect_project_effects` — the front-loaded, project-global
walk that already owns E0501 — because declaration completeness is the same kind
of fact as name uniqueness: a property of the declaration, knowable from the
declaration alone, that must hold before any call site resolves. The effect still
registers when the block is missing; refusing to would cascade unknown-op errors
over every use of an effect whose only defect is at its declaration.

The check is on **presence**, by ruling. A mock's operations mirror the effect's
— same names, same signatures, bodies free to be empty — but that shape is not
machine-checked, so an empty `test {}` satisfies E0510. A marker effect with no
operations owes the block too: one law, no carve-out for the degenerate arity.

What moved beside the check: `Panic`, `Assert` and `Verdict` — the three stdlib
effects with no mock — now carry one, mirroring their operations with empty
bodies. `-> Nothing` accepts an empty body, so `Panic::raise`, the operation
that looked unmockable, was not. Its *overload* is another matter: an effect
body is the one place CkLang allows an operation-name overload, and a `test { }`
block's members share one flat scope, so the second `raise` is E0305. `Panic.ck`
carries the arity-2 mirror and says why; the gap is pinned as the new BROKEN
cell `an_effect_mock_cannot_mirror_an_overload` (`CELL_COUNT` 464 → 465,
`BROKEN_CELL_COUNT` 42 → 43). Net: one cell closed, one opened, the queue the
same length — a defect retired and an equally real one found underneath it.
31 further mirrored blocks landed
across the fixture trees — 12 capability, 5 resolve, 12 types, 1 lex, 1 parser —
because every `.cktest` runs the whole pipeline and reconciles diagnostics,
`# expected: cst` ones included; no fixture here is stage-scoped enough to be
exempt. `tests/parser/effect/marker_with_generics` is the one deliberate holdout
(owner): it keeps the bare `effect Alloc<Ctx> {}` it was written to pin and now
carries E0510 as a trapped expectation beside its CST, which says on one page
that the marker shape parses clean and is refused after. The book's two "optional" claims
(`docs/10-effects.md`, `docs/12-testing.md`) were false the day the accessor was
written and are corrected.

**Closed 2026-08-18, 44 → 43: the entry ABI, refused at the wrong door.**
`fn_main_declares_a_parameter` is fixed and keeps its name — it names the
position, and the position is what it still pins. Two stages gave two answers
about one arity: `ckc check .` exited 0 and called the program clean, and
`ckc run` died with `codegen failed: unsupported Floor IR form` at the span of
the parameter's USE. The cell had read that as a lowering gap. It is an arity
gap, and the arithmetic is one word — `crt/ck_start.s` calls `ck_entry()` with
an empty argument list, so an arity-one entry declares a frame word that no
caller anywhere in the image writes. Law 4 in the "declared > actual"
direction, and knowable from the declaration alone.

**E0763** (`ck_driver::compile::entry_abi`, 77 lines) is that refusal, anchored
at the parameter's own name so the diagnostic quotes the author's text instead
of an IR form. It runs from `compile::typecheck::run_type_cascade` — the ONE
pass `ckc run` and `ckc check` share — because the disagreement is the defect,
and a second call site is a second chance to disagree. It is not gated on which
entry was asked: `ckc test` never calls an app's `fn main`, but that makes the
parameter unreachable rather than supplied (`crate::door`'s reading of ruling
#41 — one law, no test carve-out).

Nothing else moved: no lowering arm was added and no Floor IR form grew. The
program now stops before F1, so the arm that used to die never runs.

**Closed 2026-08-18, 45 → 44: a `String` module `const` could not be READ.**
`a_module_const_string_does_not_fold` is fixed and renamed
`module_const_string_is_read`. The cell had diagnosed the const FOLDER as having
no answer for a two-word value; the real frame was narrower — the fold's literal
reader admitted `IntLit` / `TrueKw` / `FalseKw` and `StringLit` was simply not in
the set, so the value never reached the interner's registry and every reference
read absence as "not a compile-time value" and refused with
`lower: ConstUnfoldable`. The immediate was never missing: `ConstVal::Str` is
what a `String` LITERAL in a body has always lowered to.

One value form crosses one registry and there is still exactly ONE module-const
evaluator. `ck_resolve::const_values::read_literal` decodes a `StringLit` through
`ck_hir::decode_str_literal` — the same escape table the lexer, the checker's
measure and `ck_lower::read_str` already share — `ck_hir::ConstScalar` gains
`Str(Box<str>)` (losing `Copy`), and the driver's `DeclaredShape::Str` admits it
at any declared width. Width stays the type stage's: `const t: String<2> =
"abcdef"` is **E0702** at check time and never reaches the fold (measured), so a
second width law in `admit` could only have converted that diagnostic into a
silent refusal. `admit`'s `_` catch-all is gone with the fix — the mismatched
pairs are spelled out, so the next value form added without its match line is a
compile error rather than a const that quietly stops folding.

This entry also corrects the §1 ledger row, which read 42 against a source value
of 45 (and `CELL_COUNT` 442 against 464) before this commit — stale prose, not a
gate; the numbers above are the source's.

**Closed 2026-08-18, 43 → 42: the derive had no body.**
`auto_derived_equals_on_a_record_does_not_lower` is fixed and renamed
`auto_derived_equals_on_a_record`. Coherence phase 2 allocated an `ImplId` with a
span and NO methods — enough for `T is Equals` to probe Yes, so `p == q`
resolved, typed `Bool`, and `ckc check` reported CLEAN — and codegen then found
no `FnId` behind it and died on `unsupported Floor IR form`. The row existed; the
body never had, and the comment above the phase said as much. `ck_load::derive`
now writes it source-to-source on the §2a actor desugar's precedent
(`plan_traits.md` §3: "there is no compiler-level `==`"), consuming the `Equals`
token from the clause so `ck_types` needed no change at all. It expands only
where the equality it writes genuinely resolves — stricter than **E0711**, which
passes a record whose field is a `data` (the still-OPEN
`data_sum_composes_equals_has_no_equals_method`), a shape the stdlib's `LogLine`
has and every app's closure carries. Records out of reach — `snake`'s `Player {
body: List<Pos, 256>, … }` — keep their clause and their behaviour byte for byte.
`CELL_COUNT` 440 → 442 for the two discriminating cells that land with it
(fields-differ → 7, and the `!=` glyph).

**Opened 2026-08-18, 43 → 44: `a_floor_load_in_a_test_fn_body_does_not_lower`.**
Found building the console (§4g). `Floor::load::<T>` written directly in a
`test fn` body reaches codegen unresolved; the `Floor::store` beside it lowers,
and the same load reached through a cross-module `fn` (`Alloc::read`) lowers on
both entries. So it is which bodies the test entry stamps, not the leaf —
`ck_driver::compile::test_compile::merged_dispatch` scans cross-module bodies as
its third input, and a leaf written in the test body itself is not in that scan.
Blocks nothing: the console reads its control block through `Stdio::last_len`,
a cross-module call and the better surface regardless. The raise is the one the
gate's own message sanctions ("pinning a newly found bug is good work").

**Closed 2026-08-18, 44 → 43: the head-shape tail.**
`data_variant_does_not_lift_to_its_union_across_a_module` is fixed and renamed
`data_variant_lifts_…`. `ck_types::lift::lift_type_expr`'s two-segment
`Mod::Type` branch returned `Ty::nominal(id, [])` straight off the nominal-roster
hit, skipping the `data_or_nominal` tail every bare head takes through
`lift_scope_head` → `nominal_ty_of`. Same `TypeId`, two shapes: `Shade` lifted to
its variant union, `Hue::Shade` to the opaque nominal — so
`assignable(Shade::Dim, elem)` took case 2 (tag membership, holds) inside the
declaring module and case 1 (TypeId equality, `Shade::Dim != Shade`) outside it,
giving E0714 per element and E0702 on the literal. The branch now ends in
`data_or_nominal`. The cell's OWNER CALL — "is a variant module-private in
element position?" — is answered: it is not, in any position. It declares
`runs: 42`; the `typecheck: E0702,E0714,E0714` row in the table below is spent.

**Two closed since the table below was measured (2026-08-18). The second is the
LC10 boundary emit order, 45 → 44:**
`a_loop_bound_raise_in_the_entry_tail_is_swallowed` is fixed and renamed
`…_is_reported`. `ck_codegen::cfg::emit_return` emitted the boundary tag load at
the top of the function, ahead of the `match mode` that emits the tail, so for
`Return(Some(call overrun))` the order was `load tag` (0) → `brif` →
`call overrun` (stores tag = 1) → `return dummy`: the check ran before the call
it existed to observe, and the propagation dummy became the exit code. The
`let`-slot twin escaped because its call is a Floor statement emitted ahead of
the terminator; a `Panic::raise` tail escaped because `raise_lower::lower_tail`
emits its own in-block check for a call in the may-raise fn set, which is seeded
only from `Panic::raise` op references. The check now sits at each
`ReturnMode`'s own return site, after the tail. The may-raise seed is
deliberately not widened — that would re-mask the mis-ordered emit rather than
fix it, and `plan_call_stack` §2.2 needs the branch to exist at the entry.

**The first: the FS5 arena on
the test entry, 46 → 45.** `a_list_literal_in_a_test_fn_body_fails_the_suite`
is fixed and renamed `…_runs`. The test path lowered `Arena::alloc` into its
object and not `Arena::install`, and passed `None` for the entry's install fn on
the reasoning that it "retargets allocations in the codegen tier rather than
through an entry prologue" — true of WHERE an allocation goes, and not of
whether the arena exists. Every allocating `test fn` bumped against a zero
header (`0 + n > 0`) and raised `OutOfMemory::Exhausted`. Both halves of the
pair now reach the test object and the prologue runs, the same one a `fn main`
program gets (`compile::testfloor`, `ck_codegen::test_object`). Nothing in the
list tier moved, which is what the cell had said all along.

`tests/corpus_test_run/lists` moved with it — measured after the fix, `ckc test`
reports `2 passed; 0 failed`, where the cell recorded both as failing.

**The hole that hid it is still open.** `tests/corpus_test_run/*/run.md` has no
`tests:` verb — the leg reconciles `exit:` only, and `lists/run.md` declares
`exit: 0` — so an app whose suite reports failures is green on a gate that never
looks at a tally. The capability matrix is the only place a test-suite tally is
pinned today. Closing it means a `tests:` line in the `run.md` grammar for the
36 apps that declare `test fn`s; not done here.


By declared outcome, **re-measured 2026-08-18** after the operator/newtype and
literal-scan slices (54 → 47: −6 operator, +1 residue, −2 money literals):

| Count | Outcome |
|---|---|
| 11 | `codegen: Unsupported` |
| 7 | `runs: 42` |
| 3 | `lower: ListLayout` |
| 3 | `codegen: Backend` |
| 2 each | `typecheck: E0718`, `runs: 0`, `lower: WithMutTarget` |
| 1 each | `typecheck: E0760 / E0728 / E0722`, `typecheck: E0755` and `E0755,E0751`, `typecheck: E0702,E0714,E0714`, `typecheck: E0302,E0302`, `typecheck: E0118,E0019`, `typecheck: E0023,E0024,E0013`, `typecheck: E0140,…` (8 codes), the two remaining lex cascades (`E0008,…`), `lower: UnionValue / RecordLayout / PayloadLayout`, `runs: 1`, `tests: 0 passed, 1 failed` |

`codegen: Unsupported` is still the largest single cluster, but it is no longer a
third of the ledger — the 16 that framing was built on are 11, and five of the
six cells the last sweep targeted turned out to have been **already green**,
unobserved, since `b5668540`.

Three cells are **not in these counts** and are unsettled as of `acada4eb`: the
gate's three failures (§1). `impl_method_signature_size_param` in particular
stops at a monomorphisation refusal, which is a real pipeline stage that
`Capability`'s five outcome forms cannot spell — the matrix needs a sixth verb
before that cell can declare the truth.

### 4d. The trap ledgers — the real "0 errors" target

11 of 36 corpus apps refuse at `ckc sizes`; the other 25 are clean. Every one of
the 11 now carries a `trap.md`. **Re-measured 2026-08-18** — the same eleven
apps, 80 diagnostics between them:

| app | errors | codes |
|---|---|---|
| `algorithms_BFS_trapped` | 13 | E0702 x9, E0723 x2, E0728 x2 |
| `algorithms_BST_trapped` | 4 | E0702, E0723, E0728 x2 |
| `algorithms_DFS_trapped` | 12 | E0702 x5, E0708 x2, E0728 x5 |
| `algorithms_Dijkstra_trapped` | 1 | E0301 (`Map::new`) — hides 17 behind it |
| `algorithms_MergeSort_trapped` | 9 | E0712 x3, E0723 x2, E0728 x4 |
| `algorithms_TopoSort_trapped` | 11 | E0702 x6, E0723, E0728 x4 |
| `calc` | 6 | E0704 x2, E0718, E0722, E0723 x2 |
| `snake` | 4 | E0301 x3, E0078 — resolution-stage, all declared |
| `stdlib` | 8 | E0751 x8 (`from_literal` vs `Captures`) |
| `todo_effect` | 8 | E0701, E0702 x3, E0704, E0718, E0723, E0728 |
| `types` | 4 | E0718 x2, E0726 x2 |

**No app closed, but most of the ledger did.** `List::filter` / `map` /
`contains` / `len` and `++` (`Concat`) **all resolve now** — the E0728 rows that
dominated five trap files are gone, replaced by the bound arithmetic behind them
(E0702 / E0723: `[v, ..rest]` narrows and `xs ++ [v]` widens, and neither fits
the fold's own parameter). `E0706` no longer fires anywhere. The **last missing
list row is `Equals`**; `fold` is the only other absent method. Seven of the ten
trap files had drifted and were corrected in the same commit.

**Why they drifted, which is the structural finding.** `ck_driver/tests/corpus.rs`
reconciles `closure_diagnostics` — **resolution only** — so the machine-read
```trap``` blocks cover resolution and nothing else, deliberately (`app.rs`: "the
type stage belongs to the check command, not the reconcile's front-end-
completeness contract"). Only `snake` and `algorithms_Dijkstra_trapped` refuse at
resolution; every other refusal is typecheck, and every typecheck claim in every
`trap.md` is therefore **unreconciled prose**. That is the Law 3 hole, and it is
why a re-measure was needed at all.

**`types` was the undeclared refusal; both halves are now settled.** `Eq` was a
stale spelling — the live roster is `Equals` (`stdlib/Types.ck:93-95`,
`DERIVABLE_TRAITS = ["Equals", "Hash"]`) — so the E0753 x2 was an authoring bug
in the app and is fixed. The remaining 4 are real compiler gaps (the
parameter-as-field read, and `{}::<T> with v` read as an anonymous record) and
are declared in a new `tests/corpus/types/trap.md`.

### 4e. Item 4, parked by the owner

Qualified `Mod::SIZE` in a type slot. Needs `ProjectModuleTable` threaded into
`lift_type_ref` and everything downstream. Not started, deliberately.

### 4f. Smaller, named

- `impl Types::Collection<…>` is **E0753** — a qualified trait name is not
  admitted in an impl head, so a shadowed trait cannot be implemented at all.
- `Collection::at(0::usize, strs)` on a `List<String<64>, 4>` typechecks as
  `Option<Int>` — the impl head binds `Int` as the element and receiver matching
  ignores the list's actual element. Harmless today only because `at` does not
  lower (`PayloadLayout`).
- A value binder still lifts to `Ty::Unknown` at a type position; nothing
  monomorphises it yet. Pinned by `const_generic_fn_call`.
- A trait head's own top-level value slots are not collected as binders (the
  interner records generic params per `TypeId`, not per `TraitId`). Unreachable
  today; noted in `param_args`' module doc.
- The other 28 `max N` bounds in `Grammar.ckx` are declared and unenforced. Each
  one that gains enforcement gets a row in `grammar_stage1.rs ·
  the_parser_enforces_the_declared_list_literal_bound`'s shape.
- Dead `docs/…` links: **none left** under `src/` or `tests/` as of 2026-08-18
  (124 delinked in `src/`, 8 in `tests/`). Prose citations by filename remain,
  which is what CLAUDE.md §6 now prescribes.
- **`ckc check` and `ckc run` disagree on the same program.** `let x: Nope = 1`
  runs, and `ckc check` refuses it E0760. The matrix **cannot pin this**: `entry:`
  admits `run` and `test`, not `check`. Two paths that must agree, with no
  witness — the §6 shape. Wants either a `check` entry or a gate that reconciles
  the two projections.
- **`Money<3>` checks clean.** A literal token in a closed-tag slot is never
  visited by `param_args` (the walk diagnoses *node* arguments only), so
  `lift_generic_args` builds `Ty::Value{ ty: Currency, value: Int(3) }` — a
  number admitted where only a variant is lawful. Exact mirror of what E0757
  refuses; Law 4 under-cover. Wants
  `money_a_number_fills_the_currency_tag_slot`, `runs: 42`, `STATUS: BROKEN`
  (`CELL_COUNT` +1, `BROKEN` +1).
- ~~`impl_method_signature_size_param` is an unmarked broken cell.~~ **DONE
  2026-08-19**, inside the marker retrofit rather than in its own commit — the
  decrement it was being held back to keep visible stopped existing when
  `UNMARKED` went to 0. It is `STATUS: BROKEN`, and it is one of the 31.
- **`inner_match` matches only the leading class-and-quantifier** of a capture's
  inner pattern and drops the rest (`LiteralDSL.ck:364`). `<h: digit+ 'h'>`
  accepts bare digits and never checks the `h`, so **`24s` folds to 24 HOURS**.
  Masked only by the codegen park. **Do not close the park alone** — it flips two
  `timespan_*` cells green over a wrong answer. The fix is CkLang content in
  `~/Projects/CkLang/src/cklang/`, not here; `tests/corpus/stdlib/` is a
  byte-identical copy and editing it here desyncs the owning repo.
- **`corpus.rs` reconciles resolution diagnostics only.** Nine of the eleven
  trapped apps refuse at *typecheck*, so nine `trap.md` files were unreconciled
  prose and had drifted. `app.rs` carries a written rationale ("the type stage
  belongs to the check command") — changing it is an architecture decision, not
  a fix. Highest-value structural follow-up in this file.

### 4g. The console landed, and the shape of what it cost (2026-08-18)

`Stdio` / `effect Console` / `StdioConsole` are in `tests/corpus/stdlib`, with
six capability cells, `tests/corpus_test_run/console_io`, and a section in
`docs/13-floor.md`. Demand: the self-hosted compiler already takes its input
through `Floor::read_bytes(0, …)` (`fn_main_declares_a_parameter`'s prose) and
writes diagnostics, and `tests/corpus/ml_tictactoe` had hand-written a console —
a `say`, a byte writer, and a buffered fd-0 reader with its own control block —
which is the standard library admitting it had none.

**Three constraints wrote the API, and each is a gap showing through.** Worth
keeping because the next unit above the floor will hit the same three:

1. **No `Alloc`, so no `++` and no `show_i64`.** `Alloc` is condemned and the
   self-hosted stdlib excises it, so `Stdio::line` is two writes rather than one
   (`s ++ "\n"` mmaps) and integers render through `Stdio::int_into(scratch, n)`
   rather than `Prelude::show_i64` (which mmaps twice and releases one). The
   three units hold ZERO condemned sites; the 14 blessed sites (§ the M1 table)
   are all in what exercises them.
2. **End of input is `-1`** because `String` is structurally non-empty and
   `match` over a union does not lower — so it cannot be `""`, `Option`, or
   `Result`. An Int sentinel is what was left, not what was preferred.
3. **`Console`'s operations all return `Unit`**, because binding an effect
   operation's result in a free `fn` leaves the frame slot unresolved and E0760
   shuts the door. `read_line` reports its length at `ctl[32]`, read back through
   `Stdio::last_len`. Close that gap and `-> Int` becomes spellable, and the
   whole control block gets simpler rather than being deleted.

**The finding worth acting on: a program still needs `Floor` and `Alloc` to use
the console.** `Stdio` hides the syscalls, but its input half needs a writable
`Region` and three of them, and CkLang has exactly one way to get one:
`Alloc::os_acquire`. So an app opens with `Alloc::os_acquire` + `Alloc::slice`
before it can read a line, and both names are condemned scaffolding. `prepare` /
`script` / `last_len` were added to stop callers hand-poking `ctl`'s offsets with
`Floor::store`, which removed the floor from the read path — but nothing here can
remove the acquisition, because the memory has to come from somewhere and the
slot model is not built. The retirement of these 14 sites is the same work item
as the retirement of `Alloc` itself (§4a, `plan_determinism`); a `Console` that
carries its own placed buffers is what that work makes possible, and this unit is
now a concrete consumer waiting on it.

**Also measured, and it is a defect in prose:** `Log.ckh` claims "the test path
resolves the bundled mock automatically". It does not — `Log::info` in a `test fn`
prints through `StdoutLog`, and `Console::line` behaves the same. `Console.ckh`
says so instead of repeating it. `Log.ckh`'s sentence is still there and is still
false; correcting it is a one-line edit nobody has been asked for yet.

---

## 5. Facts that cost time to establish — do not re-derive

- **The gate had no `--no-fail-fast`.** One stale red hid three live ones,
  including two architectural violations. Fixed in `e606c79b`; do not remove it.
- **`--test capability` has no per-cell selection.** Two `#[test]` functions;
  `capability_matrix_matches_the_compiler` runs all 475 cells with container
  executions. A filter selects test *functions*. Verify a cell by hand with
  `ckc check` instead.
- **`BROKEN_CELL_COUNT` does not only ratchet down.** The harness's own
  assertion sanctions raising it to pin a newly found bug.
- **The machine is thermally concentrated, not thermally loaded.** One
  single-threaded process pins one core at ~88°C while load average sits near 1
  and every other core idles at 35°C. It is single-core boost, not fleet size —
  a single test binary reproduces it. The mitigation was `rotate-exec.sh
  --serial` (rotate *which* core absorbs it); that wrapper is deleted and its
  narrow-mask mode has no caller today — `scripts/lib/rotate-cpus.sh` still
  carries the topology walk a serial pin would need.
- **"Keep run gates out of the loop" is RETIRED as of `ed1248a1`.** The gate was
  slow because it ran an unoptimized compiler one cell at a time, not because
  running cells is inherently expensive. With `[profile.dev] opt-level = 1` and a
  12-way sweep (capped at the same 12 as `[build] jobs`, deliberately — a gate
  that grabs every core is indistinguishable from the synthetic load CLAUDE.md §5
  forbids), the full gate is a normal verification step rather than an authorised
  event. **Gate the merge.** The reasoning that made avoiding it seem prudent is
  the reasoning that let a regression through (§6).
- **A 200-item list literal checks clean.** — no longer true as of 2026-08-18:
  the parser counts and the 129th element is E0148 (ruling 4, §4f).
- **`composes` clauses are never read back.** A clause with no impl checks clean.

---

## 6. The lesson from this round, worth keeping

Every agent verified honestly inside the limits it was given, and the limits had
a hole exactly the shape of a real bug: forbidding `--test capability` on thermal
grounds removed the only harness that runs the `money_*` cells, and a genuine
regression — E0742 on correct code, eleven cells — reached a merge because of it.

The regression itself was an asymmetry, and it is the shape to watch for: closing
a blind spot on **one** of two paths that must agree. `resolve_head_type_id`
gained a project-roster fallback; `resolve_named_type` did not; so a head
resolved globally while its parameter's declared type stopped at module scope.
The module doc had already *claimed* the invariant — "what checks and what lifts
can never disagree" — which is exactly the kind of prose Law 3 says to distrust
until a cell holds it.

When a constraint forbids a gate, write down which claims that gate was the only
witness for. That list is the risk register for the merge.

### The sequel (2026-08-18): the constraint was the defect

The right response to "the only witness is too expensive to run" turned out not
to be better risk registers. It was to **make the witness cheap** — `ed1248a1`,
and the gate stopped being an event.

What the first run found, the moment it was affordable:

- **Five of the six cells in the operator sweep were already green** at
  `b5668540` and had simply never been observed. The BROKEN ledger was
  overstating by five, and every plan built on §4c's "16 `codegen: Unsupported`,
  a third of the ledger" was reasoning from a number nothing had checked.
- **A cell had moved forward and nobody knew** (`const_generic_fn_call`).
- **A cell had reached a pipeline stage the matrix cannot spell** — a
  monomorphisation refusal, which `Capability`'s five outcome forms have no verb
  for. An outcome with no form is a claim the matrix silently cannot make.
- **A documented bug had been fixed** (`Money<ZZZ>` is refused now) under a
  diagnostic that explains a tag-slot refusal in terms of numbers.

None of that was inferable from reasoning. Three separate agents independently
argued their changes were inert, and each was right about its own change; the
ledger was wrong anyway, because it recorded observations nobody had made.

The generalisation, and it is the one to keep: **an unaffordable gate does not
merely delay verification — it silently converts measurements into assumptions,
and the ledger keeps reporting them in the same font.** A number in this file
carries a date for exactly that reason.
