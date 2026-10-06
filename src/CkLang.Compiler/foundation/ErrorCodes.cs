namespace CkLang.Compiler.Foundation;

/// <summary>The error codes the examples pin. An error no example pins has no code yet.</summary>
public static class ErrorCodes
{
    /// <summary>tests/cktest_parked/unbounded_while.cktest: a `while` without its `&lt;N&gt;` bound.</summary>
    public const string UnboundedWhile = "E0123";

    /// <summary>tests/cktest/assoc.cktest: two operators of one precedence in a row, which do not associate.</summary>
    public const string SamePrecedenceChain = "E0146";

    /// <summary>tests/cktest_parked/coherence.cktest: a second impl for a key another impl already holds.</summary>
    public const string DuplicateImpl = "E0709";

    /// <summary>A `composes` clause naming a trait no unit declares.</summary>
    public const string UnknownComposedTrait = "E0753";

    /// <summary>tests/cktest_parked/unknown_type_refuses_used_or_not.cktest: a type that names nothing.</summary>
    public const string UnknownType = "E0301";

    /// <summary>tests/cktest_parked/types/arity_mismatch.cktest: a call that passes another number of arguments than its callee declares.</summary>
    public const string Arity = "E0701";

    /// <summary>tests/cktest_parked/no_implicit_widening.cktest: a value of one type where a conversion into another is refused.</summary>
    public const string Mismatch = "E0702";

    /// <summary>tests/cktest_parked/capability/fn_rec_bounded_recursion_runs.cktest: a call cycle, which no function's static region survives.</summary>
    public const string Recursion = "E0901";

    /// <summary>tests/cktest/const_call_refuses.cktest: a call in a constant's value, which no function's region holds.</summary>
    public const string ConstantCall = "E0903";

    /// <summary>tests/cktest_parked/bounded_narrowing_refuses.cktest: a value that measures more than its declared size bound.</summary>
    public const string OverMeasure = "E0715";

    /// <summary>tests/cktest_parked/list_index_outside_the_bound_refuses.cktest: an index the compiler knows, below zero or at or past the capacity.</summary>
    public const string IndexOutsideBound = "E0756";

    /// <summary>tests/cktest_parked/known_value_must_fit.cktest: a value the compiler knows that its target type does not hold.</summary>
    public const string KnownValueDoesNotFit = "E0764";
}
