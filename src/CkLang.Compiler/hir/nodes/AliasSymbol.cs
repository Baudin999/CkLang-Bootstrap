namespace CkLang.Compiler.Hir.Nodes;

/// <summary>An alias, as `type Int = i64`.</summary>
public sealed class AliasSymbol(HirAlias alias) : Symbol
{
    public HirAlias Alias { get; } = alias;

    public override T Accept<T>(ISymbolVisitor<T> visitor) => visitor.VisitAlias(this);
}
