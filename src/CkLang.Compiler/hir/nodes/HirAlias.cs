using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`type Int = i64`.</summary>
public sealed class HirAlias(HirSpan span, Token name, HirType target) : HirItem(span)
{
    public Token Name { get; } = name;

    public HirType Target { get; } = target;

    /// <summary>The alias it declares. The resolver writes it.</summary>
    public Slot<Symbol> Declares { get; } = new(HirPass.Resolve);

    protected override IEnumerable<HirNode?> Parts() => [Target];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitAlias(this);
}
