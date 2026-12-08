using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `size: n` of `String&lt;size: n&gt;`: a type argument named by the part of the type it gives, which says where it
/// goes. An argument given by its position gives the part at that position, so the two are one form: the checker puts
/// each in its part's place before it reads any.
/// </summary>
public sealed class HirPart(HirSpan span, Token name, HirTypeArgument value) : HirTypeArgument(span)
{
    public Token Name { get; } = name;

    /// <summary>What it gives the part: a type, a size, or an operation on sizes.</summary>
    public HirTypeArgument Value { get; } = value;

    /// <summary>The parameter of the type's declaration it names. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    public override HirTypeArgument Given => Value;

    protected override IEnumerable<HirNode?> Parts() => [Value];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];

    public override T Accept<T>(IHirTypeArgumentVisitor<T> visitor) => visitor.VisitPart(this);
}
