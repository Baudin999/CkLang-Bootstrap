using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`v` of `Some(v)`, or `r` of `Circle { r }`: a name a variant pattern binds, to a value or to a field.</summary>
public sealed class HirPatternValue(HirSpan span, Token name, HirType? type) : HirParameter(span, name)
{
    /// <summary>Its type, or null when none is written.</summary>
    public override HirType? Type { get; } = type;

    /// <summary>The binding it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The function whose body the pattern is written in, or null where no function holds it, as in a constant's value.
    /// Lowering names a local by it. The resolver writes it, null included.
    /// </summary>
    public Slot<Symbol?> Owner { get; } = new(HirPass.Resolve);

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    public override IEnumerable<(Token Name, Symbol Owner)> Owned() => Owner.Value is { } owner ? [(Name, owner)] : [];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Owner];
}
