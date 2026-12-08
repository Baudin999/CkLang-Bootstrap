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
    /// What it names, which the resolver writes: the type parameter of the type's declaration of its name, when it is
    /// written bare, or else the one field of its name, a <see cref="TraitFieldSymbol"/>, among the traits the type has:
    /// the trait a parameter's type names, those a type parameter's guard names, or those the impls of a type implement
    /// at it, narrowed to its trait when it is written through one; or the refusal of a part that names none of these,
    /// or a field two of those traits declare and it names bare.
    /// </summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    public override HirTypeArgument Given => Value;

    protected override IEnumerable<HirNode?> Parts() => [Value];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];

    public override T Accept<T>(IHirTypeArgumentVisitor<T> visitor) => visitor.VisitPart(this);
}
