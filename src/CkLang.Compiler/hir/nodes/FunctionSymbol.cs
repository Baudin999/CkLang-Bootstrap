namespace CkLang.Compiler.Hir.Nodes;

/// <summary>A function a module declares, which a bare name in its module or a path through it calls.</summary>
public sealed class FunctionSymbol(HirFn function) : Symbol
{
    public HirFn Function { get; } = function;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitFunction(this);
}
