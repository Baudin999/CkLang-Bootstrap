//! The capability matrix's **three ratchets** — `CELL_COUNT`,
//! `BROKEN_CELL_COUNT`, `UNMARKED_CELL_COUNT` — and the dated provenance of
//! every move each has made.
//!
//! Split from the harness (`super`) on 2026-08-18, on the
//! `tests/architecture/{main,caps}.rs` precedent and for the same reason: the
//! harness is code and the ratchets are DATA, and only one of the two grows on
//! every commit. `capability.rs` had reached exactly `MAX_FILE_LOC` (862), and
//! the fix workflow requires a provenance paragraph here on every cell that
//! flips — so the next fix of any kind was a guaranteed R3 violation, and one
//! answered by trimming history would have bought two lines. The cap did not
//! move; the file did.
//!
//! `scripts/test-capability.sh` reads the three numbers straight out of THIS
//! file (`LEDGER_SRC`), by the same `sed` on `^const <NAME>: usize = <N>;`. The
//! shell gate and this test binary must never carry two spellings of one
//! ratchet, which is why the script reads rather than copies.
//!
//! Every constant is `pub(crate)`: the assertions live in `super`, the numbers
//! and their history live here.

/// The exact number of cells in `tests/capability/`. Every fixture exercises
/// one cell, so this is the matrix's size, asserted for **equality** — the same
/// shape as the conformance harness's untrapped-diagnostic ratchet.
///
/// A floor would have been a ceiling. `>=` guards only against the directory
/// being emptied; it lets the matrix sit at ten cells forever while the set of
/// (law, position) pairs it is supposed to cover keeps growing, which is the
/// "threshold that never ratchets" failure the project's allow-list policy
/// exists to prevent. Equality makes every change to the tree a conscious edit:
///
/// - **adding cells** fails until this number is raised in the same commit —
///   the intended direction, and the reason a slice that touches lowering
///   should land its cells alongside the change that moved them;
/// - **deleting cells** fails too. A cell is only legitimately removed when the
///   law it pins stops existing; that is a deliberate act, not a side effect.
// Newtype-constructor typing, 2026-08-18: +1 cell
// (`tag_newtype_ctor_result_is_under_determined`).
//
// List-literal bound, 2026-08-18: 437 -> 439. `Grammar.ckx`'s `max 128` on
// `list_lit` was declared and enforced nowhere — a 200-element literal checked
// clean — so the two cells that make it real land with the enforcement:
// `list_literal_at_the_declared_maximum` (128 elements, runs) and
// `list_literal_past_the_declared_maximum_refuses` (129, E0148). Both marked,
// neither BROKEN, so the other two ratchets do not move.
// The Equals auto-derive, 2026-08-18: 440 -> 442. The derive's two
// discriminating cells land with the body that makes them pass —
// `auto_derived_equals_discriminates_on_a_field` (fields differ -> 7, so a body
// that answered `true` blindly cannot pass) and
// `auto_derived_equals_not_equals_is_derived_too` (the `!=` glyph, so the
// derived impl owes `not_equals` as well as `equals`). The fixed cell itself is
// a RENAME (`auto_derived_equals_on_a_record_does_not_lower` ->
// `auto_derived_equals_on_a_record`), which holds this count.
//
// The coercion turbofish on a container, 2026-08-18: 442 -> 447. The written
// coercion `x::String` performed nothing on a non-scalar receiver and said
// nothing about it, so §1a's strict `fn` boundary had no escape at all and
// every `String` wider than its literal died at E0702 / E0722. Three cells land
// with the clause that fixes it — `string_coercion_turbofish_widens_a_local`
// (the accepting side), `string_coercion_turbofish_refuses_a_narrowing` (the
// §1.4 fit gate, the same clause refusing), and
// `list_coercion_turbofish_widens_a_local` (the parity that makes "no second
// path for a specific type" checkable) — and two more pin what the same probe
// found and deliberately did NOT fix:
// `coercion_turbofish_with_type_arguments_needs_parentheses` (the parse gap)
// and `a_let_slot_narrows_a_computed_bound_unchecked` (the owner fork).
//
// The `String` surface probe, 2026-08-18: 447 -> 454. Seven cells recording
// what a systematic sweep of the type found and this commit did not change —
// one positive (`a_string_payload_crosses_the_actor_boundary`, with a measured
// control), four gaps (`a_module_const_string_does_not_fold`,
// `string_size_of_is_composed_but_never_implemented`,
// `string_ord_is_composed_but_never_implemented`,
// `collection_len_on_a_string_does_not_lower`) and two BY DESIGN refusals whose
// diagnostics send the reader the wrong way
// (`a_show_impl_returning_a_bare_string_literal_refuses`,
// `an_actor_state_slot_does_not_coerce_a_string`).
//
// The console, 2026-08-18: 454 -> 460 (merged; the branch measured 440 -> 446
// against the pre-`String` trunk). `Stdio` + `effect Console` land as the
// standard library's console (`tests/corpus/stdlib/Stdio.ck`), and six cells
// land with them. Five are WORKS and pin the unit's own laws — allocation-free
// integer rendering, the `-1` end-of-input sentinel that exists because
// `String` cannot be empty, one chunk splitting into two lines, an over-long
// line keeping its tail, and the effect answering through a caller's region
// because an operation may not return a length. The sixth is BROKEN and was
// found by building them: `a_floor_load_in_a_test_fn_body_does_not_lower`. It
// blocked nothing — the console routes around it through `Stdio::last_len`,
// which is the better surface regardless.
// The `let` slot's fit gate, 2026-08-18: 454 -> 455. ONE cell lands with the
// gate that closes the unchecked-narrowing hole:
// `a_bounded_list_write_through_an_impl_head`, which proves the capability the
// gate constrained is still reachable. `List` has no `set`, so `let joined:
// List<Int, 4> = xs.take(i) ++ [v] ++ xs.drop(i + 1)` was the only spelling of a
// bounded-list WRITE; it is now E0715, and the write that replaces it names the
// bound in an IMPL HEAD — where `Prelude.ck`'s own `impl Concat<List<Int, sa>,
// List<Int, sb>, List<Int, sa + sb>>` already names one — and re-presents the
// descriptor through the newtype constructor, the `List` twin of `Types.ck`'s
// `String((| wide.value.position, wide.value.len |))` round-trip. That cell
// RUNS; the spelling it replaces never did. The two cells the gate MOVED are
// renames and hold this count:
// `list_concat_bound_narrows_through_a_let_slot` ->
// `list_concat_bound_does_not_narrow_through_a_let_slot`, and
// `a_let_slot_narrows_a_computed_bound_unchecked` ->
// `a_let_slot_refuses_a_narrowing_it_cannot_prove`.
// The coercion turbofish's FOLLOW rule, 2026-08-18: 454 -> 457. The gap cell
// `coercion_turbofish_with_type_arguments_needs_parentheses` is fixed and
// renamed to `coercion_turbofish_with_type_arguments_on_an_identifier` (a
// rename, so it holds the count), and THREE cells land with the rule that fixed
// it — one per direction the rule can be got wrong.
// `two_comparisons_in_an_argument_list_stay_comparisons` is the measured
// counter-example the rule exists for (`two(a < b, c > d)`, seven tokens all
// inside the scan's allow-list): a relaxation that admitted a terminal
// bare-angle list on sight miscompiles it. `coercion_turbofish_ends_an_expression_bodied_fn`
// pins the two FOLLOW members that are not punctuation — the next declaration
// keyword and end-of-file — on one page, so neither half can be narrowed
// unobserved. `coercion_turbofish_under_a_method_call_needs_parentheses` pins
// the set's OTHER side: `.` is deliberately outside it, so the coercion the
// reader means to call into keeps its parenthesised receiver, and the day that
// ruling changes the cell says so.
//
// MERGED, 2026-08-18. Three branches off one trunk (454), landing together and
// composing rather than colliding: console +6, the `let` gate +1 (one added,
// two renamed), the coercion tail +3 (three added, one renamed). 464.
//
// The effect mock, 2026-08-18: 464 -> 465. `an_effect_mock_cannot_mirror_an_overload`
// is the one cell added while landing E0510, and it was walked into rather than
// designed: `Panic` is the only stdlib effect that overloads an operation name,
// so writing its mandatory mock is what found that a `test { }` block's members
// share one flat scope and reject the second `raise` with E0305. The effect body
// admits the overload; its mirror cannot. Pinned where the gap is, not papered
// over in `Panic.ck`, which carries the arity-2 mirror and says why.
// The character surface, 2026-08-19: 465 -> 467. Two cells added, neither
// designed and both walked into while landing `String::from_chars`. Writing the
// one cell on record as blocking `ckc.ck` meant crossing a union return and a
// union match, and each crossing was wrong in a way nothing pinned:
// `a_union_return_from_a_bare_tail_carries_no_tag` and
// `a_bare_capitalized_match_arm_is_a_catch_all_binder`. The fix steered around
// both, which is why `string_char_surface` describes them in its point 4.
// Describing a defect is not pinning it; these two pin it.
// The string surface, swept, 2026-08-20: 467 -> 475. Eight cells, and not one
// of them is a new feature: this is the character and byte surface MEASURED,
// after `String::from_chars` landed and the audit that followed found how
// little of it any gate actually ran. Five are green and cost the BROKEN
// ratchet nothing — `char_ord_and_equals_operators` (four of the six glyphs
// were run by nothing), `char_int_round_trip` (`c::Int` was reached only from
// inside `Show<Char>`), `char_show_is_utf8_at_every_width` (the 4-byte branch
// was run by nothing), `string_from_chars_at_the_declared_maximum` (the
// list bound at `len == size` and the 4-byte encoder branch, neither of which
// `string_char_surface` reaches at three characters of at most three bytes —
// the REGION size it also set out to pin turned out to be unobservable at any
// runtime position, and the cell records that rather than claim it), and
// `string_equals_and_not_equals_over_computed_values` (every other string
// equality in the repo has a literal on one side, and `!=` had no run at all).
// Three are BROKEN and are counted below.
//
// A green cell is the cheap half of this matrix and this sweep leans on that:
// it moves no ratchet, it cannot be argued with, and it is the only thing that
// turns "we think that works" into a line the gate re-reads on every run.
// String ordering, 2026-08-20: 475 -> 478. `impl Ord<String<n>>` landed and
// its cell was the whole measurement, which was not enough: `"ab" < "ac"` is
// equal-length and differs in the last byte, so an implementation that never
// read a length passes it, and three of `Ord`'s four glyphs were run by
// nothing. Three cells land with the impl —
// `string_ord_orders_a_prefix_before_its_extension` (the `la - lb` fallthrough,
// both directions), `string_ord_weighs_a_byte_before_a_length` (`"b" > "ab"`,
// so the length never gets a vote once a byte differs), and
// `string_ord_is_reflexive_on_its_weak_glyphs` (`<=` `>=` true and `<` `>`
// false on equal operands, which is the only verdict the strict/weak split can
// disagree about). All three are WORKS, so the BROKEN ratchet moves only for
// the cell the impl actually fixed.
//
// `lseek`, 2026-09-28: 478 -> 479. The floor gains its first leaf that can
// answer a file's size; `lseek_to_the_end_answers_the_file_size` writes 42
// bytes, reopens, and reads nothing back, so its 42 can only be the kernel's
// end offset. WORKS, so BROKEN holds.
//
// `byte` list literals, 2026-09-29: 479 -> 482. A list literal bound into a
// `let xs: List<byte, N>` slot was laid out at its elements' self-typed `Int`
// stride while every other reader of the binding used `byte`'s. Read in place
// it died at `codegen: Backend`; returned from a `fn` it answered 0, a silent
// wrong answer. The literal's elements now ride the one `coerce` entry into
// the slot's element type. Three cells land with the fix, all WORKS:
// `a_byte_list_literal_reads_back_its_element`,
// `a_byte_list_returned_from_a_fn_reads_at_its_own_stride` and
// `a_mut_byte_list_element_store_leaves_its_neighbours`. BROKEN holds.
//
// Bound-free parameters, 2026-09-29: 482 -> 487. `docs/05-control.md`
// rulings 2 and 3 land: a `List<byte>` parameter accepts every bound, and a
// fn that reads `.size` off one is stamped per argument type. Five cells land
// with the fix, all WORKS: `a_bound_free_param_reads_its_callers_bound` (8 +
// 32 from two stamps), `a_bound_free_param_that_reads_no_bound_takes_every_bound`
// (one copy), `a_bound_template_passes_its_parameter_on` (a template by
// passing, not reading), and the two limits a `let` keeps,
// `a_bound_free_let_cannot_supply_a_bound` and
// `a_bound_free_let_has_no_size_to_read`.
//
// `DataSize`, 2026-09-29: 487 -> 490 (owner request). `Types.ck` gains a byte
// count whose literal is binary-prefixed, `64KiB` through `1TiB`, and
// `LiteralDSL.ck` gains the `IEC` bareword its prefix letter is captured by.
// Three cells land with it, all WORKS:
// `datasize_literal_folds_each_binary_prefix`,
// `datasize_adds_and_orders_by_its_byte_count`, and the refusal
// `datasize_decimal_suffix_does_not_lex`. BROKEN holds.
//
// Coercion rulings, 2026-09-29: 490 -> 499. Owner rulings: a value known at
// compile time that does not fit its target is refused (E0764); a list value
// whose element type differs from its slot's is refused unless it is a literal
// (E0765); `[1, 2, 3, 4]::List<byte, 4>` is accepted exactly as the `let` slot
// accepts it. Nine cells land with the fix, all WORKS or WORKS-AS-REFUSAL:
// `let_slot_refuses_a_known_value_that_does_not_fit`,
// `coercion_turbofish_refuses_a_known_value_that_does_not_fit`,
// `a_folded_const_sum_that_does_not_fit_refuses`,
// `a_list_literal_element_that_does_not_fit_refuses`,
// `a_list_value_of_another_element_type_does_not_coerce_into_a_let_slot`,
// `list_value_coercion_turbofish_refuses_another_element_type`,
// `a_list_literal_coerces_into_a_byte_list_on_the_turbofish` (was E0714 x4),
// `a_coerced_byte_list_literal_returned_from_a_fn_reads_at_its_own_stride`
// (was `runs: 0` before the lowering read the literal's own type), and
// `a_runtime_list_literal_element_narrows_like_a_scalar_slot`, which pins the
// ruling's boundary. No BROKEN cell pinned any of this, so BROKEN holds.
//
// The exact literal fold, 2026-09-29: 499 -> 503. The bounded evaluator
// wrapped `iadd`/`isub`/`imul`, so `8388608TiB` folded to -2^63 and
// `$92233720368547759.00` to a negative balance, both silently. Each integer
// arithmetic leaf now computes exactly and must fit the scalar its call-site
// turbofish names; a literal whose fold does not is E0758. Four cells land
// with it, all WORKS: the two refusals
// `datasize_literal_past_the_fold_type_refuses` and
// `money_literal_past_the_minor_unit_word_refuses`, and the two guards that
// the check refuses nothing it should hold,
// `datasize_literal_at_the_fold_type_edge` and
// `date_literal_before_the_epoch_folds_negative`. BROKEN holds.
//
// Bounds read off parameters, 2026-09-29: 503 -> 512. `docs/05-control.md`,
// "A type may name an earlier parameter" and "A bound may be an argument": a
// signature type may read `p.size` off an earlier parameter or name an earlier
// `Size` parameter, and a fn that does is stamped per call. Nine cells land
// with the fix, all WORKS: `a_size_parameter_bounds_a_later_parameter` (was
// E0742), `a_size_parameter_bounds_the_return_type`,
// `an_earlier_parameters_size_bounds_a_later_parameter` (was E0020),
// `a_size_template_passes_its_parameter_on`,
// `a_bound_template_passes_its_own_bound_to_a_projection`, and four refusals:
// `a_bound_other_than_an_earlier_parameters_size_refuses` (E0702),
// `a_run_time_size_argument_refuses` (E0767),
// `a_size_parameter_the_signature_bounds_nothing_by_refuses` (E0767) and
// `a_type_naming_a_later_parameter_refuses` (E0766). The BROKEN cell
// `const_generic_fn_call` pins the old binder spelling, which this does not
// extend, so BROKEN holds.
pub(crate) const CELL_COUNT: usize = 512;

