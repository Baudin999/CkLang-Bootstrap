namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A pass over the HIR that writes slots on its nodes: the builder, which marks the parentheses it removes, the resolver,
/// which writes what each name refers to, and the checker, which writes the type of each declaration and expression and
/// what each one settles. A slot names the one pass that may write it.
/// </summary>
public sealed class HirPass
{
    private HirPass(string name) => Name = name;

    /// <summary>The builder, whose slots are sealed when the HIR is built.</summary>
    public static HirPass Build { get; } = new("build");

    /// <summary>The resolver, whose slots are sealed before the checker reads the HIR.</summary>
    public static HirPass Resolve { get; } = new("resolve");

    /// <summary>The checker, whose slots are sealed before layout and the MIR builder read the HIR.</summary>
    public static HirPass Check { get; } = new("check");

    public string Name { get; }
}
