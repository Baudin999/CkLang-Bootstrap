using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A value parameter of a function, an operation, a trait method, an operator or a lambda.</summary>
public sealed class ParameterSymbol(HirParameter parameter) : Symbol
{
    public HirParameter Parameter { get; } = parameter;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitParameter(this);
}
