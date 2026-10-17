using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// Whether a value a write runs reads the local the write writes, by what the checker resolved each name to write: a
/// value that does must not see the place change while it runs.
/// </summary>
public static class Aliases
{
    /// <summary>Whether <paramref name="value"/> reads <paramref name="root"/>, by a name of it or of an element a `mut for` walks in it.</summary>
    public static bool Reads(FunctionState state, HirExpression value, HirNode root) => Names(value).Any(name => state.Written(name) == root);

    /// <summary>Each name anywhere inside <paramref name="node"/>.</summary>
    private static IEnumerable<HirName> Names(HirNode node) => node is HirName name ? [name] : node.Children.SelectMany(Names);
}
