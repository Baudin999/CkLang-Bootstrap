using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`rec&lt;N&gt;` after `fn`: the most levels a function that calls itself recurses. The bound is an integer literal.</summary>
public sealed class RecursionBound(SourceText file, Token rec, Token open, Token bound, Token close) : Node(file)
{
    public Token Rec { get; } = rec;

    public Token Open { get; } = open;

    public Token Bound { get; } = bound;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Rec, Open, Bound, Close];
}
