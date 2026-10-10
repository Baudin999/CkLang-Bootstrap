using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir.Symbols;

/// <summary>The name a `const` binds. No body reads it by its name yet.</summary>
public sealed class ConstSymbol(HirConst @const) : OwnerSymbol
{
    public HirConst Const { get; } = @const;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitConst(this);
}
