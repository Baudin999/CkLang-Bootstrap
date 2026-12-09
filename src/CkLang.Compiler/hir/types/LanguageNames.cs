namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// The names the stdlib gives the types the language itself needs: `Int`, the type an integer literal takes, `Bool`,
/// the type of a condition, `Char`, the type of a char literal, `byte`, the element of a string and of a string
/// literal, and `Unit`, the type of one value. They are the only place those names are written. The checker's
/// `LanguageItems` finds the types they name.
/// </summary>
public static class LanguageNames
{
    public const string Int = "Int";
    public const string Bool = "Bool";
    public const string Char = "Char";
    public const string Byte = "byte";
    public const string Unit = "Unit";

    /// <summary>The names a stdlib must declare, each as an alias or a leaf.</summary>
    public static readonly IReadOnlyList<string> All = [Int, Bool, Char, Byte, Unit];

    /// <summary>
    /// `Option`, the data type a read of a slot and an await answer, which a stdlib must declare as
    /// `data Option&lt;T&gt; { | Some&lt;T&gt; | None }`.
    /// </summary>
    public const string Option = "Option";

    /// <summary>
    /// `Widen`, the trait by which a type says how its value is kept in another instance of itself that differs in a
    /// number no part holds, which a `::&lt;T&gt;` calls.
    /// </summary>
    public const string Widen = "Widen";

    /// <summary>
    /// `Literal`, the trait by which a newtype names its door: the `from` a literal written where the newtype is
    /// expected goes through, which the compiler runs while compiling.
    /// </summary>
    public const string Literal = "Literal";
}
