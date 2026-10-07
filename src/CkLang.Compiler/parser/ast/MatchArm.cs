using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `| Some(v) =&gt; v`, one arm of a match. It is written like a lambda: its pattern is its parameter, and its body is
/// a block, or without braces a block of its tail alone.
/// </summary>
public sealed class MatchArm(SourceText file, Token bar, MatchPattern pattern, Token arrow, Block body) : Node(file)
{
    public Token Bar { get; } = bar;

    public MatchPattern Pattern { get; } = pattern;

    public Token Arrow { get; } = arrow;

    public Block Body { get; } = body;

    public override IEnumerable<object?> Parts() => [Bar, Pattern, Arrow, Body];
}
