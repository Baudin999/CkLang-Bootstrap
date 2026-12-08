using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `size: n` of `String&lt;size: n&gt;`: a type argument named by the part of the type it gives, which says where it
/// goes. An argument given by its position gives the part at that position, so the two are one form: the checker puts
/// each in its part's place before it reads any. A part a trait declares, a field, may be written through its trait, as
/// `Foo::x: n`. An impl fixes the value of each field of its trait in the same form, as `bar: 3`.
/// </summary>
public sealed class HirPart(HirSpan span, Token? trait, Token name, HirTypeArgument value) : HirTypeArgument(span)
{
    /// <summary>The trait the part is written through, `Foo` of `Foo::x: n`, or null.</summary>
    public Token? Trait { get; } = trait;

    public Token Name { get; } = name;

    /// <summary>How it names its part, as a message spells it: bare, as `x`, or through its trait, as `Foo::x`.</summary>
    public string Written => Trait is { } trait ? Syntax.Path(trait.Text, Name.Text) : Name.Text;

    /// <summary>What it gives the part: a type, a size, or an operation on sizes.</summary>
    public HirTypeArgument Value { get; } = value;

    /// <summary>
    /// The parameter of the type's declaration it names, or the field of a trait it names, which a trait declares as a
    /// value parameter, or, on a type that is no trait and no type parameter, the fields of its name it may be, which the
    /// type's impls settle. The resolver writes it.
    /// </summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    public override HirTypeArgument Given => Value;

    protected override IEnumerable<HirNode?> Parts() => [Value];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];

    public override T Accept<T>(IHirTypeArgumentVisitor<T> visitor) => visitor.VisitPart(this);
}
