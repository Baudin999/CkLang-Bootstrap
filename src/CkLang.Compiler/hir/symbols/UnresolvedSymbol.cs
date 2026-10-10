using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A name the resolver refused: what it names is unknown, or declared twice. The diagnostic says why.</summary>
public sealed class UnresolvedSymbol(Diagnostic diagnostic) : Symbol
{
    public Diagnostic Diagnostic { get; } = diagnostic;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitUnresolved(this);
}
