using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A call written as a statement, `greet("world");`, `Greeting::greet("world");` or `greeter.greet("world");`, or a
/// pipe, `n |&gt; log;`, a chain of calls, whose result no one reads: it stands only where it answers Unit.
/// </summary>
public sealed class CallStatement(SourceText file, Expression performed, Token semicolon) : Statement(file)
{
    /// <summary>What the statement performs: a call, a <see cref="CallExpression"/>, or a pipe, a <see cref="PipeExpression"/>.</summary>
    public Expression Performed { get; } = Performs(performed);

    public Token Semicolon { get; } = semicolon;

    public override IEnumerable<object?> Parts() => [Performed, Semicolon];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitCall(this);

    /// <summary><paramref name="performed"/>, refused unless it is a call or a pipe.</summary>
    private static Expression Performs(Expression performed)
    {
        if (performed is CallExpression or PipeExpression)
        {
            return performed;
        }

        throw new InvalidOperationException($"compiler bug: a call statement performs a call or a pipe, never a {performed.GetType().Name}");
    }
}
