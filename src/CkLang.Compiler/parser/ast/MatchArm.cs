using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `| Some(v) =&gt; v`, one arm of a match. It is written like a lambda: its pattern is its parameter, and its body is
/// a block, or without braces a block of its tail alone. A `where` after the pattern tests a type parameter, as in
/// `| Some(t) where T is Area =&gt;`, and the arm runs only where its test holds too.
/// </summary>
public sealed class MatchArm(SourceText file, Token bar, MatchPattern pattern, WhereClause? where, Token arrow, Block body) : Node(file)
{
    public Token Bar { get; } = bar;

    public MatchPattern Pattern { get; } = pattern;

    public WhereClause? Where { get; } = where;

    public Token Arrow { get; } = arrow;

    public Block Body { get; } = body;

    public override IEnumerable<object?> Parts() => [Bar, Pattern, Where, Arrow, Body];
}
