using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>An operator Operators.ck declares, which an application of its glyph applies.</summary>
public sealed class OperatorSymbol(HirOperatorDecl @operator) : OwnerSymbol
{
    public HirOperatorDecl Operator { get; } = @operator;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitOperator(this);
}
