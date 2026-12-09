using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// `T`, or a value parameter written among type parameters, `size: Size`: a type parameter a data type, a trait, a
/// newtype, a function or an impl declares. A value parameter a function's parameter type or an impl's head binds, as
/// `n` of `fn greet(name: String&lt;size: n&gt;)`, is one too, which the resolver makes where the name is first
/// written.
/// </summary>
public sealed class HirTypeParameter(HirSpan span, Token name, HirType? type, HirTypeArgument? fallback = null) : HirParameter(span, name)
{
    /// <summary>Its type, or null when none is written.</summary>
    public override HirType? Type { get; } = type;

    /// <summary>
    /// The value a type that leaves it out takes, `""` of `suffix: String = ""`, so `Literal&lt;Grade&gt;` is
    /// `Literal&lt;Grade, suffix: ""&gt;`; null when it has none and every type gives it.
    /// </summary>
    public HirTypeArgument? Default { get; } = fallback;

    /// <summary>
    /// For a value parameter a parameter's type binds, the part of the other type it is bound as, `size` of `String`
    /// for `n` of `String&lt;size: n&gt;`, whose type is its type too; null for one declared among type parameters. It
    /// refers to that part, which its own type declares, and holds none of its nodes.
    /// </summary>
    public HirTypeParameter? Binds { get; init; }

    /// <summary>
    /// For the type parameter a parameter's type stands for by naming a trait, as `Foo&lt;bar: b&gt;` of
    /// `fn getBar(f: Foo&lt;bar: b&gt;)`: that type, which names the trait it has and the parts it reads of it; null for
    /// any other. It refers to that type, which its parameter holds, and holds none of its nodes.
    /// </summary>
    public HirNamedType? Trait { get; init; }

    /// <summary>
    /// For a value parameter a function holds for a field of a trait that guards one of its type parameters, as `bar` of
    /// `Foo` for `C` of `where C is Foo`: that type parameter, whose field <see cref="Binds"/> names; null for any other.
    /// It refers to it, and holds none of its nodes.
    /// </summary>
    public HirTypeParameter? FieldOf { get; init; }

    /// <summary>The type of its values, written or that of the part it binds: an integer type or an enumeration for a value parameter, null for a type parameter.</summary>
    public HirType? Kind => Type ?? Binds?.Type;

    /// <summary>The type parameter it declares. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<HirNode?> Parts() => [Type, Default];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];
}
