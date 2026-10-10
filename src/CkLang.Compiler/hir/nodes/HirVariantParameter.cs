using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`T` of `| Some&lt;T&gt;`: a type parameter of its data type that a variant lists, which it uses in its fields, or which declares its field `value`.</summary>
public sealed class HirVariantParameter(HirSpan span, Token name, HirType? type) : HirParameter(span, name)
{
    /// <summary>Its type, or null when none is written.</summary>
    public override HirType? Type { get; } = type;

    /// <summary>The type parameter of the data type it names, or the refusal of a name the data type declares none of. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The field `value` it declares when it is the one type parameter of a variant that writes no fields, as `T` of
    /// `Some&lt;T&gt;`; null for any other. The resolver writes it, null included.
    /// </summary>
    public Slot<Symbol?> Declares { get; } = new(HirPass.Resolve);

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() =>
        [(Name, Symbol.Value), .. Declares.Value is { } field ? [(Name, field)] : Array.Empty<(Token, Symbol)>()];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol, Declares];
}
