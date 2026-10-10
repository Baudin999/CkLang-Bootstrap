using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`newtype i8 { size: 8, signed: true }`, a machine leaf of Floor.ckh.</summary>
public sealed class HirLeaf : HirItem
{
    public required Token Keyword { get; init; }

    public required Token Name { get; init; }

    public required IReadOnlyList<HirAttribute> Attributes { get; init; }

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitLeaf(this);
}
