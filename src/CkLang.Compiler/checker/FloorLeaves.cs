namespace CkLang.Compiler.Checker;

/// <summary>
/// The Floor leaves the compiler itself folds or lowers, by the names Floor.ckh gives them. Which leaf an operator
/// reaches is the stdlib's answer; what a leaf does is the compiler's.
/// </summary>
public static class FloorLeaves
{
    /// <summary>`Floor::iadd`, the sign-blind integer sum.</summary>
    public const string Add = "iadd";

    /// <summary>`Floor::slt`, the signed `&lt;`.</summary>
    public const string SignedLess = "slt";

    /// <summary>`Floor::ult`, the unsigned `&lt;`.</summary>
    public const string UnsignedLess = "ult";
}
