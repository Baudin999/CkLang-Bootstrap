namespace CkLang.Compiler.Foundation;

/// <summary>
/// Every error code: one per cause of a diagnostic, and every diagnostic carries one. A code names the
/// cktest that pins it or, where no cktest can reach the error, says what triggers it.
/// </summary>
public static class ErrorCodes
{
    /// <summary>tests/cktest/while_without_a_bound_refuses.cktest: a `while` without its `&lt;N&gt;` bound.</summary>
    public const string UnboundedWhile = "E0123";

    /// <summary>tests/cktest/integer_literal_double_separator_refuses.cktest: a number token with a stray `_`, a digit its base lacks or no digit after `0x` or `0b`.</summary>
    public const string MalformedNumber = "E0011";

    /// <summary>tests/cktest/comparisons_never_chain.cktest: a comparison or equality operator chained with another of its precedence.</summary>
    public const string SamePrecedenceChain = "E0146";

    /// <summary>tests/cktest/write_in_the_old_word_order_refuses.cktest: a write spelled `x with mut v`, which is `mut x with v`.</summary>
    public const string WriteWordOrder = "E0152";

    /// <summary>tests/cktest/assign_outside_a_region_refuses.cktest: `target = value` outside an imperative region, `mut { … }`.</summary>
    public const string AssignOutsideRegion = "E0153";

    /// <summary>tests/cktest/mut_if_refuses.cktest: `mut if`, which no form of mutation is: a region is `mut { … }`, `mut p { … }` or `mut for`.</summary>
    public const string MutIf = "E0154";

    /// <summary>
    /// tests/cktest/composes_on_a_type_refuses.cktest: `composes` written after a type's declaration, as
    /// `newtype Meters = Int composes Show`. A type gets each trait through an `impl`.
    /// </summary>
    public const string ComposesOnAType = "E0155";

    /// <summary>tests/cktest/a_token_where_another_is_expected_refuses.cktest: a token the parser did not expect at its place, as `expected an item, found `)``.</summary>
    public const string UnexpectedToken = "E0156";

    /// <summary>tests/cktest/is_test_binding_values_refuses.cktest: a type test that binds a variant's values, as `o is Some(v)`.</summary>
    public const string IsBindsValues = "E0157";

    /// <summary>tests/cktest/is_not_on_a_value_refuses.cktest: `not` opening an expression, where it negates only a type test after `is`.</summary>
    public const string NotOnAValue = "E0158";

    /// <summary>tests/cktest/effect_row_entry_path_takes_no_type_arguments_refuses.cktest: an effect a row names, written with type arguments.</summary>
    public const string EffectRowTakesTypeArguments = "E0159";

    /// <summary>tests/cktest/operator_declared_twice_refuses.cktest: an operator of one fixity and glyph declared a second time.</summary>
    public const string OperatorDeclaredTwice = "E0160";

    /// <summary>tests/cktest/operator_without_a_precedence_refuses.cktest: an operator declaration with no `precedence`.</summary>
    public const string OperatorWithoutPrecedence = "E0161";

    /// <summary>tests/cktest/operator_precedence_past_int128_refuses.cktest: a precedence above the most the compiler holds.</summary>
    public const string PrecedenceTooLarge = "E0162";

    /// <summary>tests/cktest/a_record_of_no_field_with_type_parameters_refuses.cktest: a record of no field, written without braces, with type parameters.</summary>
    public const string FieldlessRecordGeneric = "E0163";

    /// <summary>tests/cktest/coherence.cktest: a second impl for a key another impl already holds.</summary>
    public const string DuplicateImpl = "E0709";

    /// <summary>tests/cktest/trait_method_ambiguous_refuses.cktest: `x.m()` where impls of two traits give the type of `x` a method `m`.</summary>
    public const string AmbiguousMethod = "E0729";

    /// <summary>tests/cktest/trait_composes_no_trait_refuses.cktest: a `composes` clause naming a trait no stdlib unit declares.</summary>
    public const string UnknownComposedTrait = "E0753";

    /// <summary>tests/cktest/if_condition_is_a_bool.cktest: an `if` condition that is not a Bool.</summary>
    public const string ConditionNotBool = "E0754";

    /// <summary>
    /// tests/cktest/if_value_needs_an_else.cktest and tests/cktest/match_missing_a_variant_refuses.cktest: a value no
    /// case covers, as of an `if` whose value is used and that has no `else`, or of a `match` that misses a case.
    /// </summary>
    public const string NotExhaustive = "E0719";

    /// <summary>tests/cktest/match_unreachable_catch_all_refuses.cktest: a match arm the arms before it leave no value to match.</summary>
    public const string UnreachableArm = "E0721";

    /// <summary>
    /// tests/cktest/match_on_a_bool_names_both_values_never_a_catch_all.cktest: an arm on a closed type, a Bool, that
    /// names none of its cases, as `_` or a binding of the whole value, where the arms name each case.
    /// </summary>
    public const string ClosedTypeCatchAll = "E0793";

    /// <summary>tests/cktest_parked/unknown_type_refuses_used_or_not.cktest: a type that names nothing.</summary>
    public const string UnknownType = "E0301";

    /// <summary>
    /// tests/cktest/stdlib_bool_of_another_kind_refuses.cktest: a type the language needs, `Int`, `Bool`, `Char` or
    /// `Unit`, that the stdlib declares, but not as the kind the language reads: `Bool` as a data type, `Int` as no
    /// integer type, `Unit` as no leaf of no bits.
    /// </summary>
    public const string LanguageItemOfAnotherKind = "E0318";

    /// <summary>tests/cktest/namespace_a_path_that_stops_at_a_namespace_refuses.cktest: a call's path that starts at no module and no effect, or names no module in a namespace.</summary>
    public const string UnknownModule = "E0302";

    /// <summary>tests/cktest/data_variant_through_a_record_refuses.cktest: a path to a variant through a type that is not a data type.</summary>
    public const string NotData = "E0303";

    /// <summary>tests/cktest/data_variant_declared_twice_refuses.cktest: a name declared twice in one table: a type, a variant of a data type, or a field.</summary>
    public const string Duplicate = "E0304";

    /// <summary>tests/cktest/fn_parameter_declared_twice_refuses.cktest: a name one parameter list declares twice, a function's or a lambda's, or one pattern binds twice.</summary>
    public const string DuplicateBinding = "E0305";

    /// <summary>tests/cktest/shadow_a_let_or_a_parameter_over_a_module_const_refuses.cktest: a name that already means something in the program, a type, a function, a constant, a parameter or a local, declared again.</summary>
    public const string Shadows = "E0312";

    /// <summary>
    /// tests/cktest/header_a_function_kept_out_of_the_header_is_private.cktest: a name, bare or through its module's
    /// path, that another module writes for a function, a constant, a type, a variant, a trait or an effect that no header
    /// of its module declares, so it is the module's own.
    /// </summary>
    public const string NotPublic = "E0313";

    /// <summary>
    /// tests/cktest/header_a_signature_no_body_answers_refuses.cktest: a function a header declares by its signature that
    /// no `.ck` file of its module gives a body.
    /// </summary>
    public const string HeaderWithoutBody = "E0314";

    /// <summary>
    /// tests/cktest/header_a_signature_its_body_differs_from_refuses.cktest: a function whose body declares other
    /// parameter or result types, another effect row or another recursion bound than the signature its header declares, or that guards a type
    /// parameter otherwise.
    /// </summary>
    public const string HeaderMismatch = "E0315";

    /// <summary>
    /// tests/cktest/header_a_body_a_test_or_an_impl_in_a_header_refuses.cktest: what a header cannot hold, being its
    /// module's public surface alone: a function with a body, a test or an impl, which a `.ck` file of the module holds.
    /// </summary>
    public const string NotInHeader = "E0316";

    /// <summary>
    /// tests/cktest/header_names_only_what_a_header_declares_refuses.cktest: a header that names, in a signature, a
    /// field, an alias, a size, a constant's value or a trait's method, a type, a constant, a trait or an effect no
    /// header declares, so the public surface would lean on what is private.
    /// </summary>
    public const string PrivateInHeader = "E0317";

    /// <summary>tests/cktest/namespace_a_module_beside_its_folder_refuses.cktest: a module whose file stands beside a folder of its name, as a root `Game.ck` beside the folder `Game`.</summary>
    public const string ModuleBesideFolder = "E0319";

    /// <summary>tests/cktest/data_bare_variant_beside_a_local_refuses.cktest: a bare name that names both a variant its slot expects and a name bound in scope.</summary>
    public const string AmbiguousName = "E0311";

    /// <summary>tests/cktest_parked/types/arity_mismatch.cktest: a call that passes another number of arguments than its callee declares.</summary>
    public const string Arity = "E0701";

    /// <summary>tests/cktest/data_generic_type_arity_refuses.cktest, actor_send_writing_too_many_types_refuses.cktest and floor_leaf_type_argument_count_refuses.cktest: a generic data type or an impl's trait written with another number of type arguments than it declares, or a call that writes more types after its function's name than the function takes.</summary>
    public const string TypeArity = "E0708";

