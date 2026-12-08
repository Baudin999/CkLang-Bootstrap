namespace CkLang.Compiler.Hir.Symbols;

/// <summary>Each declaration a symbol refers to: itself when settled, every candidate when open, none when refused.</summary>
public sealed class Referred : SymbolDefault<IEnumerable<Symbol>>
{
    private static readonly Referred Instance = new();

    private Referred()
    {
    }

    public static IEnumerable<Symbol> Of(Symbol symbol) => symbol.Accept(Instance);

    public override IEnumerable<Symbol> VisitOpenVariant(OpenVariantSymbol symbol) =>
        symbol.Scoped is { } scoped ? [.. symbol.Candidates, scoped] : symbol.Candidates;

    public override IEnumerable<Symbol> VisitOpenCase(OpenCaseSymbol symbol) => symbol.Candidates;

    public override IEnumerable<Symbol> VisitOpenField(OpenFieldSymbol symbol) => symbol.Candidates;

    public override IEnumerable<Symbol> VisitOpenMethod(OpenMethodSymbol symbol) => symbol.Candidates;

    /// <summary>A part open on a type parameter names a value parameter of the type an instance gives it, which no declaration here holds.</summary>
    public override IEnumerable<Symbol> VisitOpenPart(OpenPartSymbol symbol) => [];

    /// <summary>A named arithmetic function, as `checked`, is the compiler's own, which no declaration holds.</summary>
    public override IEnumerable<Symbol> VisitArithmetic(ArithmeticSymbol symbol) => [];

    public override IEnumerable<Symbol> VisitUnresolved(UnresolvedSymbol symbol) => [];

    protected override IEnumerable<Symbol> Otherwise(Symbol symbol) => [symbol];
}
