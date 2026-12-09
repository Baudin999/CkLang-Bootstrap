using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `let mut? name: Type = value;` of a mock's state or of an actor's: one field of state the program holds once, in
/// static data, which every run starts with its value, built of literals and constants as a constant's is, or a call of
/// a function whose body is one such value, which stands in for the call. Only the functions of its owner read and
/// write it, by its bare name.
/// </summary>
public sealed class HirStateField(HirSpan span, Token? mut, Token name, HirType type, HirExpression value, StateFieldRole role = StateFieldRole.Written)
    : HirNode(span)
{
    /// <summary>What it holds: a value its source writes, or, of an actor, the Supervisor's stopped mark.</summary>
    public StateFieldRole Role { get; } = role;

    /// <summary>The `mut`, or null for a field no function of its owner writes.</summary>
    public Token? Mut { get; } = mut;

    public Token Name { get; } = name;

    /// <summary>
    /// Its field in the record of its state, which declares its name and its type: the one node of its type, which the
    /// record resolves.
    /// </summary>
    public HirFieldDecl Field { get; } = new(span, new Token(name.Kind, string.Empty, name.Span.Start, name.Text, name.Span), type);

    public HirType Type => Field.Type;

    public HirExpression Value { get; } = value;

    /// <summary>The field it declares, which owns each local its value holds. The resolver writes it.</summary>
    public Slot<StateFieldSymbol> Declares { get; } = new(HirPass.Resolve);

    /// <summary>The type of the value it holds. The checker writes it; a tree it refused holds <see cref="ErrorType"/>.</summary>
    public Slot<CkType> Stored { get; } = Slot<CkType>.Abandonable(HirPass.Check, ErrorType.Instance);

    /// <summary>
    /// The value its static object lays out: <see cref="Value"/>, or, when that calls a function whose body is one
    /// literal value, that literal. The checker writes it.
    /// </summary>
    public Slot<HirExpression?> Built { get; } = new(HirPass.Check, empty: null);

    protected override IEnumerable<HirNode?> Parts() => [Value];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Declares.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Declares, Stored, Built];
}
