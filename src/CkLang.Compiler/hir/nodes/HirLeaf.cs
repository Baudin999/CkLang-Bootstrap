using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`newtype i8 { size: 8, signed: true }`, a machine leaf of Floor.ckh.</summary>
public sealed class HirLeaf(HirSpan span, Token name, IReadOnlyList<HirAttribute> attributes) : HirItem(span)
{
    public Token Name { get; } = name;

    public IReadOnlyList<HirAttribute> Attributes { get; } = attributes;

    protected override IEnumerable<HirNode?> Parts() => [.. Attributes];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitLeaf(this);
}
