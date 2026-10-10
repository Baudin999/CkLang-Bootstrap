namespace CkLang.Compiler.Hir.Nodes;

/// <summary>The name a `let` binds.</summary>
public sealed class LocalSymbol(HirLet let) : Symbol
{
    public HirLet Let { get; } = let;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitLocal(this);
}
