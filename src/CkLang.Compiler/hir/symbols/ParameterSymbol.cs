using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A parameter whose value a body reads, of a function, an operation, a trait method, an operator or a lambda.</summary>
public sealed class ParameterSymbol(HirLocalParameter parameter) : Symbol
{
    public HirLocalParameter Parameter { get; } = parameter;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitParameter(this);
}
