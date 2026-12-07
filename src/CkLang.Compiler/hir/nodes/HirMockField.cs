using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `let mut? name: Type = value;` in a mock: one field of its state, which every run starts with its value, built of
/// literals and constants as a constant's is.
/// </summary>
public sealed class HirMockField(HirSpan span, Token? mut, Token name, HirType type, HirExpression value) : HirNode(span)
{
    /// <summary>The `mut`, or null for a field no function of the mock writes.</summary>
    public Token? Mut { get; } = mut;

    public Token Name { get; } = name;

    public HirType Type { get; } = type;

    public HirExpression Value { get; } = value;

    /// <summary>The field it declares, which owns each local its value holds. The resolver writes it.</summary>
    public Slot<MockFieldSymbol> Declares { get; } = new(HirPass.Resolve);

    /// <summary>The type of the value it holds. The checker writes it; a tree it refused holds <see cref="ErrorType"/>.</summary>
    public Slot<CkType> Stored { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    protected override IEnumerable<HirNode?> Parts() => [Type, Value];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares, Stored];
}
