using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// The rule every resolved HIR keeps: a declaration's symbol is one object, which the node that declares it holds and
/// every name that refers to it points at, settled or among an open symbol's candidates. The gate holds every HIR it
/// builds to it, the stdlib's units included.
/// </summary>
public static class IdentityRule
{
    /// <summary>One line per name of <paramref name="program"/> whose symbol is not the one its declaration holds.</summary>
    public static IEnumerable<string> Violations(HirProgram program)
    {
        var named = program.Roots.SelectMany(Walk).ToList();
        var declared = new Dictionary<Token, Symbol>(ReferenceEqualityComparer.Instance);
        foreach (var (_, name, symbol) in named.Where(entry => SymbolNames.Of(entry.Symbol)?.Name == entry.Name))
        {
            declared.TryAdd(name, symbol);
        }

        return named.SelectMany(entry => entry.Symbol.Accept(Referred.Instance)
            .Where(referred => SymbolNames.Of(referred) is { } declaration && declared.TryGetValue(declaration.Name, out var held) && held != referred)
            .Select(referred => $"{Where(entry.Node, entry.Name)} {entry.Name.Text} refers to a {SymbolPrinter.Print(referred)} other than the one its declaration holds"));
    }

    private static IEnumerable<(HirNode Node, Token Name, Symbol Symbol)> Walk(HirNode node) =>
        node.Names().Select(named => (node, named.Name, named.Symbol)).Concat(node.Children.SelectMany(Walk));

    private static string Where(HirNode node, Token name)
    {
        var (line, column) = node.Span.File.Position(name.Span.Start);
        return $"{Path.GetFileName(node.Span.File.Path)}:{line}:{column}";
    }

    /// <summary>Each declaration a symbol refers to: itself when settled, every candidate when open, none when refused.</summary>
    private sealed class Referred : SymbolDefault<IEnumerable<Symbol>>
    {
        public static readonly Referred Instance = new();

        public override IEnumerable<Symbol> VisitOpenVariant(OpenVariantSymbol symbol) =>
            symbol.Scoped is { } scoped ? [.. symbol.Candidates, scoped] : symbol.Candidates;

        public override IEnumerable<Symbol> VisitOpenCase(OpenCaseSymbol symbol) => symbol.Candidates;

        public override IEnumerable<Symbol> VisitOpenField(OpenFieldSymbol symbol) => symbol.Candidates;

        public override IEnumerable<Symbol> VisitOpenMethod(OpenMethodSymbol symbol) => symbol.Candidates;

        public override IEnumerable<Symbol> VisitUnresolved(UnresolvedSymbol symbol) => [];

        protected override IEnumerable<Symbol> Otherwise(Symbol symbol) => [symbol];
    }
}
