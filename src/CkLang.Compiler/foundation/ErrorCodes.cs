namespace CkLang.Compiler.Foundation;

/// <summary>The error codes the book names. An error the book does not name has no code yet.</summary>
public static class ErrorCodes
{
    /// <summary>docs/05-control.md: a `while` without its `&lt;N&gt;` bound.</summary>
    public const string UnboundedWhile = "E0123";

    /// <summary>docs/06-operators.md: two operators of one precedence in a row, which do not associate.</summary>
    public const string SamePrecedenceChain = "E0146";

    /// <summary>docs/07-traits.md: a second impl for a key another impl already holds.</summary>
    public const string DuplicateImpl = "E0709";

    /// <summary>docs/07-traits.md: a `composes` clause naming a trait no unit declares.</summary>
    public const string UnknownComposedTrait = "E0753";

    /// <summary>docs/03-types.md: a type that names nothing.</summary>
    public const string UnknownType = "E0301";

    /// <summary>docs/03-types.md: a value of one type where a conversion into another is refused.</summary>
    public const string Mismatch = "E0702";

    /// <summary>docs/03-types.md: a value that measures more than its declared size bound.</summary>
    public const string OverMeasure = "E0715";

    /// <summary>docs/03-types.md: an index the compiler knows, below zero or at or past the capacity.</summary>
    public const string IndexOutsideBound = "E0756";

    /// <summary>docs/03-types.md: a value the compiler knows that its target type does not hold.</summary>
    public const string KnownValueDoesNotFit = "E0764";
}
