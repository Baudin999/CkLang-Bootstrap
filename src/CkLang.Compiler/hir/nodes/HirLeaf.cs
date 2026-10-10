using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`newtype i8 { size: 8, signed: true }`, a machine leaf of Floor.ckh, whose every attribute is a literal.</summary>
public sealed class HirLeaf(HirSpan span, Token name, IReadOnlyList<HirLeafAttribute> attributes) : HirItem(span)
{
    public Token Name { get; } = name;

    public IReadOnlyList<HirLeafAttribute> Attributes { get; } = attributes;

    /// <summary>The leaf it declares. The resolver writes it.</summary>
    public Slot<LeafSymbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [.. Attributes];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitLeaf(this);
}
