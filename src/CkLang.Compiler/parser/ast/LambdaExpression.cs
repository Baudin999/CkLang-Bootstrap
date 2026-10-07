using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `n =&gt; n &gt; 2`, or `(acc: Int, v: Int) =&gt; acc + v` with its parameters in parentheses, each of which may leave out
/// its type. The body is a block, or without braces a block of its tail alone. Like a list literal, it takes its type
/// from where it is written: the parameter of type `Fn(…) -&gt; …` it is passed to.
/// </summary>
public sealed class LambdaExpression(SourceText file, ParameterList? list, Parameter? bare, Token arrow, Block body)
    : Expression(file)
{
    /// <summary>The parameters in parentheses, or null for the one parameter written bare, as `n` in `n =&gt; n &gt; 2`.</summary>
    public ParameterList? List { get; } = list;

    /// <summary>The one parameter written bare, as `n` in `n =&gt; n &gt; 2`, or null when they are in parentheses.</summary>
    public Parameter? Bare { get; } = bare;

    public IReadOnlyList<Parameter> Parameters { get; } = list?.Parameters ?? [bare!];

    public Token Arrow { get; } = arrow;

    public Block Body { get; } = body;

    public override IEnumerable<object?> Parts() => [List, Bare, Arrow, Body];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitLambda(this);
}
