using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`Int` or `List&lt;Person, 12&gt;`: a type by its name, with the arguments it carries.</summary>
public sealed class HirNamedType(HirSpan span, Token name, IReadOnlyList<HirTypeArgument>? arguments) : HirType(span)
{
    public Token Name { get; } = name;

    /// <summary>Its arguments, or null when it writes none.</summary>
    public IReadOnlyList<HirTypeArgument>? Arguments { get; } = arguments;

    protected override IEnumerable<HirNode?> Parts() => [.. Arguments ?? []];

    public override T Accept<T>(IHirTypeVisitor<T> visitor) => visitor.VisitNamed(this);
}
