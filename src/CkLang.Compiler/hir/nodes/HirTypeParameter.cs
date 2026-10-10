using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`T`, or a value parameter written among type parameters, `size: Size`: a type parameter a data type, a trait, a newtype, a function or an impl declares.</summary>
public sealed class HirTypeParameter(HirSpan span, Token name, HirType? type) : HirParameter(span, name)
{
    /// <summary>Its type, or null when none is written.</summary>
    public override HirType? Type { get; } = type;

    /// <summary>The type parameter it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];
}
