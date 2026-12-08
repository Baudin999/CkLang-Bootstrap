using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`(n + 1)` of `(n + 1) * 2`: a size in parentheses, grouping only.</summary>
public sealed class GroupedSizeRef(SourceText file, Token open, ArgumentRef inner, Token close) : ArgumentRef(file)
{
    public Token Open { get; } = open;

    public ArgumentRef Inner { get; } = inner;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Open, Inner, Close];
}
