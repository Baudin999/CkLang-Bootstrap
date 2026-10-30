using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`newtype Meters = Int`, a distinct type with the representation of the type it names.</summary>
public sealed class HirDistinct(HirSpan span, Token name, HirType representation) : HirItem(span)
{
    public Token Name { get; } = name;

    public HirType Representation { get; } = representation;

    /// <summary>The distinct type it declares. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Representation];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitDistinct(this);
}
