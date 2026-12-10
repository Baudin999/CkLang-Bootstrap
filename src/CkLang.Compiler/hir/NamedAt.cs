using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The declaration a name written at a place refers to, as the resolver settled it: what a reader's cursor on a use of
/// a record, a data type, a variant or a function finds, the same as on its declaration. A declaring name refers to
/// what it declares.
/// </summary>
public static class NamedAt
{
    /// <summary>
    /// The declaration the name written at <paramref name="offset"/> of <paramref name="file"/> refers to: the name the
    /// offset lies in, from its first character to the place just past its last, as an editor's cursor stands, the
    /// name that starts there before the name that ends there. Null when no name is written there, or the one there
    /// refers to no one declaration: a refused name, or an open one the resolver left more than one candidate.
    /// </summary>
    public static Declared? Of(HirFile file, int offset)
    {
        Declared? ending = null;
        foreach (var node in file.Nodes)
        {
            foreach (var (name, symbol) in node.Names())
            {
                if (offset < name.Span.Start || offset > name.Span.End)
                {
                    continue;
                }

                if (Declaration(symbol) is not { } declared)
                {
                    continue;
                }

                if (offset < name.Span.End)
                {
                    return declared;
                }

                ending ??= declared;
            }
        }

        return ending;
    }

    /// <summary>The one declaration <paramref name="symbol"/> refers to, or null when it refers to none or to more than one.</summary>
    private static Declared? Declaration(Symbol symbol)
    {
        var referred = Referred.Of(symbol).Distinct().ToList();
        if (referred.Count != 1)
        {
            return null;
        }

        return SymbolNames.Of(referred[0]);
    }
}
