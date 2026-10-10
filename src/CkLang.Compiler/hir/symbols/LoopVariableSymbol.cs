using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>An element or an index a loop binds for each iteration.</summary>
public sealed class LoopVariableSymbol(HirLoopVariable variable) : Symbol
{
    public HirLoopVariable Variable { get; } = variable;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitLoopVariable(this);
}
