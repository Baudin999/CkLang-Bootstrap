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

    protected override IEnumerable<HirNode?> Parts() => [.. Arguments ?? []];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names() => [(Name, Symbol.Value)];

    protected override IEnumerable<IHirSlot> Slots() => [Symbol];
}
