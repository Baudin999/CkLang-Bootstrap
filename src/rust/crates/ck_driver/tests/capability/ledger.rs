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
//! The same wall came back at 857 lines on 2026-09-29, and the same answer
//! went with it: the provenance up to 2026-08-20 moved, unedited, to
//! `ledger_history.rs`. New moves are still noted here, beside their constant.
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
// Moves up to 2026-08-20: `ledger_history.rs`.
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
//
// The known-value fold negates, 2026-09-29: 512 -> 518. Owner ruling: "`-1` is
// as known as `258`". `let x: u8 = -1;` and `-1::u8` ran to 255 because the
// fold had no prefix minus; both are now E0764
// (`let_slot_refuses_a_negated_literal_that_does_not_fit`,
// `a_negated_byte_literal_refuses`). `a_negated_literal_at_the_signed_minimum_fits`
// guards `i8` -128. The accepted consequence, a negative `const` folds, is
// `a_negative_const_initializer_folds` (was `lower: ConstUnfoldable`), and its
// two guards are `a_negative_const_refuses_as_a_list_bound` (E0742) and
// `a_const_negating_the_minimum_word_refuses` (checked negation). All six
// WORKS; no BROKEN cell pinned the old behaviour, so BROKEN holds.
//
// The `let` slot compares classes, 2026-09-29: 518 -> 522. `let x: Int = "hi";`
// checked clean and died at `codegen: Unsupported`. The slot now refuses a
// value of another scalar class with E0702, the argument-path code
// (`ck_types::scalar::crosses_class`). Three refusals,
// `let_slot_refuses_a_string_into_an_int`,
// `let_slot_refuses_an_int_into_a_string` and
// `let_slot_refuses_an_int_into_a_float`, and one guard,
// `let_slot_takes_an_int_literal_into_a_byte`. The `Bool` case is the renamed
// BROKEN cell, see `BROKEN_CELL_COUNT`.
//
// An `=` fn body lowers its list literal, 2026-09-29: 522 -> 524.
// `fn f() -> List<Int, 4> = [1, 2, 3, 4]` died at `codegen: Backend`: lowering
// read every bare body root as a mock `state { }` initializer and kept its list
// as the transitional node. That exception is gone. Two cells, both WORKS:
// `an_expression_bodied_fn_returns_a_list_literal` and
// `an_expression_bodied_fn_returns_a_coerced_byte_list_literal`. No BROKEN
// cell pinned it; the defect lived only in a WORKS cell's prose. BROKEN holds.
//
// Capacity is not length, 2026-09-29: 524 -> 531. Owner ruling: a read `xs[i]`
// is lawful only for `i < len`, a write only for `i <= len`, and `i == len`
// appends. Both refusals are run-time raises through `Bounds.ck`
// (`IndexBound::ReadPastLength` / `WritePastLength`). Two cells moved from
// `runs: 42` to `runs: 101`: `list_index_past_the_written_length` (was OPEN,
// now WORKS) and `list_element_store_past_the_written_length`. Seven land, all
// WORKS: `list_element_store_at_the_length_appends`,
// `list_element_store_below_the_length_overwrites`,
// `list_index_at_the_last_written_slot`,
// `list_index_past_the_written_length_is_trappable`,
// `list_element_store_past_the_written_length_is_trappable`,
// `list_appended_by_a_loop_carries_its_length` and
// `list_appended_then_passed_carries_its_length`. The BROKEN cell
// `list_index_below_zero` moved from `runs: 0` to `runs: 101`, because the
// guard compares unsigned; its target is still E0756 at compile time, so
// BROKEN holds.
//
// `project.ck` parses, and the roots move into `config`, 2026-09-29: 531 ->
// 541 (owner rulings). A manifest's parse errors are now reported, and a
// `config { key: value, Effect <- Provider, }` block is typed by the stdlib's
// `record Config`. Ten cells, all WORKS: `manifest_parse_error_is_reported`
// (E0086), `config_block_names_the_entry_and_binds_a_provider` (runs 7),
// `config_environment_key_overrides_the_manifest` (runs 7), and seven
// refusals, `config_key_the_schema_does_not_declare_refuses` (E0609),
// `config_main_naming_a_missing_fn_refuses` (E0610),
// `config_main_answering_another_type_refuses` and
// `config_init_answering_no_manifest_record_refuses` (E0611),
// `config_root_that_is_not_a_fn_path_refuses` (E0612),
// `config_block_outside_the_configuration_pages_refuses` (E0613) and
// `config_block_under_another_head_word_refuses` (E0013). BROKEN holds.
//
// `Project::` is nameable, and a const record's field is known, 2026-09-29:
// 541 -> 548 (owner rulings). The entry `project.ck` is linked as the module
// `Project`, its own header; a field of a const record whose initializer
// folds is a known value, one rule across `ck_resolve`'s const fold, the
// checker's `known_value`, a size slot and the driver's immediates. Seven
// cells, all WORKS: `project_manifest_is_the_module_project` (runs 140),
// `project_record_is_a_type_and_a_literal` (runs 4),
// `project_const_field_is_a_size_argument` (runs 68, was E0767),
// `project_const_field_bounds_a_list` (runs 68, was E0020),
// `a_local_const_record_field_is_a_size_argument` (runs 8, was E0767),
// `config_names_both_roots` (runs 68: `init` answers a manifest record), and
// the refusal `project_name_it_does_not_declare_refuses` (E0301). No BROKEN
// cell pinned any of it, so BROKEN holds.
//
// The index bound folds both ways, 2026-09-29: 548 -> 552. E0756 read the
// index only as a decimal literal, so `xs[K]` with a const `K` past the bound
// and `xs[0 - 1]` passed the checker and met the run-time length guard. It
// now reads the index through `known_int`, the checker's one known-value
// fold, and refuses below zero as well as at or past `size`. Four cells land,
// all WORKS: `list_index_past_the_bound_through_a_const_refuses`,
// `list_element_store_below_zero_refuses`, the guard
// `list_index_known_inside_the_bound_reads`, and
// `list_index_below_zero_at_run_time`, which keeps the unsigned guard's
// answer for an index the compiler does not know. The BROKEN cell
// `list_index_below_zero` is the fifth, see `BROKEN_CELL_COUNT`.
//
// The roster moves into `config`, and `Program.ck` is a module, 2026-09-29:
// 552 -> 555 (owner rulings: nothing is magic). The instance roster is the
// `instances` key of `record Config`, read from `project.ck` and overridden
// whole by `config.{env}.ck`; the fourteen cells that carried a `/Program.ck`
// page carry the rows in their `project.ck` block instead, outcomes unmoved.
// Three cells, all WORKS: `program_page_is_an_ordinary_module` (runs 7),
// `config_instances_boot_an_actor_provider` (runs 132, roster and binding in
// one block) and `config_environment_overrides_the_instances` (runs 132; the
// default alone is E0504). No BROKEN cell pinned it, so BROKEN holds.
//
// The entry is `config`'s `main`, else `Main::main`, 2026-09-29: 555 -> 561
// (owner rulings). The first `fn main` in file order is no longer the entry.
// Six cells, all WORKS: `config_main_enters_at_the_named_fn` (runs 11),
// `entry_defaults_to_main_main` (runs 5), `config_main_is_called_by_the_boot_shell`
// (runs 132), and the refusals `entry_fn_main_outside_mod_main_refuses`
// (E0614) and `config_main_entry_is_not_exported` (E0608). The sixth,
// `a_comment_naming_a_boot_site_is_not_a_shell` (runs 6), pins a defect found
// on the way: a comment naming `Program::entry` made its page a shell. No
// BROKEN cell pinned any of it, so BROKEN holds.
//
// The write guard knows the capacity, 2026-09-29: 561 -> 564. The write guard
// tested `i <= len` and never `i < size`, so an append at a run-time index on
// a full list stored one slot past the reservation and grew `len` to
// `size + 1`; every later read below that passed its guard. It now tests both
// and refuses with `IndexBound::WritePastLength`. Three cells land, all WORKS:
// `list_append_past_the_capacity_in_a_loop_raises` (runs 101, was 7 before
// the fix), `list_append_in_one_match_arm_carries_its_length` (runs 42),
// which pins the append's length step now that it is straight-line instead
// of a branch, and `list_store_evaluates_its_index_then_its_value` (runs 42),
// which pins the store's order: index, value, then the guard. The two
// `_is_trappable` cells now match the variant they catch. BROKEN holds.
//
// The boot shell answers the entry's exit code, 2026-09-29: 564 -> 566 (owner
// ruling: the exit code is `main`'s answer, with a roster or without). The
// shell called the entry as a statement and a rostered program exited 0.
// Two cells, both WORKS: `the_boot_shell_answers_the_entrys_exit_code`
// (runs 42) and its guard `the_boot_shell_answers_zero_when_the_entry_does`
// (runs 0). No cell pinned the wrong code, so BROKEN holds.
//
// An operation call is typed by its declaration, 2026-09-29: 566 -> 569. The
// signature pass never lifted an `effect` body, so every operation call typed
// `Unknown` and a bare `let` bound to one left its frame slot unresolved:
// E0760 at `ckc check`, and a build that stopped in codegen. Operation
// signatures now lift by the `fn` law, and a `Size` parameter bounds the
// result per call. Three cells, all WORKS:
// `an_unannotated_let_takes_an_int_operations_declared_type` (runs 43, was
// `codegen: Unsupported`),
// `an_unannotated_let_takes_a_bool_operations_declared_type` (E0702, was
// `codegen: Backend`) and
// `an_unannotated_let_takes_a_size_bounded_operations_declared_type` (E0702,
// the `4` reached the binding). No BROKEN cell pinned it, so BROKEN holds.
//
// A template provider is stamped per dispatched call, 2026-09-29: 569 -> 572.
// Effect dispatch bound one provider fn per operation, so a provider that is a
// bound template (`docs/05-control.md`) was reached with no call to stamp it
// from: `monomorphize: UnstampedTemplate`. A call to such an operation is now
// stamped at its provider, keyed as a direct call is, and lowers to the stamp.
// Three cells, all WORKS: `a_size_template_provider_is_stamped_per_dispatched_call`
// (runs 12, was UnstampedTemplate),
// `a_bound_free_template_provider_is_stamped_per_dispatched_call` (runs 40,
// was UnstampedTemplate) and
// `a_template_provider_is_stamped_on_the_test_entry` (1 passed, was
// UnstampedTemplate). BROKEN holds.
//
// An operation answering a `List`, 2026-09-29: 572 -> 573. Measured with ckc
// built at master ca091523, `let xs = Quad::four();` over a provider that is
// no template stopped at `codegen: Unsupported`, annotated or not: the call
// was typed `Unknown` and codegen had no layout for its multi-word result. The
// commit that typed an operation call by its declaration closed it; this lands
// the cell at the position it was measured at,
// `an_operation_answering_a_list_is_read_back_by_its_caller` (runs 34), WORKS.
// BROKEN holds.
//
// A raise inside a provider stops the caller, 2026-09-29: 573 -> 577. The
// post-call tag check (`docs/08-errors.md`) followed a call to a may-raise
// `fn` only, and an operation call was never one: the statement after a
// raising `File::read` ran. An operation now may raise when the provider its
// dispatch picks may, settled per emit path against the providers it picks
// (`compile::raise::MayRaise`). Four cells, all WORKS, measured before at
// the previous commit: `a_provider_raise_at_a_statement_stops_the_next_statement`,
// `a_provider_raise_in_a_let_initializer_stops_the_binding` and
// `a_provider_raise_inside_a_match_arm_stops_the_arm` (runs 101, each was
// 132: the next statement divided by zero), and the refusal
// `a_may_raise_operation_as_an_operand_refuses` (`lower: RaiseCallPosition`,
// was runs 1). BROKEN holds.
//
// `init` runs at build time, 2026-09-29: 577 -> 581. `config`'s `init` was
// parsed and type-checked and never run; the fence was written by hand.
// `build`, `run` and `outcome`'s run entry now run it in the project
// directory and write its answer below the fence before `main` compiles, and
// a failing `init` is the new outcome form `init: <code>`. Four cells, all
// WORKS. Before this commit no build ran `init`, so each compiled its fence
// as written, and the "was" values follow from that rather than from a run:
// `init_answer_is_written_below_the_fence_before_main_compiles` (runs 68, was
// runs 1), `init_runs_in_the_project_directory` (runs 42, was 7),
// `init_raising_stops_the_build` (`init: 101`, was runs 7) and
// `init_not_named_runs_nothing` (runs 7 either way: the guard). BROKEN holds.
//
// Lambdas become HIR, 2026-09-29: 581 -> 585. A lambda lowered to the
// `Unsupported` placeholder and typed as unknown, so its body was never
// checked and `apply((n: Int) => true, 32)` against `f: Fn(Int) -> Int`
// checked clean. It is now `ExprKind::Lambda`, typed `Fn(T, …) -> R` from its
// annotations and its body, each parameter's annotation read off its own CST
// node. Four cells land: `a_lambda_is_typed_by_its_annotations_and_body`
// (E0702 on the body), `a_lambda_whose_parameter_is_another_type_refuses`
// (E0702 on `(n: Bool) =>` into `Fn(Int)`), `a_lambda_of_another_arity_refuses`
// (E0702), and their guard `a_lambda_that_fits_its_slot_checks_clean` (WORKS,
// runs 42). No BROKEN cell moved, so BROKEN holds.
//
//
// The method channel stamps, 2026-09-29: 585 -> 594. A method call records its
// dispatch (the impl method, and what the call made each impl binder), a
// method whose template mentions a binder is stamped per value of it, a
// symbolic receiver is resolved again in each stamp, and a pinned trait call
// is settled by the checker instead of a scrape of the callee's text. Four
// cells land, three WORKS and one WORKS-AS-REFUSAL:
// `an_element_generic_impl_is_stamped_per_element` (`impl<T>` in an app, R10),
// `a_trait_call_in_a_generic_from_another_module_resolves_per_stamp`,
// `a_method_signature_reads_a_bound_off_its_parameter`, and its guard
// `a_method_call_whose_argument_misses_the_named_bound_refuses` (E0702). Two
// cells were renamed for what they now pin: `bounded_generic_dispatch_does_not_lower`
// is `bounded_generic_dispatch_resolves_per_stamp`, and
// `collection_len_on_a_string_does_not_lower` is
// `collection_len_on_a_string_runs_without_composing_collection`. An impl
// binder is captured by one mechanism, and an impl head is refused where it
// cannot key a row. Five cells land, all WORKS-AS-REFUSAL:
// `an_impl_binder_the_operands_disagree_on_refuses` (E0749),
// `a_blanket_impl_over_a_bare_binder_refuses` (E0769),
// `an_impl_binder_its_head_never_names_refuses` (E0770),
// `a_size_binder_in_an_impl_binder_list_refuses` (E0768) and
// `a_generic_row_beside_a_concrete_row_is_e0709` (E0709, R10).
//
// Arguments pin type parameters, 2026-09-29: 594 -> 604. Ruling R11: a
// parameter type is matched against its argument's, one direction, at a
// generic fn call, a method's own binder and a `data` constructor alike; a
// slot several arguments reach takes the type the others flow into. Four cells
// land: `a_generic_call_is_pinned_by_its_argument` and
// `a_methods_own_type_parameter_is_pinned_by_its_argument` (WORKS, runs 42),
// `a_type_parameter_nothing_pins_refuses_once` (E0706 alone, was E0706 and
// E0722) and `a_variant_payload_pins_its_parent_parameter` (E0722 naming the
// pinned `Option::Some<i64>`, was E0706). Six more land, and every one
// refuses where it states: `a_pinned_trait_call_with_no_impl_for_its_pin_refuses`
// and `a_pinned_stdlib_trait_call_with_no_impl_for_its_pin_refuses` (E0728,
// a trait from the module's scope and one from the project roster),
// `a_trait_method_binder_no_operand_reaches_refuses_once` (E0706,
// was E0706 at check and `monomorphize: UnsubstitutedVar` behind it),
// `a_size_binder_on_a_trait_method_refuses` (E0768),
// `a_generic_call_pinned_by_two_bare_variants_refuses` (E0702, the ruled
// behaviour: no argument names the union) and its guard
// `a_generic_call_pinned_by_a_variant_and_its_union_takes_the_union` (WORKS,
// runs 42). BROKEN holds.
//
// An operator over known values must fit its type, 2026-09-29: 604 -> 609.
// `let a = 9223372036854775807 + 1;` and `let b = 200::u8 + 100::u8;` checked
// clean and ran, the second to 44: the known-value walk folded only at the
// `Int` word and only a slot or a `::` compared the answer. An infix operator
// now folds at its own integer leaf, exactly (`ck_resolve::fold_arith_exact`),
// and an answer the leaf does not hold is E0764 where it stands; a `::` of a
// known value is known. Five cells, all WORKS:
// `a_known_word_sum_past_the_word_refuses` (was runs 7),
// `a_known_byte_sum_past_the_byte_refuses` (was runs 44),
// `a_coerced_const_in_a_byte_sum_is_known` (was runs 4), the guard
// `a_known_byte_sum_inside_the_byte_reads_back` (runs 200) and the boundary
// `a_run_time_byte_sum_keeps_the_machine_op` (runs 44). BROKEN holds.
//
// `::` crosses no class, 2026-09-29: 609 -> 616. `(one())::f64` kept its
// `Int` type in silence: `value_turbofish::coerce_scalar_into` let a scalar
// target of the other numeric class fall through to the source type, a
// `Bool` receiver never reached the scalar law, and `7::f64` typed `Unknown`
// with no diagnostic. All three surfaces now refuse a class crossing with
// E0702 (`scalar::crosses_class`), as the `let` slot does. Seven cells, all
// WORKS, each refusal measured `runs: 7` at 66cf9eb9:
// `a_call_result_coerced_to_a_float_refuses`,
// `an_int_literal_in_parens_coerced_to_a_float_refuses`,
// `an_int_literal_coerced_to_a_float_refuses`,
// `a_local_coerced_to_a_float_refuses`, `a_float_coerced_to_an_int_refuses`,
// `a_bool_coerced_to_an_int_refuses`, and the guard
// `a_call_result_coerced_to_a_byte_still_narrows` (runs 2). BROKEN holds.
//
// A record converts into no other record, 2026-09-29: 616 -> 622. `let a:
// RecordA = make_b();` over two records with the same fields checked clean
// and read `a.x` off a `RecordB`; so did a `RecordB` literal in that slot,
// `(make_b())::RecordA` and `b::RecordA`. The argument boundary already
// refused the pair. `scalar::crosses_class` now counts each record type as a
// class of its own, and the `::` surfaces route a record receiver or target
// through it. Six cells, all WORKS, the four refusals measured `runs: 5` at
// 66cf9eb9: `let_slot_refuses_another_record_type_from_a_call`,
// `let_slot_refuses_a_record_literal_of_another_type`,
// `coercion_turbofish_refuses_another_record_type`,
// `a_local_coerced_to_another_record_type_refuses`; the argument boundary,
// already E0702, `a_record_argument_of_another_record_type_refuses`; and the
// guard `let_slot_takes_the_same_record_type` (runs 5). BROKEN holds.
//
// An unknown type is an error, used or not, 2026-09-29: 622 -> 630. The type
// lift fails soft to `Unknown` and runs when a body reaches a type, so
// `record R { x: Nonexistent }` checked clean unused and a called
// `fn f(a: Nonexistent)` ran. `ck_types::lift::type_heads` now walks every
// declared type position eagerly and refuses a head that names nothing with
// E0301. `TypeRef`, which `Config.ckh` named through this hole, is declared
// opaque in `Types.ck`. Eight cells, all WORKS, the refusals measured at
// 66cf9eb9: `an_unused_record_field_of_an_unknown_type_refuses` (was runs
// 7), `an_unused_fn_signature_of_an_unknown_type_refuses` (was runs 7),
// `a_called_fn_signature_of_an_unknown_type_refuses` (was runs 1),
// `an_unused_fn_return_of_an_unknown_type_refuses` (was runs 7),
// `an_unused_data_payload_of_an_unknown_type_refuses` (was runs 7), and the
// guards `an_unused_record_field_of_a_binder_type_is_known`,
// `an_unused_record_field_of_a_positional_tuple_type_is_known` and
// `an_unused_record_field_of_type_typeref_is_known` (runs 7). BROKEN holds.
//
// A list works in every position, 2026-09-29: 630 -> 665 (`redesign_lists.md`
// V1). A list's layout comes from its declared type, it reserves `size ×
// stride`, its length is word 1 of its descriptor wherever it lives, a `with
// mut` takes any place path rooted at a `let mut` binding or the actor
// receiver, and every copy of a value holding a list is deep. Thirty-five
// cells land, all WORKS.
// Positions: `a_mut_list_bound_to_an_empty_literal_takes_its_first_append`;
// a record field (`a_list_in_a_record_field_takes_an_append_in_place`,
// `…_refuses_a_read_past_its_length`, `…_refuses_a_write_past_its_capacity`);
// actor state (`a_list_in_actor_state_keeps_its_appends_across_messages`,
// runs 132, `…_refuses_a_read_past_its_length`,
// `…_refuses_a_write_past_its_capacity`); a payload
// (`a_list_in_a_message_payload_is_read_and_appended`, runs 132,
// `…_refuses_a_read_past_its_length`, `…_refuses_a_write_past_its_capacity`);
// a call's result (`a_list_returned_from_a_call_is_indexed_in_place`,
// `…_refuses_a_read_past_its_length`); nesting
// (`a_nested_list_element_is_indexed_twice`, `…_takes_an_append`,
// `…_refuses_a_read_past_its_length`, `…_refuses_a_write_past_its_capacity`,
// `a_nested_list_store_evaluates_its_indices_then_its_value`); whole-list
// stores (`a_whole_list_with_mut_into_a_field_copies_into_its_reservation`,
// `a_whole_list_with_mut_into_an_element_copies_into_a_reservation`).
// Ownership: `a_let_of_a_mut_list_is_a_copy`,
// `a_list_read_out_of_a_record_field_is_a_copy`,
// `a_record_built_from_a_list_owns_its_copy`, `a_brace_override_copies_its_list`,
// `a_let_of_a_mut_nested_list_is_a_deep_copy`,
// `a_list_of_list_bearing_records_is_a_deep_copy`,
// `a_record_read_out_of_a_field_is_a_copy`, `a_with_update_copies_its_base_deep`,
// `a_record_returned_by_value_owns_its_lists` (runs 81 before the copy).
// The frame store: `a_let_mut_union_is_rewritten_in_its_own_frame`,
// `a_let_mut_bool_is_rewritten_in_its_own_frame`,
// `a_let_mut_string_is_rewritten_in_its_own_frame`,
// `a_let_of_a_mut_union_is_a_copy`, `a_let_of_a_mut_tuple_is_a_copy`,
// `a_let_mut_record_from_another_binding_owns_its_copy` (runs 81 before),
// `a_let_mut_record_from_a_list_element_owns_its_copy`.
// Four cells are renamed because their names stated a refusal that is gone:
// `list_local_whole_value_rebind_copies_into_its_reservation`,
// `record_list_element_store_writes_its_frame`,
// `let_mut_list_local_from_a_call_copies_into_its_reservation` and
// `record_nested_field_path_store_writes_in_place`. The test-body twins
// `a_test_body_that_does_not_lower_*` moved to a run-time range, which ruling
// R6 keeps refused. `list_element_store_into_a_plain_let_refuses` refuses at
// `typecheck: E0746` now, the root of its place path (R16). See
// `BROKEN_CELL_COUNT` for the six that closed.
//
// One exact integer fold, 2026-09-29: 665 -> 666 (V5). Four evaluators did
// their own integer arithmetic: the `const` fold and the known-value walk in
// `i64`, the size engine wrapping `iadd`/`imul` and clamping `isub`, the
// literal evaluator exactly. Each now runs `ck_hir::fold_int` at the scalar
// the program runs the step at (`ck_resolve::fold_arith_exact` is deleted with
// the rest). One cell, WORKS-AS-REFUSAL, measured at f8e65967:
// `a_const_whose_step_leaves_its_type_does_not_fold` (ConstUnfoldable, was
// runs 200). `DataSize` folds in `u64`, so its two edge cells move from
// 8388607/8388608 `TiB` to 16777215/16777216, outcomes unmoved. BROKEN holds.
//
// The running binary refuses what the folds refuse, 2026-09-29: 666 -> 698
// (V5, rulings R20-R23). An integer leaf is guarded before its one
// instruction and a refusal raises `IntegerBound`; a call that may raise is
// checked wherever it stands. Eight cells, all WORKS, measured at f8e65967
// where they compiled there: `an_int_sum_past_the_word_raises_at_run_time`
// (runs 101, was 7), `an_int_sum_at_the_word_edge_runs` (42, was 42),
// `an_integer_overflow_is_trappable` (42),
// `an_unsigned_negation_past_zero_raises` (101, was 7),
// `int_min_divided_by_minus_one_raises` (101, was 136, SIGFPE),
// `a_shift_past_the_width_raises` (42), `a_shift_moves_the_bit_pattern` (42,
// was 42) and `a_modular_product_is_spelled_by_name` (42). A ninth pins a
// defect the guards made common: a raise path in a fn returning a payload
// union returned an `Int` dummy, `codegen: Unsupported` at f8e65967,
// `a_raise_path_in_a_union_returning_fn_lowers` (runs 42). Three cells move:
// `ring_dequeue_in_a_match_arm` (runs 42, was `lower: RaiseCallPosition`),
// `a_may_raise_operation_as_an_operand_refuses`, renamed
// `a_may_raise_operation_as_an_operand_is_checked` (runs 42), and
// `a_run_time_byte_sum_keeps_the_machine_op`, which said it was where a
// run-time refusal would land, renamed
// `a_run_time_byte_sum_past_the_byte_raises` (runs 101, was 44).
//
// The same commit, after review: every integer refusal raises, in source
// order, defers included. A run-time conversion that does not fit
// raises `IntegerBound::Overflow`; a division or remainder by zero raises
// `IntegerBound::DivideByZero`; a known `1 << 64` or `x / 0` is E0764;
// operands run in source order; a raise inside a `defer` ends the defer body.
// Nineteen cells, all WORKS or WORKS-AS-REFUSAL, measured at f8e65967, where
// most do not compile (`lower: TrapBinder`: no `IntegerBound` there):
// `a_signed_byte_sum_past_the_byte_raises`,
// `a_signed_byte_product_past_the_byte_raises`,
// `an_unsigned_word_product_past_the_word_raises`,
// `the_lowest_int_minus_one_raises`,
// `an_arithmetic_right_shift_past_the_width_raises`,
// `a_logical_right_shift_past_the_width_raises`,
// `a_negative_shift_amount_raises`, `an_overflow_inside_a_defer_ends_the_defer`,
// `an_overflow_in_a_defer_during_a_raise_wins`,
// `a_division_by_zero_is_trappable`,
// `a_run_time_narrowing_past_the_byte_raises` and
// `a_negative_word_into_an_unsigned_word_raises` (all runs 42, all
// TrapBinder there); `two_raising_operands_run_in_source_order` and
// `a_raise_through_a_union_return_is_trapped` (42, `RaiseCallPosition`
// there); `a_raise_through_a_record_return_is_trapped` (42, was 42);
// `a_run_time_narrowing_inside_the_byte_carries_the_value` (42, was 42);
// `a_known_shift_past_the_width_refuses` (E0764, was runs 7);
// `a_known_division_by_zero_refuses` (E0764, was runs 132); and
// `a_const_record_field_folds_at_its_declared_scalar` (ConstUnfoldable, was
// runs 200). The OPEN `integer_division_by_zero_traps` has its ruling and is
// WORKS as `integer_division_by_zero_raises` (runs 101, was 132). Cells whose
// witness was the machine's divide trap move, because a zero divisor now
// raises and would share exit 101 with their failure path: the three provider
// cells whose `fn main` answers (`a_stateful_provider_operation_dispatches_from_a_free_fn`,
// `config_environment_overrides_the_instances`,
// `config_instances_boot_an_actor_provider`) answer 42, was 132;
// `a_stateful_provider_operation_dispatches_from_an_actor` and the two list
// actor cells (`a_list_in_actor_state_keeps_its_appends_across_messages`,
// `a_list_in_a_message_payload_is_read_and_appended`) read a one-slot list and
// exit 0, was 132; `config_main_is_called_by_the_boot_shell` traps its own
// `DivideByZero` to 42, was 132; the three `a_provider_raise_*` cells keep 101,
// and code that ran past the raise now raises `Next::Ran`, which `main` traps
// to 42 before the entry boundary is reached, so a missing post-call check
// cannot hide behind the boundary's. `a_call_result_coerced_to_a_byte_still_narrows`
// narrows 200, runs 200, was 258 read back as 2.
//
// Four more from the second review, all runs 42, not measured at f8e65967
// (the baseline binary was gone): `an_annotated_let_past_the_byte_raises`,
// `a_floor_ireduce_past_the_byte_raises`,
// `a_raise_survives_a_defer_that_raises_nothing` (0 with the restore
// disabled) and `a_raise_trapped_inside_a_defer_keeps_the_carried_payload`
// (9 with only the tag set aside). BROKEN holds.
pub(crate) const CELL_COUNT: usize = 698;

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
// Moves up to 2026-08-20: `ledger_history.rs`.
//
// `.size` folds, 2026-09-29: 77 -> 76. `list_size_field` read `xs.size` on a
// `List<Int, 8>` local, typed it `u16`, and died at `codegen: Unsupported`.
// The checker now records the number the type carries and lowering emits it
// as an immediate, so the cell runs 42. The same commit delivers the
// bound-free parameter's read (`docs/05-control.md` ruling 3), which is why
// the fold lives in one table the stamps also write.
//
// The `let` slot compares classes, 2026-09-29: 76 -> 75.
// `let_annotation_is_not_compared_to_its_initializer` ran `let b: Bool = 5` to
// 42. It is now E0702 at check and WORKS-AS-REFUSAL, renamed
// `let_annotation_is_compared_to_its_initializer`, with `= 1` and a
// `match` that reads the binding.
//
// The index bound folds both ways, 2026-09-29: 75 -> 74.
// `list_index_below_zero` ran `xs[0 - 1]` to the length guard's 101. E0756
// now reads the index through `known_int` and refuses it at check, so the cell
// is WORKS at `typecheck: E0756`.
//
// The rest binder narrows, 2026-09-29: 74 -> 73. Ruling R14
// (`redesign_lists.md`): a `[v, ..rest]` tail is `List<T, N - fixed>`, and
// handing it to a `List<T, N>` parameter is E0702, because `rest.size` must
// not claim a slot the pattern fixed (Law 4). No compiler change: the
// outcome was always `typecheck: E0702`, and
// `list_rest_binder_narrows_the_bound` moves from BROKEN to WORKS on the
// ruling. CELL_COUNT holds.
//
//
// A fn binds no size, 2026-09-29: 73 -> 72. Ruling R13: `fn total<n: Size>`
// drew no variable, nothing at a call supplied its number, and the fn lowered
// as a plain fn to `codegen: Unsupported`. The binder is now E0768 where it is
// declared, and `const_generic_fn_call` moves BROKEN -> WORKS-AS-REFUSAL.
// List.ck's five helpers read their bound off a parameter instead, so four
// BROKEN cells move one wall earlier, `lower: UnsupportedMatch` ->
// `monomorphize: BoundFreeArgument` (the impl method that calls the helper is
// not stamped): `list_fn_map`, `list_fn_filter`, `list_fn_reverse`,
// `list_fn_zip`. CELL_COUNT holds.
//
//
// The method channel stamps, 2026-09-29: 72 -> 69. Two BROKEN cells move to
// WORKS at `runs: 42`: `bounded_generic_dispatch_resolves_per_stamp` (was
// `codegen: Unsupported`, the stamp copied the template's unresolved call)
// and `impl_method_signature_size_param` (was `monomorphize: NoInstantiation`,
// a method under a size-generic head was a template nothing stamped). Moved and
// still BROKEN: `collection_len_on_a_string_runs_without_composing_collection`
// runs 42 (its impl read `c.len`, not `c.value.len`, hidden while the
// parameter lifted unknown; what stays BROKEN is the unread `composes`
// clause); `list_fn_sum`, `all`, `any`, `max`, `min` (`codegen: Unsupported`)
// and `list_fn_reduce` (`lower: MutLocalShape`) stop at
// `monomorphize: UnsubstitutedVar`, because `reduce<Acc>`'s own binder is now
// part of the dispatch and no argument pins it yet (R11). A third moves to
// WORKS-AS-REFUSAL at E0702, renamed
// `a_turbofished_tag_newtype_ctor_is_checked_at_its_slot` (was
// `tag_newtype_ctor_result_is_under_determined` at `codegen: Backend`): a
// newtype constructor's result is the instantiation its turbofish names, the
// pin `List.ck`'s `take` and `drop` need to type-check under `String<n>`.
//
// Arguments pin type parameters, 2026-09-29: 69 holds. `reduce<Acc>`'s own
// binder is pinned by its first argument now, so the six fold cells move past
// `monomorphize: UnsubstitutedVar`: `list_fn_max` and `list_fn_min` to
// `lower: PayloadLayout` (an `Option<Int>` accumulator), the other four to
// the lambda. A lambda reaching lowering is now the named wall `lower: Lambda`
// instead of the `Unsupported` placeholder codegen refused, so eight cells
// state it: `list_fn_sum`, `list_fn_reduce`, `list_fn_type_spelling` (were
// `codegen: Unsupported`), `list_fn_all`, `list_fn_any`, `list_fn_find` (were
// `lower: MutLocalShape`, now behind it), `list_fn_map` and `list_fn_filter`
// (were `monomorphize: BoundFreeArgument`, now behind it). All stay BROKEN.
//
// An unknown type is an error, used or not, 2026-09-29: 69 -> 68.
// `fn_signature_names_an_undeclared_type` ran a record field, a parameter and
// a return type naming the undeclared `Nope` to 42. The eager walk
// `ck_types::lift::type_heads` refuses each with E0301, so the cell is
// WORKS-AS-REFUSAL at `typecheck: E0301, E0301, E0301`. Its body sibling
// `let_annotation_names_an_undeclared_type` stays BROKEN: the walk does not
// read `fn` bodies yet.
//
// A list works in every position, 2026-09-29: 68 -> 62 (`redesign_lists.md`
// V1). Six BROKEN cells are WORKS: `list_index_into_an_empty_literal` (runs
// 101, was `lower: ListLayout`), `list_as_record_field` (runs 42, was
// `codegen: Unsupported`), `named_tuple_let_mut_binding` (runs 42, was
// `lower: RecordLayout`), and three renamed ones,
// `list_local_whole_value_rebind_copies_into_its_reservation` (was
// `lower: WithMutTarget`),
// `let_mut_list_local_from_a_call_copies_into_its_reservation` (was
// `lower: ListLayout`) and `record_nested_field_path_store_writes_in_place`
// (was `lower: WithMutTarget`). The OPEN
// `record_list_element_store_writes_its_frame` is WORKS too. `list_fn_index_of`
// stays BROKEN at `lower: PayloadLayout` (was `MutLocalShape`: a `let mut
// Option<T>` now asks for a frame the generic union has none of, V2).
pub(crate) const BROKEN_CELL_COUNT: usize = 62;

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
