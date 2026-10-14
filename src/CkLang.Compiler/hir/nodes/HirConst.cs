using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`const name: Type = value;`: a name, its type, and the value it holds, which no local of a function reads.</summary>
public sealed class HirConst(HirSpan span, Token name, HirType type, HirExpression value) : HirItem(span)
{
    public Token Name { get; } = name;

    public HirType Type { get; } = type;

    public HirExpression Value { get; } = value;

    /// <summary>The constant it declares, which owns each local and lambda its value holds. The resolver writes it.</summary>
    public Slot<ConstSymbol> Declares { get; } = new(HirPass.Resolve);

    /// <summary>The type of the value it holds. The checker writes it; a tree it refused holds <see cref="ErrorType"/>.</summary>
    public Slot<CkType> Stored { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    protected override IEnumerable<HirNode?> Parts() => [Type, Value];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares, Stored];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitConst(this);
}