/// How many cells are marked `// STATUS: BROKEN` — valid, intended CkLang the
/// compiler does not deliver. **This number may only go DOWN by a fix.**
///
/// Brokenness is NOT derivable from the declared outcome, which is why it is
/// authored rather than computed: a cell can stop at `typecheck:` and be
/// perfectly correct (`named_tuple_is_sealed_from_traits` — the seal IS the
/// law), or reach `runs:` and be broken (`effect_row_is_not_checked_yet` — the
/// row is accepted and ignored). Only the author knows which.
///
/// Asserted for **equality**, the same shape as [`CELL_COUNT`] and for the same
/// reason — a `<=` cap would be a ceiling wearing a floor's name, letting the
/// broken set sit at its current size forever:
///
/// - **The count DROPS** — a fix landed. The gate fails so the constant is
///   lowered in the same commit as the fix. That is the ratchet tightening, and
///   it is the whole point: an untightened threshold is debt.
/// - **The count RISES** — a newly discovered bug got pinned. That is *good*
///   work and must stay possible, but it is a deliberate act: raise the number
///   and say in the commit message which bug you recorded. What this forbids is
///   brokenness accumulating silently.
///
/// **This is not the count of bugs in CkLang.** It is the count of *marked*
/// cells. Cells predating the STATUS convention (2026-08-12) carry no marker and
/// are invisible here regardless of whether they are broken; see
/// `unmarked_cells` below for that migration's own ratchet.
// stack(2c), 2026-08-14: 44 -> 43. `composes_error_does_not_deliver_stacktrace`
// flipped BROKEN -> WORKS — ruling #46 (3) deleted the `stacktrace` field, so
// refusing the projection is the law and not a defect.
// T4 residue, 2026-08-15: 43 -> 42. `module_const_reference` flipped BROKEN ->
// WORKS — the signature pass lifts every `const`'s declared ascription, so the
// body walker types a const ref by its declaration instead of `Unknown` and an
// operator on one selects the same impl an operator on a literal does.
// INPUT vertical, 2026-08-15: 42 -> 43. `fn_main_declares_a_parameter` records a
// newly pinned bug — `ckc check` calls an arity-one `fn main` clean and codegen
// then dies on the parameter's use, so the two stages disagree about an arity the
// entry ABI (`crt/ck_start.s`) settles: `ck_entry()` is called with no arguments.
// Records vertical, 2026-08-16: 45 -> 46. `record_nested_field_path_store_does_not_lower`
// pins that the bootstrap's `with mut` lowering stops at depth-one field paths —
// `q.Home.Street with mut …` refuses while its flat twin lowers and runs; the
// selfhost Gen lowers the same shape at the coherence table's composed offsets,
// so the flip belongs to the D1 lane (ck_lower mut_lower).
// Lists vertical, 2026-08-16: 46 -> 48. Two newly pinned bootstrap bugs, both
// sides of the same envelope: `list_index_into_an_empty_literal` — the
// `ListLayout` carrier has no plan for a `[]` literal under an index, though
// `[]` alone binds and runs (ck_lower list_lower lane); and
// `list_index_below_zero` — E0756 is exact above the bound and lax below it,
// so `xs[0 - 1]` reads one word before the reservation and runs (Law 4's
// both-directions clause). The selfhost answers the closed law in both cells.
// Record list elements, 2026-08-17: 48 -> 50. Two newly pinned bugs, both
// UNCOVERED by closing `record_as_list_element` rather than caused by it — its
// refusal was the lid on both. `record_literal_field_order_is_lost_crossing_a_fn`
// — a record literal is laid out in the order its fields are WRITTEN, not the
// order they are DECLARED, so a callee reading the shared ABI row gets the wrong
// field back and the program runs (ck_lower record_lower lane; the list element
// now writes by name into its declared row, which is the same fix one tier over).
// `a_list_literal_in_a_test_fn_body_fails_the_suite` — any arena-allocating
// construct in a `test fn` body fails the test, with no read of it and a
// trivially-true predicate, while the identical literal on the `run` entry is
// correct; it had never been executed because `corpus_test_run/lists` stopped at
// `ListLayout` in a sibling body, and `corpus_run` gates that app on `exit: 0`,
// which the driver returns even when the tests it ran failed.
// Size binders, 2026-08-17: 50 -> 51, and it is a MARKING, not a regression.
// `const_generic_fn_call` was already broken and already unmarked; this slice
// rewrote it because its declared outcome changed (E0706 -> E0760) and marked it
// on the way past, which is exactly the migration `UNMARKED_CELL_COUNT` exists
// to drive — 148 -> 147 in the same commit. The outcome moved because the
// diagnostic that used to stop it was the WRONG one: `n: Size` is a value
// binder, and E0706 is a type-parameter diagnostic it drew only because
// `FnDecl::generic_params()` discarded the `: Size` ascription and the signature
// pass allocated every binder a `TypeVarId`. The remaining gap is the real one —
// nothing monomorphises `n` to the caller's literal, so `fn main`'s footprint is
// not provable (E0760).
// `or`-union tagged frame (UN1), 2026-08-17: 50 -> 52. Two newly pinned bugs,
// both the REMAINDER of closing `match` over a union return — the construct
// itself now lowers and runs (`union_return_match_*`), and what is left is
// named rather than guessed. `union_arm_of_a_whole_data_union_refuses` — an arm
// whose value is typed at a whole all-bare `data` union has no single member tag
// to store, so it refuses (`UnionValue`); the fix is one `data` union = one
// union member, which needs the variant→parent fact threaded into `ck_lower`.
// `union_return_of_a_bare_member_tail_refuses` — a fn declared `-> T or E`
// whose body is unconditionally one member: the pass never sees the DECLARED
// return, so the tail is not lifted and codegen refuses; the fix is to thread
// the return `Ty` into `lower_body_full`. Both are honest refusals of a shape
// that, before this slice, compiled only because no caller could consume it.
// Collection surface, 2026-08-17: 50 -> 51. `list_size_of_is_composed_but_never_implemented`
// records one newly pinned bug with three faces. `Types.ck` gives `List` a
// `composes Collection<T, size>` clause and `Collection` composes `Sized<T, size>`,
// so `size_of` is DECLARED on every list — and it is E0728 at every call site,
// because (1) an impl head's free const is not in scope in the method body that
// would return it (`impl Collection<List<Int, n>, n> { fn size_of(..) = n }` is
// E0301), (2) the parameter-as-field reading `Bounded.ck` documents is not live
// (`c.size` is E0718), and (3) a `composes` clause with no matching impl is
// accepted in silence, so nothing ever asked. `len` — the runtime half of the
// same pair — runs; the compile-time half never has.
// Newtype-constructor typing, 2026-08-18: 54 -> 49, and `CELL_COUNT` 437 -> 438.
// SIX cells flipped to WORKS, ONE new cell pinned BROKEN. Only one of the six
// was earned by this commit's code change: `newtype_ctor_call_as_an_operator_operand`.
// `ck_types::field_access::newtype_rep_ty` answered only the NAMED-TUPLE rep
// shape, so a scalar-rep `newtype` (`DateSpan = i64`) had no constructor type,
// its `N(r)` call synthesized `Unknown`, the coherence probe (which needs a
// `Ty::Nominal` operand to project its key from) dropped the operand pair, and
// lowering emitted the `Unsupported` codegen refused. Both rep shapes now come
// out of that one function — the same one the `v.value` accessor already read.
// The other five — `money_{add,equals,show}_operator_does_not_lower`,
// `money_value_projection_does_not_lower`,
// `tag_newtype_operator_across_a_module_boundary` — were ALREADY green at
// `b5668540` and had simply never been re-run: `--test capability` is the only
// harness that executes them and it had not run since the slices that fixed
// them merged (plan.md §1, §6). Flipping them is reconciliation, not a fix, and
// the distinction is written here rather than left for the next reader to infer.
// The new cell is `tag_newtype_ctor_result_is_under_determined`: a constructor
// on a newtype with an UNFILLED generic parameter still has no RESULT type, so
// its value crosses a declared boundary unchecked and the Cranelift verifier is
// what catches it. That is the deliberate residue of the same change, named
// rather than guessed.
//
// Literal scan window, 2026-08-18: 54 -> 52. A literal's scan window ended at an
// ordinary token boundary, so the two spellings whose own pattern names a
// non-body character could never be scanned as one lexeme: `Money<USD>`'s
// grouping `,` and `Money<EUR>`'s decimal `,`. The window is now widened by the
// CLAIM'S OWN pattern characters and the pattern walks the widened tail
// longest-first, so it — not a byte class — decides where the lexeme ends.
// `money_usd_grouped_literal` and `money_eur_literal` run. `geo_literal_*` moved
// with them (its pattern names `' '`) but is still BROKEN one stage later, so it
// pays no ratchet: it now lexes and typechecks, and parks in the fold, whose
// named-tuple construction the bounded evaluator has no form for.
//
// Closed currency tag, 2026-08-18: 47 -> 46. `money_unknown_currency_tag_is_accepted`
// was BROKEN because `Money<ZZZ>` was ACCEPTED, and it is not any more, so the
// cell retired itself and was renamed to what it now pins:
// `money_unknown_currency_tag_refuses` (a rename, so `CELL_COUNT` holds at 440).
// The refusal itself was earned by `2237a6a4` (the size-binder slice) and had
// simply never been re-run — `--test capability` is the only harness that
// executes these cells; the same gap that stranded the six newtype cells above.
// What this commit earned is the second half, and the half that makes the cell
// WORKS rather than merely green: the refusal arrived as **E0742**, whose text
// says the slot "takes a number the compiler has", and `Money<currency: Currency>`
// takes no number at all — `USD` is legal there and is no more a number than
// `ZZZ` is. One code explaining two disjoint admissible sets is a diagnostic
// carrying two facts (Law 2), so the tag slot renames: E0742 keeps the numeric
// slot, **E0757** is the closed-`data`-tag slot and enumerates the tag's
// variants. `ck_types::param_args::closed_tag_slot` picks between them off the
// DECLARED ascription, never off the argument or the position.
//
// Also reconciled here, both moved by `2237a6a4` and neither by this tree's
// compiler slices (verified by rebuilding `ckc` at every commit from `b5668540`
// forward): `const_generic_fn_call` typecheck: E0760 -> codegen: Unsupported —
// its E0760 was read off `ckc check`, where the footprint door lives
// (`load.rs:403`), not off the `ckc run` path the matrix observes; and
// `impl_method_signature_size_param` codegen: Unsupported ->
// monomorphize: NoInstantiation, the first cell of the new sixth outcome form.
// Neither is marked, so neither pays a ratchet — `impl_method_signature_size_param`
// is a genuine BROKEN that the marker migration has not reached yet, and marking
// it here would have masked the decrement above.
// FS5 arena on the test entry, 2026-08-18: 46 -> 45.
// `a_list_literal_in_a_test_fn_body_fails_the_suite` is fixed and renamed to
// `a_list_literal_in_a_test_fn_body_runs` (a rename, so `CELL_COUNT` holds at
// 440). The test entry lowered `Arena::alloc` and not `Arena::install`, and
// passed `None` for the entry's install fn on the reasoning that the test path
// "retargets allocations in the codegen tier rather than through an entry
// prologue" — true of WHERE an allocation goes, and not of whether the arena
// exists. Every allocating `test fn` therefore bumped against a zero header
// (`0 + n > 0`) and raised `OutOfMemory::Exhausted`. Both halves of the FS5 pair
// now reach the test object and the prologue runs, the same one a `fn main`
// program gets. The fix is in the entry emit, not the list tier: the list tier
// emitted the same `Alloc` on both paths throughout, which is what the cell said.
// LC10 boundary emit order, 2026-08-18: 45 -> 44.
// `a_loop_bound_raise_in_the_entry_tail_is_swallowed` is fixed and renamed to
// `a_loop_bound_raise_in_the_entry_tail_is_reported` (a rename, so `CELL_COUNT`
// holds at 440). `ck_codegen::cfg::emit_return` emitted the LC10 boundary tag
// load at the TOP of the function, ahead of the `match mode` that emits the
// tail — "before the return" read as "before the return is emitted", and the
// tail is part of that emission. For `Return(Some(call overrun))` the order was
// `load tag` (0) -> `brif` -> `call overrun` (stores tag = 1) -> `return dummy`:
// the check ran before the call it existed to observe, and the propagation
// dummy became the exit code. The `let` twin escaped because its call is a
// Floor STATEMENT emitted ahead of the terminator; a `Panic::raise` tail
// escaped because `raise_lower::lower_tail` emits its own in-block check for a
// call in the may-raise fn set, which is seeded only from `Panic::raise` op
// references — a `while<N>` bound raise seeds nothing. The check now sits at
// each `ReturnMode`'s own return site, after the tail, so the boundary is a
// boundary for every raise kind rather than only the ones the pass already
// checked in-block. The may-raise seed is deliberately NOT widened: doing so
// would re-mask the mis-ordered emit exactly as `Panic::raise` did.
// Effect-row marker migration, 2026-08-18: 44 -> 45, and `UNMARKED_CELL_COUNT`
// 146 -> 145. `effect_row_is_not_checked_yet` was NOT newly broken and no bug was
// found: the cell had declared `runs: 0` and said "still BROKEN" in its own prose
// since T17, while carrying no `// STATUS:` line. So it sat in the unmarked set,
// which is exactly the undercount this ratchet's sibling warns about — a cell
// invisible to `grep -l '^// STATUS: BROKEN'` is invisible to the fix queue. The
// two ratchets moved in opposite directions because a cell leaves the unmarked
// set precisely by entering the marked one.
//
// THE ROW LAW, 2026-08-18: 45 -> 44. Marking it is what put it in the fix queue,
// and it came straight back out. A written `effect` row is now reconciled against
// what the body incurs — **E0413** under-declaring, **E0509** over-declaring
// (`ck_effects::rows`, fed by `ck_resolve::effect_rows` off `module_fns` and by
// the driver's `frame_facts`, the sibling of `interface_ops`). The cell is
// renamed to `effect_row_is_checked_in_both_directions` (a rename, so
// `CELL_COUNT` holds at 440) and declares `typecheck: E0413, E0509, E0509` — the
// three violations its page carries. `UNMARKED_CELL_COUNT` does not move: the
// cell keeps its marker, which now reads WORKS.
// THE HEAD-SHAPE TAIL, 2026-08-18: 44 -> 43. `ck_types::lift::lift_type_expr`'s
// two-segment `Mod::Type` branch returned `Ty::nominal(id, [])` straight off the
// nominal-roster hit, skipping the `data_or_nominal` tail every bare head takes
// through `lift_scope_head` -> `nominal_ty_of`. Same `TypeId`, two shapes: a
// `data` head lifted to its variant union spelled `Shade` and to the opaque
// nominal spelled `Hue::Shade`, so `assignable(Shade::Dim, ..)` took case 2 (tag
// membership, holds) inside the declaring module and case 1 (TypeId equality,
// `Shade::Dim != Shade`) outside it. The branch now ends in `data_or_nominal`.
// The cell is renamed to `data_variant_lifts_to_its_union_across_a_module` (a
// rename, so `CELL_COUNT` holds at 440) and declares `runs: 42`. It carried an
// OWNER CALL — "is a variant module-private in element position?" — which the
// fix answers: it is not, in any position.
// THE DERIVE HAD NO BODY, 2026-08-18: 43 -> 42. `record … composes Equals` was
// real to the front end and absent from the back half: coherence phase 2
// (`ck_types::coherence::register_derives`) allocated an `ImplId` carrying a span
// and NO methods, which is enough for `T is Equals` to probe Yes — so `p == q`
// resolved, typed `Bool`, and `ckc check` reported the program CLEAN — and then
// codegen found no `FnId` behind it and fell through every arm of
// `emit_call_value` to `unsupported Floor IR form`. The row existed; the body
// never had, and the comment above phase 2 said so ("the derived body is
// deferred with the instantiation set").
//
// `ck_load::derive` now writes that body, source-to-source, on the §2a actor
// desugar's precedent (`plan_traits.md` §3: "there is no compiler-level `==`",
// so a derive owes a real hand-writable impl, never a codegen arm). The pass is
// project-global — derivability is: a field's `Equals` may live in another
// module — and it CONSUMES the sugar, cutting `Equals` out of the `composes`
// clause so the page carries the impl instead of a clause anything downstream
// has to interpret. `ck_types` was not touched: with the clause gone, phase 2
// never sees the record, and the generated impl registers through phase 1 like
// any hand-written one.
//
// It derives only where the equality it is about to write genuinely resolves —
// a field type reaching a REAL `impl Equals<…>`, or another derived record. That
// is stricter than **E0711**, deliberately: a `data … composes Equals` holds a
// coherence row that no `==` can reach (its values type as the VARIANTS — the
// still-OPEN `data_sum_composes_equals_has_no_equals_method`), so E0711 passes a
// record like the stdlib's `LogLine { level: LogLevel, … }` that a generated
// body would fail on, and `LogLine` is in every app's closure. Records that miss
// the bar — `snake`'s `Player { body: List<Pos, 256>, … }` — keep their clause,
// their bodyless row, and today's behaviour byte for byte; what blocks them is
// `Equals` over a `List` and over a `data`, not the derive.
//
// The cell is renamed to `auto_derived_equals_on_a_record` (the old name stated
// the bug) and declares `runs: 42`. Two cells land with it, so `CELL_COUNT`
// moves 440 -> 442: `auto_derived_equals_discriminates_on_a_field` (the same
// program with `y` differing — 7, so the body reads every field) and
// `auto_derived_equals_not_equals_is_derived_too` (the `!=` glyph, so the derive
// owes both of the trait's methods). Neither is BROKEN, so this ratchet moves
// only for the cell that was fixed.
// The coercion turbofish on a container, 2026-08-18: 42 -> 43, and the
// direction is worth reading rather than counting.
// `list_concat_bound_does_not_narrow_through_the_turbofish` came OFF the list
// (-1): it pinned "the pin is simply not consulted", and it is consulted now.
// Two newly-probed defects went ON (+2), neither of them a regression:
// `coercion_turbofish_with_type_arguments_needs_parentheses`, where
// `x::String<128>` dies in the PARSER at E0146 because a path segment cannot
// carry generic arguments; and `a_let_slot_narrows_a_computed_bound_unchecked`,
// where the `let` slot's fit gate reads only a LITERAL measure and so lets a
// non-literal initializer assert any bound it likes. The second is an owner
// fork, not an unfixed bug: gating it deletes the only spelling of a bounded
// list write the language has.
//
// The `String` surface probe, 2026-08-18: 43 -> 47. Four newly pinned gaps,
// none of them regressions and none of them fixed here: a `String`-typed module
// `const` cannot be READ (`lower: ConstUnfoldable` in all four measured
// corners, so it is the const folder and not the coercion); `Sized::size_of`
// and `Ord` are both in `String`'s `composes` clause with no impl answering
// either; and `Collection::len` on a `String` type-checks against an impl for a
// trait `String` does not compose, then fails to lower. The last three are one
// defect wearing three faces — a `composes` clause is read back in NEITHER
// direction.
//
// The console, 2026-08-18: 47 -> 48 (merged; the branch measured 43 -> 44
// against the pre-`String` trunk). Building `Stdio` found that
// `Floor::load::<Int>` written directly in a `test fn` body reaches codegen
// unresolved while the `Floor::store` one line above it lowers, and while the
// SAME load reached through a cross-module `fn` (`Alloc::read`) lowers on BOTH
// entries — so the defect is which bodies the test entry stamps, not the leaf.
// Pinned by `a_floor_load_in_a_test_fn_body_does_not_lower`. It blocks nothing:
// the console reads its control block through `Stdio::last_len`, a cross-module
// call that was the better surface anyway. This is the raise the gate's own
// message sanctions ("pinning a newly found bug is good work").
// THE `let` SLOT'S FIT GATE, 2026-08-18: 47 -> 45, and it closes the owner fork
// two entries above. `check_block::coerce_into_slot` fit-gated a `let x: T = e`
// only when the initializer had a LITERAL measure and bailed otherwise, so a
// non-literal initializer took the annotation verbatim and the compiler ended up
// asserting a bound it never computed — Law 1 read backwards, since the bound is
// the capacity every later stage reserves from and `len ≤ size` is the invariant
// `Types.ck` states on the declaration line. The early return is gone: an
// unmeasurable value now measures its own DECLARED bound
// (`ck_types::coerce::declared_measure`), the largest content it could carry,
// which is conservative in the only direction that is safe. That is the SAME
// reader `coerce_container_into` hands the turbofish surface — `docs/values.md`
// rule 3 says the two surfaces are one operation, and they are now one function
// call apart with no second law between them.
//
// Both cells that flip were BROKEN for this one hole; both are RENAMES to what
// they now pin, so only the cell landing beside them moves `CELL_COUNT`.
//
// The fork it resolves was recorded as "gating it deletes the only spelling of a
// bounded list write the language has". True of the SPELLING, not the
// capability: that spelling never ran (`unsupported Floor IR form`), and its
// replacement does — `a_bounded_list_write_through_an_impl_head`, `runs: 42`.
// The codegen wall itself is NOT re-pinned: `ckc build` names a different span
// depending on where the concat sits, so it is not one form, and a cell naming
// a mechanism nobody measured is worse than no cell (Law 3).
// The coercion turbofish's FOLLOW rule, 2026-08-18: 47 -> 46.
// `coercion_turbofish_with_type_arguments_needs_parentheses` flipped BROKEN ->
// WORKS and renamed to `coercion_turbofish_with_type_arguments_on_an_identifier`.
// It had declared the fix an unsettled GRAMMAR FORK, and it was: relaxing
// `parse_bare_angle_generic_args` to admit a TERMINAL list is the one-line
// change and it eats `two(a < b, c > d)`, a running program. What settles it is
// a FOLLOW test that is exact rather than a heuristic — a terminal `<…>` on a
// `::`-reached segment is a coercion target iff the token after the matching
// `>` cannot BEGIN an expression — because a real `>` is the binary comparison
// operator and so always takes a right operand. The two sets are disjoint by
// construction; the rule is DECLARED in `Grammar.ckx` (`coercion_tail`) and
// read from there. Nothing downstream moved: the parser declines the segment
// and leaves the tail to the postfix fold, so `a::String<128>` builds the exact
// `CoercionExpr` `(a)::String<128>` already built.
//
// MERGED, 2026-08-18. The same three branches, moving this ratchet in both
// directions at once: console +1 (a newly pinned `Floor::load` defect), the
// `let` gate -2 (two cells fixed by one change), the coercion tail -1. 45.
//
// The `String` module const, 2026-08-18: 45 -> 44.
// `a_module_const_string_does_not_fold` flipped BROKEN -> WORKS and renamed to
// `module_const_string_is_read`. The reasoning it had pinned was that the const
// FOLDER has no answer for a two-word value; the truth was narrower and
// duller — the folder's frame was a closed set of two literal token kinds
// (`IntLit`, `TrueKw`/`FalseKw`) and `StringLit` was simply not in it, so the
// value never reached the registry and every reference read absence as "not a
// compile-time value" and refused. The immediate it needed already existed:
// `ConstVal::Str` is what a `String` LITERAL in a body has always lowered to.
//
// So the change is one value form crossing one registry, and there is still
// exactly ONE module-const evaluator. `ck_resolve::const_values::read_literal`
// admits `StringLit` and decodes it through `ck_hir::decode_str_literal` — the
// same escape table the lexer, the checker's measure and `ck_lower`'s
// `read_str` already share, so the bytes the registry carries are the bytes
// codegen emits. `ConstScalar` gains `Str(Box<str>)` (and loses `Copy`), the
// driver's `DeclaredShape::Str` admits it at ANY declared width, and
// `lower_const_ref`'s existing non-scalar arm carries it the rest of the way
// untouched.
//
// Width stayed the type stage's: `const tag: String<2> = "abcdef"` is E0702 at
// check time and never reaches the fold (measured), so a second width law in
// `admit` could only have turned that diagnostic into a silent
// `ConstUnfoldable`. What DID move beside the fix is `admit`'s catch-all: the
// mismatched pairs are now spelled out and the `_` is gone, so the next value
// form or declared shape is a compile error there rather than a reference that
// quietly stops folding.
//
// The cell's second finding is untouched and stays open: `tag::String` on a
// const reference is E0301, because resolution does not treat a module const as
// a value head. It was a separate defect wearing this one's clothes, and the
// rewritten cell says so.
//
// The entry ABI, 2026-08-18: 44 -> 43. `fn_main_declares_a_parameter` flipped
// BROKEN -> WORKS. The wrong reasoning was that a `fn main` parameter is a
// LOWERING problem, because that is the only stage that ever complained:
// `ckc check` reported the program clean and codegen then died with
// `unsupported Floor IR form` at the parameter's USE. It is an ARITY problem,
// and the arithmetic is one word — `crt/ck_start.s` calls `ck_entry()` with an
// empty argument list, so a declared frame of one parameter claims a word no
// caller in the image writes. That is Law 4 failing in the "declared > actual"
// direction, and it is knowable from the declaration alone.
//
// **E0763**, `ck_driver::compile::entry_abi`, anchored at the parameter's own
// name. It runs from `typecheck::run_type_cascade` — the ONE pass `ckc run` and
// `ckc check` share — because the defect this closes is precisely the two
// commands disagreeing, and a second call site is a second chance to disagree.
// Not gated on the entry asked: `ckc test` never calls an app's `fn main`, but
// that makes the parameter unreachable rather than supplied (one law, no test
// carve-out — `crate::door`'s reading of ruling #41).
//
// Nothing else moved. No lowering arm was added, no `Floor` IR form grew: the
// program stops before F1 now, so the arm that used to die never runs.
//
// The effect mock, 2026-08-18: 43 -> 42. `effect_declaration_without_a_test_block`
// flipped BROKEN -> WORKS-AS-REFUSAL. The wrong reasoning was mine and it was
// the cheap one: the grammar admits `effect_member{0,64}`, so I read the block
// as optional and very nearly re-marked the cell BY DESIGN. The grammar bounds
// what PARSES. It never claimed to bound what is well-formed, and the rule was
// already written down one accessor away — `ck_syntax::EffectDecl::test_block`
// says "every effect *must* declare one … enforcing the rule is a resolver-stage
// concern, not the parser's". The cell was pinning a promise the tree had made
// and no pass kept.
//
// **E0510**, `ck_resolve::effects`, anchored at the effect's own name. It runs
// inside `collect_project_effects` — the front-loaded, project-global walk that
// already owns E0501 — because effect-declaration completeness is the same kind
// of fact as effect-name uniqueness: a property of the declaration, knowable
// from the declaration alone, and one that must hold before any call site
// resolves. The effect still REGISTERS when the block is missing; refusing to
// would cascade unknown-op errors across every use of an effect whose only
// defect is at its own declaration.
//
// The check is on PRESENCE, by ruling: a mock's operations mirror the effect's
// (same names, same signatures, bodies free to be empty), but that shape is not
// machine-checked, so `test {}` empty satisfies E0510. A marker effect with no
// operations owes the block too — one law, no carve-out for the degenerate
// arity, and `EffectDecl::operations` already calls
// `effect Alloc<Ctx> { test { … } }` the canonical marker shape.
//
// What moved beside the check: the three stdlib effects that had no mock —
// `Panic`, `Assert`, `Verdict` — now carry one, mirroring their operations with
// empty bodies. `Panic` is the interesting one twice over: its two `raise`
// overloads coexist in one mock without tripping the test-block duplicate rule
// (E0305), and `-> Nothing` accepts an empty body, so the operation that looked
// unmockable was not. 31 more mirrored blocks landed across the fixture trees —
// 12 capability, 5 resolve, 12 types, 1 lex, 1 parser — because every `.cktest`
// runs the whole pipeline and reconciles diagnostics, `# expected: cst` ones
// included; there is no stage-scoped fixture here to be exempt.
//
// `tests/parser/effect/marker_with_generics` is the one deliberate holdout
// (owner, 2026-08-18): it keeps the bare `effect Alloc<Ctx> {}` it was written
// to pin, and now carries E0510 as a trapped expectation beside its CST. That
// is the better fixture — it says in one page that the marker shape parses
// clean and is refused after, which is exactly the split between what a grammar
// bounds and what a resolver does.
//
// …and back up, 42 -> 43, in the same commit and for the cell that fix
// uncovered. `an_effect_mock_cannot_mirror_an_overload` is BROKEN: an effect
// body is the one place CkLang allows an operation-name overload, and the mock
// that must mirror it cannot hold two members of one name. It does NOT block
// E0510 — presence is satisfied by a partial mirror — so by the demand-driven
// rule it stays a cell and the compiler is untouched. The fix is not small:
// `collect_test_block_items` keys members by interned NAME, and admitting an
// overload means keying by signature at a stage that has no types yet.
//
// Net for this commit: one BROKEN cell closed, one opened, 43 unchanged. The
// number standing still is the honest reading — a defect was retired and an
// equally real one was found underneath it, and the queue is the same length.
//
// The marker retrofit, 2026-08-19: 43 -> 74, and NOT ONE COMPILER CHANGE WENT
// WITH IT. `UNMARKED_CELL_COUNT` went 145 -> 0 in the same commit, and this
// number is what that decrement uncovered: the doc below has said since the
// convention landed that an unmarked cell is invisible to the fix queue and
// that this count therefore UNDERCOUNTS. It did, by 31. Every one of the 31 was
// already failing exactly as it fails now; the only thing that changed is that
// the queue can see them.
//
// Where they were hiding, and why they clustered: 25 of the 31 are cells that
// park before they run (12 `codegen:`, 12 `lower:`, 1 `monomorphize:`), and 20
// of those are the stdlib `List` surface — `map`, `filter`, `reduce`, `at`,
// `head`, `contains` and the rest, each valid intended CkLang with no lowering.
// A cell that never ran was never going to be marked WORKS, so the unmarked set
// was where the parked cells accumulated. The remaining 6 refuse at typecheck
// for a gap rather than a law: `()` has no parser production
// (`unit_literal_in_argument`), `sender` has no §2a replacement, a bodied actor
// `test { … }` has no desugar target, `String::from_chars` is absent from the
// stdlib, `..rest` cannot be handed back to its own parameter, and the
// desugar's receiver name `c` is not reserved at the surface.
//
// This is a raise the harness sanctions and the ratchet rule does not forbid:
// the rule is that the number may not go up to make a REGRESSION lawful. No
// code regressed here. Reading it as 31 new defects is the misreading; reading
// it as the first honest measurement of a queue that was always this long is
// the right one.
//
// The character surface, 2026-08-19: 74 -> 75. One fix, two pins, net +1, and
// the arithmetic is the honest part of this entry.
//
// FIXED, 74 -> 73: `string_char_surface`. `String::from_chars` is now in the
// bootstrap stdlib (`tests/corpus/stdlib/String.ck`, `String.ckh`), so lexing a
// string in CkLang is writable. Zero Rust changed. The wrong reading was that
// the member needed a compiler change to construct a `String` at runtime; the
// construction route already existed and already ran, in
// `impl Concat<String<sa>, String<sb>, String<sa + sb>>` (`Prelude.ck`):
// `Alloc::os_acquire` for the buffer, `Bytes::copy` to fill it, `Bytes::as_str`
// to pair pointer with length. `from_chars` is that route with a per-character
// stride. `mod String` sits beside `newtype String` on the resolver's
// record-head module fallback, and this is the measurement that the fallback
// holds for a NEWTYPE head and not only for the record heads it was written
// against. The encode is UTF-8 and not ASCII: each `Char` goes through
// `Show<Char>`, which is `Prelude::utf8_text`, so a codepoint above 127
// contributes the 2, 3 or 4 bytes it actually is. The cell builds `hé€` from
// three `Char`s and compares 6 bytes against the literal, so an implementation
// that narrows with `Floor::ireduce::<i64, u8>` prints 7 rather than 42. The
// gate discriminates a correct encoder from a truncating one, which is the only
// reason the cell carries a non-ASCII character.
//
// PINNED, 73 -> 75: two silent defects at the two boundaries the fix had to
// cross, neither previously recorded anywhere.
// `a_union_return_from_a_bare_tail_carries_no_tag` — a `fn` returning an
// `or`-union whose body ends in a bare expression never reaches
// `lift_into_union` (`ck_lower::union_lower:64`, whose ONLY caller is the
// match-arm path at `match_lower.rs:399`), so word 0 carries no tag, every arm
// compare misses, and control falls into the residual `ud2`. Exit 132 is
// 128 + SIGILL, not a value. Check is clean and it links.
// `a_bare_capitalized_match_arm_is_a_catch_all_binder` — a bare `EmptyString ->`
// arm binds a fresh local rather than testing a type
// (`ck_resolve::bodies:601-603` binds every `Pat::Ident` with no case test, and
// `ck_lower::match_test:339` short-circuits on `PatternKind::Binder` before any
// tag compare), so it swallows every scrutinee and returns 7 where the source
// says 42. `ck_types::match_check:277-281` already computes `Cover::All` for
// that arm and cannot report it, because `is_unreachable` tests a `Cover::Tags`
// arm against `covered` alone and a type-assert arm is exactly `Cover::Tags`.
//
// The second one is the load-bearing one. The bare spelling is the HOUSE
// spelling: `tests/corpus_parked/route/Parser.ck` writes it four times (115,
// 181, 194, 262) under a comment saying "the `EmptyString` arm is the only
// place an empty name can be caught". It catches everything, so that parked
// parser's whole error path is miscompiled today.
//
// This is a raise the ratchet rule permits and does not excuse. Nothing
// regressed: both defects predate this commit and were found by walking into
// them. What the rule forbids is brokenness accumulating silently, and the
// answer to that is these two cells.
//
// The string surface, swept, 2026-08-20: 75 -> 78. Three gaps that existed
// before this commit and were recorded in prose or nowhere.
//
// `string_chars_view_has_no_method` — the READ half of the character surface,
// E0728, "no method `chars` on type `String<64>`". It was carved out by name in
// `string_char_surface` ("STILL OPEN, and NOT this cell"), measured in
// `tests/corpus_parked/README.md:120`, and called the natural next demand in
// `problems.md`. None of those is a ratchet. `tests/corpus_parked/route/
// Parser.ck` calls it ONCE, at its entry (`:37`); the four call sites in that
// file belong to `from_chars`, the direction that landed. One call at the
// entry is what parks the app. The demand was on the record; the number was
// what was missing.
//
// `string_index_read_does_not_lower` — `s[i]` on a `String` checks clean,
// lowers, and dies at `codegen: Unsupported`. `List.ck:338` writes that exact
// spelling inside `impl Collection<String<n>, u8>`, so the library asks for a
// read the back end has no route for. Its sibling `Collection::is_empty` reads
// the same field and stops at the same variant; it gets no cell, because
// `collection_len_on_a_string_does_not_lower` already holds that measurement.
//
// `collection_at_on_a_string_does_not_lower` — `lower: MissingVariantTag`,
// where the same call on a `List` (`list_fn_at`) is `lower: PayloadLayout`. Two
// receivers, one library function, two different refusals. Without both cells a
// payload-layout fix would look like it cleared the string side too.
//
// Reading a string therefore has three spellings on the board and every one
// stops somewhere different, which is the honest shape of the surface: what
// runs today is `Bytes::at(Bytes::of_str(s), i)`, and that is what every stdlib
// unit actually uses.
//
// Nothing regressed. All three predate this commit; the sweep is what wrote
// them down.
//
// `Ord<String<n>>` was written, 2026-08-20: 78 -> 77.
// `string_ord_is_composed_but_never_implemented` is fixed, and the fix is the
// cell's own BROKEN text carried out: "lexicographic order is writable today …
// nothing is blocked; the block was never written." Zero Rust changed. The
// walk is `Equals<String<n>>`'s, a hundred lines up in the same file, with a
// three-way verdict instead of a two-way one: `Bytes::at` over the common
// prefix until the byte difference is non-zero, then `la - lb` for the tie.
// The cursor is a `let mut` pair, not the scratch region `Bytes::byte_eq`
// allocates for its counter, so rule M1's `Prelude.ck` row stays at 13.
//
// Its two Wave 0 siblings did NOT move and are now known not to be Wave 0 at
// all. `impl Sized<List<T, n>, n>` and `impl Sized<String<n>, n>` were filed as
// "two impl blocks, both bodies are `= size`"; `= size` is unwritable today.
// The impl head's binders never enter body scope (`ck_resolve` pushes one
// frame, the method's parameters), `c.size` needs the bound in the signature
// and a bound in a method signature is `monomorphize: NoInstantiation`, and the
// read would then stop where `list_size_field` already stops. Three walls, each
// one an existing cell. What made `Ord` different is that its four methods take
// no size parameter at all.
//
// `.size` folds, 2026-09-29: 77 -> 76. `list_size_field` read `xs.size` on a
// `List<Int, 8>` local, typed it `u16`, and died at `codegen: Unsupported`.
// The checker now records the number the type carries and lowering emits it
// as an immediate, so the cell runs 42. The same commit delivers the
// bound-free parameter's read (`docs/05-control.md` ruling 3), which is why
// the fold lives in one table the stamps also write.
pub(crate) const BROKEN_CELL_COUNT: usize = 76;