    /// <summary>tests/cktest/impl_trait_argument_size_where_a_type_is_wanted_refuses.cktest: a size given for a type parameter, or a type for a size.</summary>
    public const string TypeArgumentKind = "E0778";

    /// <summary>tests/cktest/list_capacity_past_the_largest_size_refuses.cktest and impl_trait_size_argument_for_a_type_of_no_number_refuses.cktest: a size argument, as a list's capacity, that its parameter's type, as `Size`, does not hold.</summary>
    public const string SizeOutsideItsType = "E0792";

    /// <summary>
    /// tests/cktest/newtype_over_itself_refuses.cktest, newtype_and_record_holding_each_other_refuses.cktest and
    /// alias_naming_itself_refuses.cktest: a type made of itself, directly or through other types, which has no finite
    /// value: a record or a data type that holds itself, a newtype over itself, or an alias that names itself.
    /// </summary>
    public const string HoldsItself = "E0798";

    /// <summary>tests/cktest/a_test_that_takes_a_parameter_refuses.cktest: a `test fn` with a parameter or a type parameter, or whose result is not `Unit`.</summary>
    public const string TestSignature = "E0861";

    /// <summary>tests/cktest/a_call_of_a_test_refuses.cktest: a call of a `test fn`, or its name passed as a function; no call reaches a test.</summary>
    public const string TestCalled = "E0862";

    /// <summary>tests/cktest/main_returning_no_int_refuses.cktest: a `main` whose result type is not `Int`, the exit code it returns.</summary>
    public const string EntryNotInt = "E0799";

    /// <summary>
    /// tests/cktest/newtype_operator_undeclared_refuses.cktest: an operator applied to operands no impl of its trait
    /// takes, as `+` on a newtype that declares no `Add`.
    /// </summary>
    public const string NoOperatorImpl = "E0728";

    /// <summary>
    /// tests/cktest/data_generic_none_needs_its_type_refuses.cktest and
    /// tests/cktest/a_call_that_pins_nothing_a_pattern_binds_refuses.cktest and
    /// tests/cktest/actor_stop_without_its_actor_refuses.cktest and
    /// tests/cktest/a_size_that_would_have_to_be_solved_refuses.cktest: a type argument nothing gives, as of a generic
    /// data type's variant, or of a function at a call whose values pin it nowhere: one the function declares, which
    /// the call does not write after the name, as `w` of `cells: List&lt;Int, size: w * h&gt;`, or one its parameters
    /// bind that no value gives, as `T` of `T or NoPath` where a `NoPath` is passed.
    /// </summary>
    public const string CannotInfer = "E0706";

    /// <summary>tests/cktest_parked/no_implicit_widening.cktest: a value of one type where a conversion into another is refused.</summary>
    public const string Mismatch = "E0702";

    /// <summary>tests/cktest/recursion_direct_refuses.cktest: a function on a call cycle, through itself alone or through others, without `rec&lt;N&gt;`, whose deepest call chain nothing bounds.</summary>
    public const string UnboundedRecursion = "E0901";

    /// <summary>
    /// tests/cktest/recursion_at_other_types_refuses.cktest: a call that runs a function at types that hold the types an
    /// instance of it above it on the same call chain runs at, as `wrap&lt;i64&gt;` calls `wrap&lt;Option&lt;i64&gt;&gt;`:
    /// the compiler cannot know that a chain whose types grow ends.
    /// </summary>
    public const string GrowingInstances = "E0906";

    /// <summary>tests/cktest/recursion_bound_on_a_function_that_does_not_recurse_refuses.cktest: `rec&lt;N&gt;` on a function that lies on no call cycle.</summary>
    public const string UnusedRecursionBound = "E0902";

    /// <summary>tests/cktest/recursion_stack_past_the_target_refuses.cktest: a stack past the most bytes x86-64 Linux can ever map for a process.</summary>
    public const string StackPastTheTarget = "E0907";

    /// <summary>tests/cktest/layout_past_the_reach_of_an_address_refuses.cktest: a value or a frame whose bytes an x86-64 address cannot reach from its base.</summary>
    public const string PastTheReach = "E0908";

    /// <summary>tests/cktest/const_call_refuses.cktest: a call in a constant's value, which no function's region holds.</summary>
    public const string ConstantCall = "E0903";

    /// <summary>
    /// tests/cktest/comprehension_destination_too_small_refuses.cktest,
    /// tests/cktest/coercion_into_a_smaller_bound_refuses.cktest and
    /// tests/cktest/a_value_parameter_capacity_holds_what_every_instance_holds.cktest: a value that measures more than
    /// its declared size bound, as a `String&lt;size: 32&gt;` coerced into a `String&lt;size: 5&gt;`, or more in some
    /// instance, as two elements into a `List&lt;Int, size: n&gt;`.
    /// </summary>
    public const string OverMeasure = "E0715";

    /// <summary>tests/cktest/coercion_into_a_list_of_no_capacity_refuses.cktest: a list written without its capacity where a value of it is stored, as `List&lt;Int&gt;`.</summary>
    public const string NoCapacity = "E0794";

    /// <summary>
    /// tests/cktest/index_known_outside_the_list_refuses.cktest and
    /// tests/cktest/a_known_index_past_an_instances_capacity_refuses.cktest: an index the compiler knows, below zero or
    /// at or past the capacity, of the list or of an instance of it.
    /// </summary>
    public const string IndexOutsideBound = "E0756";

    /// <summary>tests/cktest/effect_row_missing_refuses.cktest: a call that incurs an effect its caller's row does not name.</summary>
    public const string MissingEffect = "E0413";

    /// <summary>tests/cktest/effect_row_over_covering_refuses.cktest: a row naming an effect its body never incurs.</summary>
    public const string IdleEffect = "E0509";

    /// <summary>tests/cktest/effect_with_no_provider_refuses.cktest: an effect no module provides.</summary>
    public const string NoProvider = "E0503";

    /// <summary>tests/cktest/effect_two_providers_without_config_refuses.cktest: several providers, and no config choice.</summary>
    public const string SeveralProviders = "E0504";

    /// <summary>tests/cktest/provides_names_no_effect_refuses.cktest: `provides`, or a row, naming no effect.</summary>
    public const string UnknownEffect = "E0506";

    /// <summary>tests/cktest/mock_in_a_module_that_provides_nothing_refuses.cktest: a `mock` in a module that provides no effect.</summary>
    public const string MockWithoutEffect = "E0510";

    /// <summary>tests/cktest/mock_function_unlike_its_operation_refuses.cktest: a function of a mock whose signature is not its operation's.</summary>
    public const string MockMismatch = "E0511";

    /// <summary>tests/cktest/mock_without_an_operation_refuses.cktest: a mock that answers some operation of its module's effect with no function.</summary>
    public const string MockMissesOperation = "E0513";

    /// <summary>
    /// tests/cktest/mock_field_a_test_reads_that_does_not_exist_refuses.cktest and
    /// tests/cktest/mock_function_a_test_calls_that_does_not_exist_refuses.cktest: `M::mock.f` where the mock of M has no
    /// field f, or `M::mock.f(…)` where it has no function f.
    /// </summary>
    public const string UnknownMockMember = "E0514";

    /// <summary>tests/cktest/mock_of_a_module_without_one_refuses.cktest: `M::mock.f` where no module M holds a mock.</summary>
    public const string NoMock = "E0515";

    /// <summary>tests/cktest/mock_state_written_from_outside_the_mock_refuses.cktest: a write of a mock's state outside its functions.</summary>
    public const string WriteToMock = "E0516";

    /// <summary>tests/cktest/mock_state_read_outside_a_test_refuses.cktest: `M::mock.f` in a function that is no test.</summary>
    public const string MockReadOutsideTest = "E0517";

    /// <summary>
    /// tests/cktest/mock_function_called_by_the_code_under_test_refuses.cktest and
    /// tests/cktest/mock_function_called_by_its_provider_refuses.cktest: `M::mock.f(…)` in a function that is no test.
    /// </summary>
    public const string MockCalledOutsideTest = "E0518";

    /// <summary>
    /// tests/cktest/provider_names_an_effect_it_does_not_provide_refuses.cktest: a function that names an effect before
    /// its name, as `fn File::remove`, which its module does not provide, or that answers no operation where it stands.
    /// </summary>
    public const string AnswersUnprovidedEffect = "E0525";

    /// <summary>
    /// tests/cktest/provider_of_one_effect_names_it_refuses.cktest: a function of a module that provides one effect,
    /// which names that effect before its name.
    /// </summary>
    public const string AnswersTheOneEffect = "E0526";

    /// <summary>
    /// tests/cktest/provider_of_several_effects_answers_by_name_alone_refuses.cktest: a function of a module that
    /// provides several effects that bears an operation's name and names no effect before it.
    /// </summary>
    public const string UnansweredOperation = "E0527";

