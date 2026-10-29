using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// The rule every resolved HIR keeps: a declaration's symbol is one object, which the node that declares it holds and
/// every name that refers to it points at, settled or among an open symbol's candidates. A symbol no node holds at the
/// name it declares, as an implicit field would be without one, breaks it too. The gate holds every HIR it builds to
/// it, the stdlib's units included.
/// </summary>
public static class IdentityRule
{
    /// <summary>One line per name of <paramref name="program"/> whose symbol is not the one its declaration holds, or that no declaration holds.</summary>
    public static IEnumerable<string> Violations(HirProgram program, ErrorSink sink)
    {
        var named = program.Roots.SelectMany(Walk).ToList();
        var declared = new Dictionary<Token, Symbol>(ReferenceEqualityComparer.Instance);
        foreach (var (_, name, symbol) in named.Where(entry => SymbolNames.Of(entry.Symbol)?.Name == entry.Name))
        {
            declared.TryAdd(name, symbol);
        }

        return named.SelectMany(entry => Referred.Of(entry.Symbol)
            .Select(referred => (Referred: referred, Held: declared.GetValueOrDefault(SymbolNames.Of(referred)!.Value.Name)))
            .Where(pair => pair.Held != pair.Referred)
            .Select(pair => $"{Where(entry.Node, entry.Name)} {entry.Name.Text} refers to a {SymbolPrinter.Print(pair.Referred, sink)} "
                + (pair.Held is null ? "that no node holds at the name it declares" : "other than the one its declaration holds")));
    }

    private static IEnumerable<(HirNode Node, Token Name, Symbol Symbol)> Walk(HirNode node) =>
        node.Names().Select(named => (node, named.Name, named.Symbol)).Concat(node.Children.SelectMany(Walk));

    private static string Where(HirNode node, Token name)
    {
        var (line, column) = node.Span.File.Position(name.Span.Start);
        return $"{Path.GetFileName(node.Span.File.Path)}:{line}:{column}";
    }
}
