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

    /// <summary>The data type a read of a slot and an await answer.</summary>
    public const string Option = "Option";

    /// <summary>
    /// The names of the types the language answers with, which a stdlib may leave out: the checker refuses each where
    /// the program needs it.
    /// </summary>
    public static readonly IReadOnlyList<string> Answered = [Option];
}