    /// <summary>
    /// tests/cktest_parked/known_value_must_fit.cktest and tests/cktest/a_known_decimal_widened_past_its_i64_refuses.cktest:
    /// a value the compiler knows that its target type does not hold, or a call whose body, run on the values it passes,
    /// raises whenever it runs.
    /// </summary>
    public const string KnownValueDoesNotFit = "E0764";

    /// <summary>tests/cktest/known_division_by_zero_refuses.cktest: a leaf that raises on operands the compiler knows.</summary>
    public const string KnownRaise = "E0771";

    /// <summary>
    /// tests/cktest/for_writing_a_slot_of_its_list_refuses.cktest and
    /// tests/cktest/mut_for_replacing_the_list_it_walks_refuses.cktest and
    /// tests/cktest/mut_for_writing_another_slot_of_its_list_refuses.cktest: a write, in the body of a `for`, of the
    /// list it walks, a slot of it or a place holding it, other than through the element of a `mut for` that walks it.
    /// </summary>
    public const string WriteToWalked = "E0772";

    /// <summary>tests/cktest/match_arm_writes_the_whole_subject_refuses.cktest: an arm that binds names writes a name its subject reads.</summary>
    public const string WriteToMatched = "E0773";

    /// <summary>tests/cktest/list_slot_write_value_appends_to_its_list_refuses.cktest: the value of a write of one slot writes that slot's list whole.</summary>
    public const string WriteToWritten = "E0780";

    /// <summary>tests/cktest/region_of_one_name_writes_another_refuses.cktest: a write inside a region `mut p { … }` of a name other than p.</summary>
    public const string WriteOutsideLimit = "E0781";

    /// <summary>tests/cktest/write_of_a_plain_for_variable_refuses.cktest: a write of a `for`'s variable that no `mut for` names where it lies.</summary>
    public const string WriteToLoopVariable = "E0785";

    /// <summary>
    /// tests/cktest/let_mut_never_changed_refuses.cktest and tests/cktest/region_that_mutates_nothing_refuses.cktest: a
    /// `let mut` that no write ever targets, a `mut for` whose body never writes its element, a region `mut { … }`
    /// whose body writes nothing, or a region `mut p { … }` whose body never writes p.
    /// </summary>
    public const string MutNeverChanged = "E0784";

    /// <summary>tests/cktest/mut_for_over_no_place_refuses.cktest: a `mut for` that walks a value no write can write, such as a literal or a range.</summary>
    public const string MutForWalksNoPlace = "E0786";

    /// <summary>tests/cktest/write_of_a_parameter_refuses.cktest: a write of a function's parameter, which is read only.</summary>
    public const string WriteToParameter = "E0787";

    /// <summary>tests/cktest/lambda_writes_a_captured_local_refuses.cktest: a write inside a lambda of a local it captures, which it reads and never writes.</summary>
    public const string WriteToCaptured = "E0789";

    /// <summary>tests/cktest/fn_chosen_at_run_time_refuses.cktest: an `if` or a `match` passed to a parameter of type `Fn`, which takes one lambda or one function, chosen where it is written.</summary>
    public const string FnChosenAtRunTime = "E0791";

    /// <summary>tests/cktest/write_of_a_let_without_mut_refuses.cktest: a write of a local not declared `let mut`.</summary>
    public const string WriteToImmutable = "E0788";

    /// <summary>tests/cktest/update_of_a_value_that_is_no_record_refuses.cktest: a write's field list, `mut x with { a: v }`, of a place that holds no record.</summary>
    public const string UpdateOfNoRecord = "E0782";

    /// <summary>tests/cktest/update_of_a_field_its_record_lacks_refuses.cktest: a write's field list naming a field the record does not declare.</summary>
    public const string UpdateOfNoField = "E0783";

    /// <summary>tests/cktest/data_field_of_two_variants_refuses.cktest: a field read of a data value that may still be more than one variant.</summary>
    public const string VariantNotNarrowed = "E0774";

    /// <summary>tests/cktest/data_field_of_a_let_mut_refuses.cktest: a field read of a data value no test narrows, a `let mut` or no name.</summary>
    public const string NotNarrowable = "E0775";

    /// <summary>tests/cktest/data_field_after_every_variant_refuses.cktest: a field read of a data value whose every variant the tests around rule out.</summary>
    public const string NoVariantLeft = "E0776";

    /// <summary>tests/cktest/arithmetic_that_may_overflow_warns.cktest: an answer the proofs cannot show fits its integer type, which the program checks at run time.</summary>
    public const string MayOverflow = "E0795";

    /// <summary>
    /// tests/cktest/a_narrowing_the_proofs_cannot_place_is_refused.cktest and
    /// tests/cktest/char_narrowing_the_proofs_cannot_place_is_refused.cktest: an integer or a Char `::&lt;T&gt;` narrows
    /// to a smaller integer type that the proofs cannot show fits it, which no coercion holds.
    /// </summary>
    public const string MayNotFit = "E0840";

    /// <summary>
    /// tests/cktest/checked_of_no_integer_type_refuses.cktest: a named arithmetic function, as `T::checked(e)`, of a type
    /// T that is no integer type.
    /// </summary>
    public const string ArithmeticOfNoInteger = "E0860";

    /// <summary>tests/cktest/arithmetic_divisor_that_may_be_zero_warns.cktest: a divisor the proofs cannot show is not 0, which the program checks at run time.</summary>
    public const string MayDivideByZero = "E0796";

    /// <summary>
    /// tests/cktest/a_float_rounded_to_an_int_warns_and_raises_past_it.cktest: a float rounded to an integer, as
    /// `x.truncate()` rounds it, that the proofs cannot show rounds to a value of the integer type, which the program
    /// checks at run time: a NaN and an infinity round to none.
    /// </summary>
    public const string MayRoundPastType = "E0790";

    /// <summary>
    /// tests/cktest/a_branch_the_proofs_show_never_runs_warns.cktest: a written branch of an `if` or arm of a `match`
    /// that no value reaching it takes, as the proofs show, so it never runs.
    /// </summary>
    public const string NeverRuns = "E0802";

    /// <summary>tests/cktest/arithmetic_shift_that_may_pass_its_width_warns.cktest: a shift's amount the proofs cannot show lies inside the width, which the program checks at run time.</summary>
    public const string MayShiftPastWidth = "E0797";

    /// <summary>
    /// tests/cktest/an_int_coerced_to_f64_is_refused_as_lossy.cktest,
    /// tests/cktest/an_f64_coerced_to_an_integer_is_refused_as_lossy.cktest and
    /// tests/cktest/a_lossy_coercion_into_or_out_of_f32_is_refused.cktest: a `::&lt;T&gt;` from a type some value of
    /// which T does not hold exactly, as `Int` into `f64`, `i32` or `f64` into `f32`, or a float into any integer,
    /// which a named conversion spells.
    /// </summary>
    public const string LossyCoercion = "E0801";

    /// <summary>
    /// tests/cktest/union_value_of_no_side_refuses.cktest and
    /// tests/cktest/union_match_names_every_side_and_no_catch_all_refuses.cktest: a type that is no side of a union where
    /// one is wanted: a value where the union is expected, or the type an arm or an `is` test names of a union.
    /// </summary>
    public const string NoSide = "E0800";

    /// <summary>
    /// tests/cktest/union_side_named_twice_refuses.cktest, tests/cktest/union_over_a_type_parameter_names_a_type_twice_refuses.cktest
    /// and tests/cktest/union_over_a_type_parameter_made_through_a_generic_call_refuses.cktest: a union that names one
    /// side twice, an alias or a union inside it among them, or an instance that makes a union over a type parameter
    /// name one type on two sides.
    /// </summary>
    public const string SideTwice = "E0804";

    /// <summary>tests/cktest/char_literal_with_no_character_refuses.cktest: `''`, a char literal with nothing between its quotes.</summary>
    public const string EmptyChar = "E0806";

    /// <summary>tests/cktest/char_literal_with_two_characters_refuses.cktest: `'ab'`, a char literal that holds more than one Unicode scalar value.</summary>
    public const string ManyCharsInChar = "E0807";

    /// <summary>tests/cktest/char_literal_never_closes_refuses.cktest and tests/cktest/string_literal_never_closes_refuses.cktest: a string or char literal whose closing quote is missing before the line ends.</summary>
    public const string UnterminatedLiteral = "E0808";

    /// <summary>tests/cktest/char_literal_unknown_escape_refuses.cktest and tests/cktest/string_literal_unknown_escape_refuses.cktest: a string or char literal with an escape such as `\q` that names no character.</summary>
    public const string UnknownEscape = "E0809";

    /// <summary>tests/cktest/a_coercion_into_char_is_refused.cktest: a `::&lt;Char&gt;` from any other type, which waits for the open narrowing question.</summary>
    public const string CoercionIntoChar = "E0810";

    /// <summary>tests/cktest/a_character_that_starts_no_token_refuses.cktest: a character no glyph and no literal starts, as `@`.</summary>
    public const string StartsNoToken = "E0811";

