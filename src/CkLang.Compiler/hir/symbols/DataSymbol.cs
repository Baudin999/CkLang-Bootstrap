using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>A data type, the stdlib's or a program's.</summary>
public sealed class DataSymbol(HirData data) : Symbol
{
    public HirData Data { get; } = data;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitData(this);
}
