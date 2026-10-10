using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`T` of `| Some&lt;T&gt;`: a type parameter of its data type that a variant lists, which it uses in its fields.</summary>
public sealed class HirVariantParameter(HirSpan span, Token name, HirType? type) : HirParameter(span, name, type)
{
    /// <summary>The type parameter of the data type it names, or the refusal of a name the data type declares none of. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];
}