    /// <summary>tests/cktest/for_over_a_char_refuses.cktest: a `for` over a value that is neither a sized list nor a positive integer known at compile time.</summary>
    public const string NotIterable = "E0812";

    /// <summary>tests/cktest/generic_fn_type_parameter_twice_refuses.cktest: a name one list of type parameters declares twice, a function's, a type's or a trait's.</summary>
    public const string TypeParameterTwice = "E0813";

    /// <summary>
    /// tests/cktest/record_literal_unknown_field_refuses_once.cktest and tests/cktest/pattern_unknown_field_refuses_once.cktest:
    /// a record literal that writes, or a pattern that binds, a field its record or variant does not declare; and
    /// tests/cktest/hir_symbols_field_nothing_declares_refuses.cktest: a read of a field no record or variant declares.
    /// </summary>
    public const string NoField = "E0814";

    /// <summary>
    /// tests/cktest/a_newtype_over_a_representation_takes_no_type_parameter.cktest: a newtype over a representation
    /// that declares a type parameter, as `T` of `newtype Box&lt;T&gt; = T`, where it takes value parameters alone so far.
    /// </summary>
    public const string TypeParameterOfDistinct = "E0820";

    /// <summary>
    /// tests/cktest/a_value_parameter_where_a_type_is_wanted_refuses.cktest: a value parameter, which stands for a
    /// number, written as a type.
    /// </summary>
    public const string ValueAsType = "E0821";

    /// <summary>
    /// tests/cktest/a_value_parameter_of_two_types_refuses.cktest: a value parameter of one type, as `p: Size`, written
    /// where a number of another type is taken.
    /// </summary>
    public const string ValueOfTwoTypes = "E0822";

    /// <summary>
    /// tests/cktest/a_decimal_literal_past_its_places_refuses.cktest: a fractional literal that writes more digits after
    /// its point than the places of the `Decimal` it takes, which would lose the last of them.
    /// </summary>
    public const string PastItsPlaces = "E0823";

    /// <summary>
    /// tests/cktest/a_stdlib_newtype_coerces_only_inside_the_stdlib.cktest: a `::&lt;T&gt;` between a newtype and its
    /// representation written outside the package that declares the newtype, as a program's `d::&lt;i64&gt;` of a Decimal.
    /// </summary>
    public const string NewtypeOutsideItsPackage = "E0824";

    /// <summary>
    /// tests/cktest/a_size_that_would_have_to_be_solved_refuses.cktest: a size expression a parameter's type takes that
    /// a call would have to solve from its argument, as the `n * 2` an alias `Twice&lt;n: n&gt;` gives, of a value
    /// parameter no call names: an impl's, its trait's or one a parameter's type binds. A pattern solves no equation; a
    /// function's own value parameter a call leaves unnamed is refused at the call, with <see cref="CannotInfer"/>.
    /// </summary>
    public const string SizeSolved = "E0825";

    /// <summary>
    /// tests/cktest/a_sum_past_its_type_refuses.cktest: a size expression whose instance reduces to a number past what
    /// the value parameter's type holds, as places past what `Size` holds.
    /// </summary>
    public const string SizePastItsType = "E0826";

    /// <summary>
    /// tests/cktest/match_on_a_data_type_names_its_variants_never_a_catch_all.cktest: an arm on a closed type, a data
    /// type, that names no variant, as `_` or a binding of the whole value, where the arms name each variant.
    /// </summary>
    public const string ClosedDataCatchAll = "E0827";

    /// <summary>
    /// tests/cktest/an_alias_of_a_type_parameter_refuses.cktest: an alias that declares a type parameter, as `T` of
    /// `type Pair&lt;T&gt; = List&lt;T, size: 2&gt;`, which is not delivered: an alias takes value parameters alone so
    /// far.
    /// </summary>
    public const string TypeParameterOfAlias = "E0843";

    /// <summary>
    /// tests/cktest/a_call_statement_of_a_value_refuses.cktest: a call written as a statement, `f(x);` or `xs.clear(2);`,
    /// that answers anything but Unit, which would drop its value, unless it is the write of the name its region limits
    /// its writes to.
    /// </summary>
    public const string CallStatementDropsValue = "E0863";

    /// <summary>
    /// tests/cktest/a_size_that_falls_below_zero_refuses.cktest: a subtraction a size takes, as `64 - n`, where what it
    /// takes away is more than what it takes it from, at the instance that makes it or where it is written.
    /// </summary>
    public const string SizeBelowZero = "E0865";

    /// <summary>tests/cktest/a_size_that_divides_refuses.cktest: a size a type takes written with `/`: sizes have no division.</summary>
    public const string SizeDivision = "E0866";

    /// <summary>
    /// tests/cktest/list_clear_given_by_an_impl_reads_the_slot.cktest: a method no impl gives the receiver's type, as
    /// `rows[0].clear()` where the read of the slot answers an Option, or none gives at the arity the call has, as
    /// `xs.clear(1, 2)`: tests/cktest/a_method_called_at_an_arity_it_lacks_refuses.cktest; and
    /// tests/cktest/hir_symbols_trait_path_names_no_method_refuses.cktest and tests/cktest/hir_symbols_method_nothing_declares_refuses.cktest: a method the trait a path names, or no trait, declares.
    /// </summary>
    public const string NoMethod = "E0846";

    /// <summary>
    /// tests/cktest/a_guard_names_traits_never_a_data_type_or_a_list.cktest: a guard that names a data type, a record,
    /// a newtype or a list, as `where T is Option` or `where T is List`, where a guard names traits and a function over
    /// such a type writes it out, as `fn count(xs: List&lt;U, size: n&gt;)`.
    /// </summary>
    public const string GuardNamesValueType = "E0850";

    /// <summary>
    /// tests/cktest/a_guard_lists_floor_types_never_a_union.cktest: a guard of floor types that lists a type that is no
    /// floor type and none of what E0850 refuses, as the union `Int or Bool` in `where T is i32 or (Int or Bool)`.
    /// </summary>
    public const string GuardMemberNotFloor = "E0851";

    /// <summary>
    /// tests/cktest/an_unbound_name_refuses.cktest: a name a function reads that no `let`, parameter, function or
    /// constant of its module binds.
    /// </summary>
    public const string UnboundName = "E0852";

    /// <summary>
    /// tests/cktest/a_constant_that_reads_itself_refuses.cktest: a constant whose value reads itself, directly or
    /// through other constants, so it has no value.
    /// </summary>
    public const string ConstantCycle = "E0853";

    /// <summary>
    /// tests/cktest/a_module_path_that_names_no_constant_refuses.cktest: a path `Module::name` read as a value where
    /// the module declares no constant `name`.
    /// </summary>
    public const string NoConstant = "E0854";

    /// <summary>
    /// tests/cktest/a_constant_list_built_by_an_operator_refuses.cktest: a constant that is a list or a record whose value
    /// holds a part that is no literal and no other constant, which has no bytes to keep in static data.
    /// </summary>
    public const string ConstantNotBuilt = "E0855";

    /// <summary>
    /// tests/cktest/a_write_to_a_constant_refuses.cktest: a write whose root is a constant, which lies in read-only
    /// static data or has no place to write.
    /// </summary>
    public const string WriteToConstant = "E0856";

    /// <summary>
    /// tests/cktest/a_size_that_names_no_integer_constant_refuses.cktest: a size of a type or a `while` or `rec` bound
    /// that names a constant that is no integer known when the program is built, or a bound that is no literal and no
    /// constant. A size of a type that names no type and no constant is E0301, since it may be a misspelled type.
    /// </summary>
    public const string SizeNotConstant = "E0857";

    /// <summary>
    /// tests/cktest/a_while_bound_that_is_no_positive_int_refuses.cktest and recursion_bound_of_zero_refuses.cktest: a
    /// `while` or `rec` bound, written or named, that is no positive `Int`, so the loop could never take a pass, or the
    /// function never run a level.
    /// </summary>
    public const string BoundNotPositive = "E0904";

    /// <summary>
    /// tests/cktest/union_side_that_fits_two_sides_refuses.cktest: a `::&lt;T&gt;` of a union whose side converts into
    /// two sides of the larger union, which has no one place to put it.
    /// </summary>
    public const string UnionSideAmbiguous = "E0858";

    /// <summary>tests/cktest/actor_the_config_does_not_list_refuses.cktest: an actor the config file's `actors: [ … ]` does not name, which the Supervisor would never start.</summary>
    public const string ActorNotListed = "E0911";

    /// <summary>
    /// tests/cktest/actor_sent_a_message_it_has_no_receive_for_refuses.cktest: `Supervisor::send&lt;A&gt;(m)` where
    /// the actor A declares no `receive` for the type of m.
    /// </summary>
    public const string NoReceiveForMessage = "E0913";

