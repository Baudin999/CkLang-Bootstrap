using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`trait: Add&lt;A, B, R&gt;`, an attribute whose value is a type.</summary>
public sealed class HirTypeAttribute(HirSpan span, Token name, HirType type) : HirAttribute(span, name)
{
    public HirType Type { get; } = type;

    /// <summary>The witness an operator's `trait:` attribute declares, `trait` in its body; null for any other attribute. The resolver writes it.</summary>
    public Slot<Symbol?> Declares { get; } = new(HirPass.Resolve, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [Type];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => Declares.Value is { } declared ? [(Name, declared)] : [];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirAttributeVisitor<T> visitor) => visitor.VisitType(this);
}
