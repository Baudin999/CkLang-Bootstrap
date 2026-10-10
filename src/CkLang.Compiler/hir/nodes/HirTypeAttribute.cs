using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`trait: Add&lt;A, B, R&gt;`, an attribute whose value is a type.</summary>
public sealed class HirTypeAttribute(HirSpan span, Token name, HirType type) : HirAttribute(span, name)
{
    public HirType Type { get; } = type;

    protected override IEnumerable<HirNode?> Parts() => [Type];

    public override T Accept<T>(IHirAttributeVisitor<T> visitor) => visitor.VisitType(this);
}