    /// <summary>tests/cktest/actor_listed_twice_refuses.cktest: an actor the config file's `actors: [ … ]` names twice; an actor runs once.</summary>
    public const string ActorListedTwice = "E0914";

    /// <summary>tests/cktest/actor_function_other_than_start_and_receive_refuses.cktest: a function of an actor other than `start` and `receive`.</summary>
    public const string ActorFunction = "E0915";

    /// <summary>
    /// tests/cktest/actor_receive_without_its_message_type_refuses.cktest: a `receive` that does not write its message's
    /// type and its slots as `receive&lt;M, N&gt;`.
    /// </summary>
    public const string ReceiveTakes = "E0916";

    /// <summary>
    /// tests/cktest/floor_repeat_takes_a_function_by_its_name_refuses.cktest: `Floor::repeat` passed a lambda, where it
    /// calls a function named by its name round after round.
    /// </summary>
    public const string RepeatRound = "E0917";

    /// <summary>
    /// tests/cktest/trait_called_at_a_type_with_no_impl_refuses.cktest and
    /// tests/cktest/trait_called_through_a_type_parameter_with_no_impl_refuses.cktest: a trait called by the types its
    /// path names, `Area&lt;Point&gt;::area(p)`, at types it has no impl at, written or pinned by a specialisation.
    /// </summary>
    public const string NoTraitImpl = "E0918";

    /// <summary>
    /// tests/cktest/actor_start_with_a_message_type_refuses.cktest: an actor's `start` that writes `&lt;…&gt;`, which
    /// takes no message.
    /// </summary>
    public const string StartTakes = "E0919";

    /// <summary>
    /// tests/cktest/actor_declares_start_twice_refuses.cktest and
    /// tests/cktest/actor_receives_one_message_type_twice_refuses.cktest: an actor that declares its `start` twice, or
    /// two receives of one message type, so a message would have two receives and two mailboxes.
    /// </summary>
    public const string ActorDeclaresTwice = "E0920";

    /// <summary>
    /// tests/cktest/actor_receive_takes_another_type_than_its_message_refuses.cktest: a receive whose one parameter is
    /// not written as the message type it names, as `receive&lt;Tick, 1&gt;(tock: Tock)`.
    /// </summary>
    public const string ReceiveParameter = "E0921";

    /// <summary>
    /// tests/cktest/a_type_argument_by_position_after_a_named_one_refuses.cktest: a type argument given by its position
    /// after one named by its part, as `Buffer&lt;head: 8, 4&gt;`, which says no part it goes to.
    /// </summary>
    public const string PositionAfterPart = "E0870";

    /// <summary>
    /// tests/cktest/a_part_the_type_does_not_declare_refuses.cktest: a type argument named by a part its type does not
    /// declare, as `String&lt;length: 3&gt;`.
    /// </summary>
    public const string UnknownPart = "E0871";

    /// <summary>
    /// tests/cktest/a_part_given_twice_refuses.cktest: a type argument named by a part another argument already gives,
    /// by its name or by its position; and tests/cktest/an_impl_that_leaves_out_a_field_refuses.cktest: an impl that
    /// fixes a field of its trait twice.
    /// </summary>
    public const string PartTwice = "E0872";

    /// <summary>
    /// tests/cktest/a_field_two_traits_of_a_type_declare_refuses.cktest: a part written bare that two traits of its type
    /// declare as a field, as `x` of `FooBar&lt;x: n&gt;` where `Foo` and `Bar` both declare `x`.
    /// </summary>
    public const string SharedPart = "E0874";

    /// <summary>
    /// tests/cktest/an_impl_that_leaves_out_a_field_refuses.cktest: an impl that fixes no value for a field its trait
    /// declares.
    /// </summary>
    public const string FieldNotFixed = "E0875";

    /// <summary>
    /// tests/cktest/a_trait_field_a_parameter_constrains_refuses.cktest: a call that passes a value whose type's impl
    /// fixes a field of its trait at another value than the parameter's type names, as `Foo&lt;bar: 4&gt;` given a type
    /// whose `bar` is 3.
    /// </summary>
    public const string FieldMismatch = "E0876";

    /// <summary>
    /// tests/cktest/a_trait_as_the_type_of_a_let_refuses.cktest: a trait where a value's type stands other than a
    /// parameter's, as `let x: Foo`, which would need a table of its methods, and a parameter's type that names a trait
    /// of more than one type parameter.
    /// </summary>
    public const string TraitAsType = "E0877";

    /// <summary>
    /// tests/cktest/a_trait_field_in_an_impl_head_refuses.cktest: a part that names a field of a trait in the head of an
    /// impl, as `impl Bar&lt;Point&lt;bar: 3&gt;&gt;`: the head is read before any impl is held, so a field set there is
    /// not delivered yet.
    /// </summary>
    public const string FieldSet = "E0878";

    /// <summary>
    /// tests/cktest/an_impl_that_names_no_trait_refuses.cktest: an impl whose head names no trait: a name that is no
    /// trait, or a type that is no named type, as `impl Fn(Int) -&gt; Int { }`.
    /// </summary>
    public const string ImplOfNoTrait = "E0879";

    /// <summary>
    /// tests/cktest/a_trait_parameter_takes_no_positional_argument_refuses.cktest: a parameter's type that
    /// names a trait and gives it an argument by its position, as `Foo&lt;Point, bar: b&gt;`, whose meaning is not decided.
    /// </summary>
    public const string TraitByPosition = "E0880";

    /// <summary>
    /// tests/cktest/a_value_parameter_by_position_in_a_parameter_type_refuses.cktest: a value parameter given by its
    /// position where the type is not set, as `List&lt;T, 3&gt;` of a parameter's type; and
    /// tests/cktest/a_value_parameter_by_position_of_two_refuses.cktest: one given by its position of a type that takes
    /// two, as `Buffer&lt;8, 4&gt;` of a `let`'s type.
    /// </summary>
    public const string ValueByPosition = "E1001";

    /// <summary>
    /// tests/cktest/a_function_that_declares_a_value_its_parameters_bind_refuses.cktest: a parameter a function's
    /// `&lt;…&gt;` declares that a parameter's type names where it stands alone, as `T` and `n` of
    /// `fn slots&lt;T, n: Size&gt;(c: List&lt;T, size: n&gt;)`, which the parameter binds.
    /// </summary>
    public const string BoundTwice = "E1002";

    /// <summary>
    /// tests/cktest/a_name_new_inside_a_size_operation_refuses.cktest: a name that names nothing yet inside an
    /// operation a parameter's type or an impl's head gives a part, as `n` of `List&lt;T, size: n + 1&gt;`: a type that
    /// reads binds a name only where it stands alone, and solves no equation.
    /// </summary>
    public const string BindsInOperation = "E1003";

    /// <summary>
    /// tests/cktest/a_type_parameter_by_name_refuses.cktest: a type parameter given by its name, as `T` of
    /// `List&lt;T: Int, size: 3&gt;`: a type parameter is given by its position, and only a value parameter is named.
    /// </summary>
    public const string TypeParameterByName = "E1004";

    /// <summary>
    /// tests/cktest/a_guard_of_a_name_no_parameter_binds_refuses.cktest: a guard of a name no parameter's type and no
    /// impl's head names, as `U` of `fn f(x: T) where U is i32`: a pattern defines a name, and a guard only guards it.
    /// </summary>
    public const string GuardOfNothing = "E1005";

    /// <summary>
    /// tests/cktest/a_generic_function_passed_with_nothing_to_pin_refuses.cktest: a generic function passed by its
    /// name whose type parameter the types it is passed at pin nowhere, as `A` of `fn make(x: Int) -&gt; A`
    /// passed as `Fn(Int) -&gt; U`: nothing says what it stands for.
    /// </summary>
    public const string PassedUnpinned = "E1006";

    /// <summary>
    /// tests/cktest/a_star_inside_a_derive_list_refuses.cktest: a `*` inside a `derive(…)` list, as `derive( * )`, and
    /// tests/cktest/a_star_beside_a_trait_in_a_derive_list_refuses.cktest, as `derive(*, Add)`: every trait is
    /// `derive(*)`, one token written whole.
    /// </summary>
    public const string DeriveStar = "E1007";

    /// <summary>
    /// tests/cktest/derive_on_a_machine_leaf_refuses.cktest: a `derive` after a machine leaf, `newtype i8 { … }`;
    /// tests/cktest/derive_on_a_stored_newtype_refuses.cktest, after a stored newtype, `newtype List&lt;T, size:
    /// Size&gt;`; and tests/cktest/derive_on_an_alias_refuses.cktest, after an alias, `type Size = Int`: none is a
    /// newtype over a representation to inherit from.
    /// </summary>
    public const string DeriveWithoutRepresentation = "E1008";

    /// <summary>tests/cktest/a_derive_of_a_name_that_is_no_trait_refuses.cktest: a name in a `derive(…)` list that is no trait.</summary>
    public const string DeriveOfNoTrait = "E1009";

