using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One name of a path and the type arguments it carries.</summary>
public sealed class HirPathSegment(HirSpan span, Token name, IReadOnlyList<HirTypeArgument>? arguments) : HirNode(span)
{
    public Token Name { get; } = name;

    /// <summary>Its type arguments, or null when it writes none.</summary>
    public IReadOnlyList<HirTypeArgument>? Arguments { get; } = arguments;

    /// <summary>What this name of the path refers to. The resolver writes it.</summary>
    public Slot<Symbol> Symbol { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The segment of <paramref name="path"/> that names a type: a lone name, `Point`, or the last of a path through a
    /// module, `Todo::Point` or `Game::Net::Socket::Conn`; null for a path through a data type, which names a variant.
    /// </summary>
    public static HirPathSegment? TypeIn(IReadOnlyList<HirPathSegment> path) => path switch
    {
        [var only] => only,
        [.., { Symbol.Value: ModuleSymbol }, var member] => member,
        _ => null,
    };

    /// <summary>
    /// The data type and the variant of a variant's <paramref name="path"/>: `Mark::On` of itself, and of
    /// `Box::Mark::On` or `Game::Box::Mark::On`, written through the module, the same two names. A path of two names
    /// comes back as it is.
    /// </summary>
    public static IReadOnlyList<HirPathSegment> DataAndVariant(IReadOnlyList<HirPathSegment> path) =>
        path.Count > 2 ? [path[^2], path[^1]] : path;

    /// <summary>The span of the whole <paramref name="path"/>, from its first name to its last.</summary>
    public static HirSpan SpanOf(IReadOnlyList<HirPathSegment> path) =>
        Spans.Written(path[0].Span.File, TextSpan.Cover(path[0].Span.Span, path[^1].Span.Span));

    protected override IEnumerable<HirNode?> Parts() => [.. Arguments ?? []];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];
}
