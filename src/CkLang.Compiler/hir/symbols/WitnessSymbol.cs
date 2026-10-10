using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>`trait` in the body of an operator, the impl of the trait its `trait:` attribute names.</summary>
public sealed class WitnessSymbol(HirOperatorDecl @operator, HirTypeAttribute attribute) : Symbol
{
    public HirOperatorDecl Operator { get; } = @operator;

    public HirTypeAttribute Attribute { get; } = attribute;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitWitness(this);
}