    /// <summary>
    /// tests/cktest/deriving_a_trait_the_representation_lacks_refuses.cktest: a trait in a `derive(…)` list the
    /// newtype's representation has no impl of, its own or one it inherits.
    /// </summary>
    public const string DeriveUnheld = "E1010";

    /// <summary>
    /// tests/cktest/an_own_impl_beside_a_derive_of_its_trait_refuses.cktest: a trait a newtype both derives and declares
    /// an impl of, and tests/cktest/derive_every_beside_an_own_impl_refuses.cktest, a `derive(*)` beside an impl of a
    /// trait the representation has: one source answers each trait.
    /// </summary>
    public const string DeriveBesideImpl = "E1011";

    /// <summary>tests/cktest/a_trait_named_twice_in_a_derive_refuses.cktest: a trait a `derive(…)` list names twice.</summary>
    public const string DeriveTwice = "E1012";

    /// <summary>
    /// tests/cktest/a_newtype_that_derives_no_widen_does_not_widen_refuses.cktest: a `::&lt;T&gt;` between two instances
    /// of a newtype that derives no `Widen`, whose representation widens through a `widen`.
    /// </summary>
    public const string WidenUnderived = "E1013";

    /// <summary>
    /// tests/cktest/a_trait_field_of_a_type_with_no_impl_refuses.cktest: a parameter's type that reads a field of a trait
    /// of a type that holds no type parameter and has no impl of the trait, as `Box&lt;Bool, bar: b&gt;` where only
    /// `Box&lt;Int&gt;` implements it, and a type that sets one, as a result's `Box&lt;Bool, bar: 4&gt;`.
    /// </summary>
    public const string FieldOfNoImpl = "E0881";

    /// <summary>
    /// tests/cktest/a_trait_field_its_impl_fixes_refuses.cktest: a type that sets a field of a trait its impl fixes at a
    /// value of its own to another value, as `Point&lt;bar: 4&gt;` where `impl Foo&lt;Point&gt; { bar: 3 }`, written so
    /// or made by an instance, as `shorten&lt;Point, 2&gt;` makes `C&lt;size: n&gt;` of a Point.
    /// </summary>
    public const string FieldFixed = "E0882";

    /// <summary>
    /// tests/cktest/a_call_naming_type_arguments_wrongly_refuses.cktest: a method call on a value that names type
    /// arguments, as `x.pick&lt;2&gt;()`, where the traits that declare a method of that name declare other type
    /// parameters, of another name, kind or place, so the arguments mean nothing until the receiver's type picks one.
    /// </summary>
    public const string MethodArgumentsDisagree = "E0883";

    /// <summary>
    /// tests/cktest/await_outside_a_receive_refuses.cktest: an `await` outside the body of an actor's receive, whose
    /// slot alone holds a frame that waits.
    /// </summary>
    public const string AwaitOutsideReceive = "E0922";

    /// <summary>
    /// tests/cktest/await_of_no_send_refuses.cktest: an `await` of anything but a send to an actor, a call that resolves
    /// to the Supervisor's `send&lt;A&gt;(m)`, whose answer alone fills the slot it waits on.
    /// </summary>
    public const string AwaitTakesSend = "E0923";

    /// <summary>
    /// tests/cktest/await_of_a_receive_that_answers_unit_refuses.cktest: an `await` of a send whose receive answers Unit,
    /// which is fire and forget, so no call awaits it.
    /// </summary>
    public const string AwaitOfFireAndForget = "E0924";

    /// <summary>
    /// tests/cktest/send_to_a_receive_that_answers_refuses.cktest: a send that is not awaited to a receive that answers
    /// a value, which only an await takes.
    /// </summary>
    public const string SendToAnsweringReceive = "E0925";

    /// <summary>
    /// tests/cktest/effect_config_lists_an_effect_twice_refuses.cktest: an effect the config file's `effects: [ … ]`
    /// names twice, choosing its provider twice.
    /// </summary>
    public const string EffectListedTwice = "E0926";

    /// <summary>
    /// tests/cktest/config_holds_data_alone_refuses.cktest: a part of a config file's value that is no data: no record,
    /// list, variant by its name or literal.
    /// </summary>
    public const string ConfigNotData = "E0927";

    /// <summary>
    /// tests/cktest/an_impl_of_widen_names_the_part_that_widens_refuses.cktest: an impl of the stdlib's `Widen` whose head
    /// names no one part that widens by a type parameter of its own, as `Widen&lt;Gauge&lt;s&gt;&gt;`, or whose `widen`
    /// declares no value parameter of that part's kind, or answers more than T with that part set to it.
    /// </summary>
    public const string WidenImpl = "E0884";

    /// <summary>
    /// tests/cktest/a_bound_compares_value_parameters_alone_refuses.cktest: a bound of a `where`, `q - p <= 18`, that
    /// names anything but a value parameter or a number, compares by any glyph but `<`, `<=`, `>`, `>=`, `==` and `!=`,
    /// or stands on a trait, an impl or an arm, so the size arithmetic cannot decide it for an instance.
    /// </summary>
    public const string BoundForm = "E0885";

    /// <summary>
    /// tests/cktest/decimal_into_fewer_places_or_past_its_units_refuses.cktest,
    /// tests/cktest/a_bound_compares_value_parameters_alone_refuses.cktest and
    /// tests/cktest/a_trait_methods_bound_holds_for_every_impl_refuses.cktest: an instance of a function whose value
    /// parameters do not hold a bound its `where` states, or the `where` of the trait method it answers, refused where
    /// the call or the conversion that makes it is written.
    /// </summary>
    public const string BoundUnmet = "E0886";

    /// <summary>
    /// tests/cktest/mut_match_on_no_slot_refuses.cktest: a `mut match` whose subject is no slot `xs[i]` of a list a write
    /// may write, such as a name or a slot of the list a call answers.
    /// </summary>
    public const string MutMatchNoSlot = "E0928";

    /// <summary>
    /// tests/cktest/mut_match_arm_of_no_slot_refuses.cktest: an arm of a `mut match` that neither binds the filled slot
    /// whole, `Some(slot)`, nor takes the empty one, `None`, or that tests a type with `where`.
    /// </summary>
    public const string MutMatchArm = "E0929";

    /// <summary>
    /// tests/cktest/an_impl_of_literal_that_is_no_door_refuses.cktest: an impl of the stdlib's `Literal` whose head names
    /// no newtype, or whose `from` declares a type parameter of its own, takes no integer, or answers no union of the
    /// newtype and its errors.
    /// </summary>
    public const string DoorImpl = "E0930";

    /// <summary>
    /// tests/cktest/a_doorless_newtype_takes_a_literal_only_by_coercion_inside.cktest: an integer literal where a
    /// newtype of another package is expected, which names no door for it to go through.
    /// </summary>
    public const string LiteralWithoutDoor = "E0931";

    /// <summary>
    /// tests/cktest/a_literal_its_door_refuses_is_refused_at_the_literal.cktest: a literal whose door, run while compiling,
    /// answers one of its errors, raises, or cannot run.
    /// </summary>
    public const string DoorRefused = "E0932";

    /// <summary>
    /// tests/cktest/is_type_on_the_left_refuses.cktest, tests/cktest/trait_guard_and_with_or_refuses.cktest and
    /// tests/cktest/trait_generic_impl_blanket_refuses.cktest: a form the language has and the compiler does not
    /// deliver yet, refused where it is written: a type on the left of `is`, a guard that mixes `and` with `or`, a
    /// blanket impl, a trait that composes another, a qualified effect in a row, an operator written in a program.
    /// Nothing is accepted in its place; the code goes when the form is delivered.
    /// </summary>
    public const string NotDelivered = "E0933";

    /// <summary>tests/cktest/a_call_of_a_constant_refuses.cktest: a call through a name that is no function.</summary>
    public const string NotAFunction = "E0934";

    /// <summary>tests/cktest/match_braceless_write_answers_no_value_refuses.cktest: a block that must answer a value, a function's body or an arm's, and ends with a statement.</summary>
    public const string BlockWithoutValue = "E0935";

    /// <summary>tests/cktest/a_for_body_ends_with_no_expression_refuses.cktest: a block whose value is unused, a loop body or a branch, that ends with an expression.</summary>
    public const string BlockHasValue = "E0936";

    /// <summary>tests/cktest/an_arm_where_tests_one_parameter_refuses.cktest: an arm's `where` that tests more than one type parameter.</summary>
    public const string ArmGuardParameters = "E0937";

    /// <summary>tests/cktest/hir_prints_every_kind_of_item.cktest: a provider module that declares no function for an operation of the effect it provides.</summary>
    public const string ProviderMissesOperation = "E0938";

    /// <summary>tests/cktest/trait_impl_writes_a_method_its_trait_lacks_refuses.cktest: an impl that writes a method its trait does not declare.</summary>
    public const string ImplExtraMethod = "E0939";

    /// <summary>tests/cktest/trait_impl_missing_a_method_refuses.cktest: an impl that writes a method its trait declares not once, but never or several times.</summary>
    public const string ImplMethodCount = "E0940";

