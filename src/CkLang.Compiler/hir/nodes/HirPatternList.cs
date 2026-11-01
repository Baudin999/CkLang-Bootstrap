using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>`(p)` or `{ a, b: p }`: the patterns a variant pattern or a record pattern holds, with the token that opens them.</summary>
public sealed class HirPatternList(HirSpan span, Token open, IReadOnlyList<HirPatternField> fields) : HirNode(span)
{
    /// <summary>The token that opens the list, which a refusal points at and which tells `(p)` from `{ a, b }`.</summary>
    public Token Open { get; } = open;

    public IReadOnlyList<HirPatternField> Fields { get; } = fields;

    /// <summary>Whether it is `{ … }`, fields matched by their names, rather than `(p)`, a variant's one value.</summary>
    public bool Braced => Open.Is(Syntax.OpenBrace);

    protected override IEnumerable<HirNode?> Parts() => [.. Fields];
}
