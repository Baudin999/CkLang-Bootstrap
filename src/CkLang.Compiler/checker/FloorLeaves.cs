namespace CkLang.Compiler.Checker;

/// <summary>
/// The one table of the Floor leaves the compiler itself folds or lowers. Which leaf an operator reaches is the
/// stdlib's answer; what a leaf does is the compiler's: its fold here, and its IR in lowering, keyed by the same entry.
/// </summary>
public static class FloorLeaves
{
    private const string AddName = "iadd";
    private const string SignedLessName = "slt";
    private const string UnsignedLessName = "ult";

    /// <summary>`Floor::iadd`, the sign-blind integer sum.</summary>
    public static FloorLeaf Add { get; } = new(AddName, (left, right) => left + right);

    /// <summary>`Floor::slt`, the signed `&lt;`.</summary>
    public static FloorLeaf SignedLess { get; } = new(SignedLessName, null);

    /// <summary>`Floor::ult`, the unsigned `&lt;`.</summary>
    public static FloorLeaf UnsignedLess { get; } = new(UnsignedLessName, null);

    private static readonly IReadOnlyList<FloorLeaf> Known = [Add, SignedLess, UnsignedLess];

    /// <summary>The table's entry for a leaf the stdlib names, or a leaf this compiler neither folds nor lowers.</summary>
    public static FloorLeaf Named(string name) => Known.FirstOrDefault(leaf => leaf.Name == name) ?? new FloorLeaf(name, null);
}