    /// <summary>tests/cktest/trait_impl_signature_must_match.cktest: an impl's method whose types are not its trait's, with the impl's type arguments in place of the trait's parameters.</summary>
    public const string ImplMethodSignature = "E0941";

    /// <summary>tests/cktest/lambda_stored_in_a_let_refuses.cktest, tests/cktest/lambda_fn_parameter_stored_in_a_let_refuses.cktest and tests/cktest/fn_stored_in_a_let_refuses.cktest: a lambda, a function or a parameter of type `Fn(…) -> …` stored in a `let`, which is passed straight into a call and never stored.</summary>
    public const string FnStored = "E0942";

    /// <summary>tests/cktest/operator_body_calls_no_trait_method_refuses.cktest: an operator of the stdlib whose body does not call the method of the trait it names.</summary>
    public const string OperatorBodyNoCall = "E0943";

    /// <summary>tests/cktest/mut_with_writes_into_a_place_refuses.cktest: a `mut … with` whose target is no name, field or list slot.</summary>
    public const string WriteNotAPlace = "E0944";

    /// <summary>tests/cktest/trait_method_with_a_body_refuses.cktest: a trait method written with a body, where a trait declares signatures alone.</summary>
    public const string TraitMethodBody = "E0945";

    /// <summary>tests/cktest/trait_generic_impl_guarded_refuses.cktest: an impl that takes a `where`.</summary>
    public const string ImplWhere = "E0946";

    /// <summary>tests/cktest/fn_without_a_body_refuses.cktest: a function of a program written without a body, which only a header or a Floor leaf declares.</summary>
    public const string FnWithoutBody = "E0947";

    /// <summary>tests/cktest/variant_of_two_type_parameters_writes_its_fields_refuses.cktest: a variant written `Both<A, B>` with several type parameters, whose fields are written out.</summary>
    public const string VariantFieldsUnwritten = "E0948";

    /// <summary>tests/cktest/an_alias_shows_its_root_in_a_refusal_and_alone_in_a_help.cktest: a variant built or matched by parentheses that is not written `Some<T>`, the form of one value.</summary>
    public const string VariantNoOneValue = "E0949";

    /// <summary>tests/cktest/record_literal_missing_field_refuses.cktest and tests/cktest/data_variant_writes_every_field.cktest: a record literal that leaves out a field its record declares.</summary>
    public const string RecordFieldMissing = "E0950";

    /// <summary>tests/cktest/hir_leaf_attribute_is_a_literal.cktest: an attribute of a Floor leaf that is no integer or Bool literal, or a leaf missing one it needs.</summary>
    public const string LeafAttribute = "E0951";

    /// <summary>tests/cktest/trait_call_without_an_argument_refuses.cktest: a call `Trait::method()` of no arguments, which takes its impl from the first.</summary>
    public const string TraitCallWithoutImpl = "E0952";

    /// <summary>tests/cktest/match_underscore_is_never_read.cktest: a read of `_`, which binds a value no code reads.</summary>
    public const string UnderscoreRead = "E0953";

    /// <summary>tests/cktest/bool_not_of_a_type_test_refuses.cktest: a type test negated by an operator, where `not` after `is` negates it.</summary>
    public const string TypeTestNegated = "E0954";

    /// <summary>tests/cktest/path_to_a_type_is_no_coercion.cktest and tests/cktest/type_arguments_sit_on_the_name.cktest: a path to a type used as a coercion, or a coercion `::<T>` of a path whose type arguments belong on its name.</summary>
    public const string PathCoercion = "E0955";

    /// <summary>tests/cktest/trait_guard_method_without_t_first_refuses.cktest: a method called on a guarded type parameter whose trait declares it without the trait's type parameter first.</summary>
    public const string GuardMethodShape = "E0956";

    /// <summary>tests/cktest/generic_fn_method_on_bare_type_refuses.cktest and tests/cktest/trait_guard_method_not_given_refuses.cktest: an operator, a field or a method read on a type parameter whose guard gives none of it.</summary>
    public const string ParameterLacks = "E0957";

    /// <summary>tests/cktest/generic_guard_and_joins_traits_alone_refuses.cktest: a guard that joins floor types with `and`, where `or` lists the types a parameter may take.</summary>
    public const string GuardAndOfFloorTypes = "E0958";

    /// <summary>tests/cktest/generic_guard_member_listed_twice_refuses.cktest: a guard that lists a type or a trait twice.</summary>
    public const string GuardMemberTwice = "E0959";

    /// <summary>tests/cktest/generic_guard_twice_refuses.cktest: a type parameter guarded twice by one `where`.</summary>
    public const string GuardTwice = "E0960";

    /// <summary>tests/cktest/record_literal_field_named_twice_refuses.cktest, tests/cktest/data_pattern_field_named_twice_refuses.cktest and tests/cktest/config_writes_a_field_twice_refuses.cktest: a record literal that writes, or a pattern that binds, one field twice.</summary>
    public const string FieldTwice = "E0961";

    /// <summary>tests/cktest/operator_names_no_trait_refuses.cktest: an operator's `trait:` that names a trait no stdlib unit declares.</summary>
    public const string OperatorTraitUnknown = "E0962";

    /// <summary>tests/cktest/effect_declares_no_operation_refuses.cktest: a path `Effect::name` that names no operation of the effect.</summary>
    public const string NoOperation = "E0963";

    /// <summary>tests/cktest/module_path_names_nothing.cktest: a path `Module::name` that names no function of the module.</summary>
    public const string NoFunction = "E0964";

    /// <summary>tests/cktest/effect_provider_signature_must_match.cktest: a provider's function whose types are not its operation's.</summary>
    public const string ProviderSignature = "E0965";

    /// <summary>
    /// a state the compiler should never reach: any exception a phase throws that is no refusal. No cktest reaches it,
    /// since a defect fails every test run; its message names the exception and its help is the stack trace.
    /// </summary>
    public const string CompilerDefect = "E0966";

    /// <summary>
    /// a wrong command line: an unknown verb, a missing or unknown option, or a path that is neither a directory nor a
    /// `.cktest` file. Only the CLI reports it, before any compile.
    /// </summary>
    public const string Usage = "E0967";

    /// <summary>
    /// the `--stdlib` path is not a directory. No cktest reaches it, since a test reads its stdlib in memory.
    /// </summary>
    public const string StdlibNotFound = "E0968";

    /// <summary>
    /// a stdlib with no unit of `mod Operators` or of `mod Types`, which every compile needs. No cktest reaches it: a
    /// `/stdlib/` page replaces a unit and never removes one.
    /// </summary>
    public const string StdlibUnitMissing = "E0969";

    /// <summary>
    /// a project path that is not a directory. No cktest reaches it, since a test holds its project in memory.
    /// </summary>
    public const string ProjectNotFound = "E0970";

    /// <summary>
    /// a project directory with no `project.ck`. No cktest reaches it, since a test always writes one.
    /// </summary>
    public const string ProjectManifestMissing = "E0971";

    /// <summary>
    /// a project with no `fn main` in `mod Main`, which a build or a run starts from. No cktest pins it: a refusal line
    /// needs a place in a source file.
    /// </summary>
    public const string ProjectEntryMissing = "E0972";

    /// <summary>
    /// the crt that ships beside ckc is not there. No cktest reaches it: the compiler tests never link.
    /// </summary>
    public const string CrtMissing = "E0973";

    /// <summary>
    /// the assembler or the linker could not be started, as when it is not installed. No cktest reaches it.
    /// </summary>
    public const string ToolNotStarted = "E0974";

    /// <summary>
    /// the assembler or the linker ran and exited with a failure, which its own message explains. No cktest reaches it.
    /// </summary>
    public const string ToolFailed = "E0975";

    /// <summary>
    /// a file or a directory that could not be read, as an IO error says. No cktest reaches it.
    /// </summary>
    public const string Unreadable = "E0976";

    /// <summary>
    /// a compiler test whose program holds more than one `test fn`, where the lines of a test speak of one run. No
    /// cktest reaches it, since it fails the test itself.
    /// </summary>
    public const string TestFnCount = "E0977";

    /// <summary>
    /// `ckc memory` asked for a record or a local no layout holds. No cktest reaches it: the verb is run by hand.
    /// </summary>
    public const string SubjectNotFound = "E0978";

    /// <summary>
    /// `ckc roundtrip` on a file whose tree does not print back to its exact bytes. No cktest reaches it: the gate runs
    /// the verb over the stdlib, which round-trips.
    /// </summary>
    public const string RoundTripBroken = "E0979";

    /// <summary>
    /// `ckc test` given paths that hold no project and no `.cktest` file. No cktest reaches it, since the gate always
    /// gives a test directory.
    /// </summary>
    public const string TestsNotFound = "E0980";

    /// <summary>
    /// tests/cktest/assembly_at_an_inlined_function_says_it_has_none.cktest: `ckc assembly` asked for a function, by its name or a place, the binary holds no code for: it is inlined into its callers, no run reaches it, or the project declares none of that name or at that place.
    /// </summary>
    public const string FunctionNotFound = "E0981";