/// How many cells carry no `// STATUS:` marker at all — the convention's
/// migration debt. **Target 0; may only go DOWN.**
///
/// Same shape as the conformance harness's `MAX_UNTRAPPED_DIAGNOSTICS`: a cap
/// that only ratchets down, so the marker becomes universal by attrition rather
/// than by one large retrofit. Until it reaches 0, [`BROKEN_CELL_COUNT`]
/// undercounts, because an unmarked cell is invisible to the fix queue.
///
/// Marking a cell is cheap and does not touch its declaration: add one comment
/// line naming WORKS / BROKEN / BY DESIGN / OPEN, then lower this number.
/// `with mut` whole-value replace, 2026-08-17: `with_mut_record_valued_expr`
/// was unmarked and is now `WORKS` — the record local's frame is copied over in
/// place (`ck_lower::mut_lower`), so the cell carries a `runs:` and a marker at
/// last. Landed in the same merge as `const_generic_fn_call`'s marking, so the
/// two decrements compose: 148 -> 146.
///
/// **145 -> 0, 2026-08-19 (owner). The convention is universal; attrition is
/// over.** Every remaining cell was read and marked in one pass: 108 WORKS, 31
/// BROKEN, 3 BY DESIGN, 3 OPEN. The marker is authored per cell and carries its
/// reason on the same line, because "not derivable from the declared outcome"
/// is the whole point of the convention — 18 of the 108 WORKS cells refuse at
/// typecheck and are RIGHT to, and 6 cells refuse at the same stage and are
/// not, which no rule over the outcome line could have separated.
///
/// This constant is now a floor, not a queue. It may only ever be 0: a new cell
/// arrives with its marker or it does not arrive. The three OPEN cells are the
/// only ones whose marker records a question rather than a verdict
/// (`actor_mutual_send_cycle`, `actor_shared_protocol_page`,
/// `list_index_past_the_written_length`) — each names the owner decision it is
/// waiting on.
pub(crate) const UNMARKED_CELL_COUNT: usize = 0;