    /// <summary>
    /// tests/cktest/mut_parameter_place_read_by_another_argument_refuses.cktest: a call that passes a place to a mut
    /// parameter and reads it through another argument, or passes it to a mut parameter twice.
    /// </summary>
    public const string MutArgumentShared = "E0984";

    /// <summary>
    /// tests/cktest/mut_parameter_slot_passed_refuses.cktest: a place passed to a mut parameter whose path names a list
    /// slot, `xs[i]`, which may be empty; a `mut match` binds a filled one.
    /// </summary>
    public const string MutArgumentSlot = "E0985";

    /// <summary>
    /// tests/cktest/mut_parameter_of_fn_or_unit_refuses.cktest: a mut parameter of type `Fn` or `Unit`, which no place a
    /// call lends holds.
    /// </summary>
    public const string MutParameterUnlendable = "E0986";

    /// <summary>
    /// tests/cktest/mut_parameter_function_passed_as_fn_refuses.cktest: a function with a mut parameter passed by its
    /// name as a `Fn` value, whose type has no mut parameter, so a call of it would lend no place.
    /// </summary>
    public const string MutParameterAsFn = "E0987";

    /// <summary>
    /// tests/cktest/pipe_step_taking_no_side_refuses.cktest: a step of a pipe whose parameter names none of the sides
    /// coming down, so it would never run.
    /// </summary>
    public const string PipeStepTakesNoSide = "E0988";

    /// <summary>
    /// tests/cktest/pipe_step_naming_a_side_not_coming_in_refuses.cktest: a step of a pipe whose parameter names a side
    /// that does not come down the chain, so the parameter is wider than what reaches it.
    /// </summary>
    public const string PipeStepTakesAbsentSide = "E0989";

    /// <summary>
    /// tests/cktest/pipe_step_generic_refuses.cktest: a step of a pipe that is a generic function, whose parameter names
    /// no side to take.
    /// </summary>
    public const string PipeStepGeneric = "E0990";

    /// <summary>
    /// tests/cktest/pipe_step_of_zero_or_several_parameters_refuses.cktest: a step of a pipe, a function or a lambda,
    /// that takes no parameter or more than one: a step takes the one value coming down.
    /// </summary>
    public const string PipeStepArity = "E0991";

    /// <summary>
    /// tests/cktest/pipe_lambda_step_without_a_type_refuses.cktest: a lambda step whose parameter writes no type, which
    /// is what picks the side it takes.
    /// </summary>
    public const string PipeLambdaUntyped = "E0992";

    /// <summary>
    /// tests/cktest/pipe_step_written_as_a_call_refuses.cktest: a step of a pipe written as a call, `|&gt; scale(2)`:
    /// the pipe has no partial application.
    /// </summary>
    public const string PipeStepCall = "E0993";

    /// <summary>
    /// tests/cktest/a_state_field_that_calls_more_than_a_literal_refuses.cktest: a field of state whose value calls
    /// anything but a method of a stdlib impl whose body is one literal value, which has no bytes to keep in static
    /// data.
    /// </summary>
    public const string StateCallNotLiteral = "E0994";

    /// <summary>
    /// tests/cktest/pipe_mut_step_taking_several_sides_of_more_refuses.cktest: a pipe's first step whose mut parameter
    /// takes several sides of a union of more, which do not lie in the chain's first value as a value of the smaller
    /// union, so no place holds what the step would write.
    /// </summary>
    public const string PipeMutSidesApart = "E0995";

    /// <summary>
    /// tests/cktest/a_marked_literal_no_claim_owns_refuses.cktest: a marked literal, as `12#`, whose marker no claim of
    /// the stdlib's `Literal` owns.
    /// </summary>
    public const string MarkerUnclaimed = "E0998";

    /// <summary>
    /// tests/cktest/a_marker_claimed_twice_refuses.cktest: a claim of the stdlib's `Literal` on a marker an earlier claim
    /// owns: a marker has one owner.
    /// </summary>
    public const string MarkerClaimedTwice = "E0999";

    /// <summary>
    /// tests/cktest/a_claim_on_a_marker_no_literal_is_written_with_refuses.cktest: a claim of the stdlib's `Literal` on a
    /// marker the lexer never reads after a literal's digits, as `"x+"`, whose `+` is an operator's glyph.
    /// </summary>
    public const string MarkerUnwritable = "E1000";

    /// <summary>
    /// tests/cktest/a_fractional_body_where_its_claim_takes_an_integer_refuses.cktest: a marked literal whose body writes
    /// a fraction, as `12.5%`, where the `from` of the claim that owns its marker takes an integer.
    /// </summary>
    public const string BodyUntaken = "E1014";

    /// <summary>
    /// tests/cktest/a_name_that_is_a_claimed_word_and_digits_refuses.cktest: a name declared as a word a prefix claim
    /// owns glued to digits, as `EUR2` while `EUR` is claimed: a claimed word is a marker, never part of a name.
    /// </summary>
    public const string NameOfAMarker = "E1015";

    /// <summary>
    /// tests/cktest/a_marked_literal_with_a_hex_or_binary_body_refuses.cktest: a marked literal whose body is written in
    /// hex or binary, as `$0x1F` or `0b101%`: a marked literal's body is decimal digits.
    /// </summary>
    public const string MarkedBodyNotDecimal = "E1016";

    /// <summary>
    /// tests/cktest/web_verb_with_a_slot_count_refuses.cktest: a web actor's verb that writes `&lt;…&gt;`, as
    /// `get&lt;Request, 4&gt;`: a verb is bare and takes its requests in one slot.
    /// </summary>
    public const string VerbTakes = "E1017";

    /// <summary>
    /// tests/cktest/web_verb_taking_no_request_refuses.cktest: a web actor's verb whose parameters are not one
    /// `Request`, the request it answers.
    /// </summary>
    public const string VerbParameter = "E1018";

    /// <summary>
    /// tests/cktest/web_verb_answering_a_value_refuses.cktest: a web actor's verb that answers a value other than Unit,
    /// where it answers its request with a response it sends.
    /// </summary>
    public const string VerbAnswers = "E1019";

    /// <summary>
    /// tests/cktest/web_verb_of_an_actor_with_no_path_refuses.cktest: an actor that answers `get` but holds no field
    /// `path`, so no request is routed to it.
    /// </summary>
    public const string VerbWithoutPath = "E1020";

    /// <summary>
    /// tests/cktest/web_path_that_is_no_string_refuses.cktest: a web actor's `path` of a type other than `String`, which
    /// a request's path is compared with.
    /// </summary>
    public const string PathNotString = "E1021";

    /// <summary>
    /// `ckc serve` or a compiler test's `# http` on a project whose config writes no `port`, which the host listens on.
    /// No cktest pins it: a refusal line needs a place in a source file.
    /// </summary>
    public const string ServesNoPort = "E1022";

    /// <summary>
    /// The host of `ckc serve` or of a compiler test's `# http` could not listen on its port or start the program. No
    /// cktest reaches it.
    /// </summary>
    public const string HostNotStarted = "E1023";

    /// <summary>
    /// tests/cktest/a_leaf_of_the_kernel_of_six_values_refuses.cktest: a call of a Floor leaf of the kernel that passes
    /// more values than the crt's `ck_syscall` takes in registers after the syscall's number.
    /// </summary>
    public const string SyscallPastRegisters = "E1024";

    /// <summary>
    /// tests/cktest/attributes_of_no_kernel_leaf_refuse.cktest: attributes after the name of a function or a distinct
    /// type that is no item of the kernel: a function with a body, or a function or a distinct type outside Floor.
    /// </summary>
    public const string AttributesOfNoKernelItem = "E1025";

    /// <summary>
    /// tests/cktest/a_kernel_attribute_written_wrong_refuses.cktest and
    /// tests/cktest/a_kernel_leaf_past_any_syscall_number_refuses.cktest: an item of the kernel whose attributes are
    /// not its one attribute: a leaf's `syscall`, an integer literal that fits a syscall's number, or a distinct type's
    /// `terminated: true`.
    /// </summary>
    public const string KernelAttribute = "E1026";

    /// <summary>
    /// tests/cktest/a_kernel_leaf_answering_no_result_or_errno_refuses.cktest: a Floor leaf of the kernel whose answer
    /// is no union of two sides, a value in a word or Unit, and a record of one Int field, the kernel's error number.
    /// </summary>
    public const string KernelAnswer = "E1027";

    /// <summary>
    /// tests/cktest/a_kernel_leaf_taking_what_the_kernel_cannot_refuses.cktest: a parameter of a Floor leaf of the
    /// kernel the kernel cannot be passed: a list of other than bytes or records, a second mut parameter, a mut value in
    /// a word, or a path that is no list of bytes or is mut.
    /// </summary>
    public const string KernelParameter = "E1028";
}
