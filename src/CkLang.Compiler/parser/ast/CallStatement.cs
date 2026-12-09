using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A call written as a statement, `greet("world");`, `Greeting::greet("world");` or `greeter.greet("world");`, or a
/// pipe, `n |&gt; log;`, a chain of calls, whose result no one reads: it stands only where it answers Unit.
/// </summary>
public sealed class CallStatement(SourceText file, Expression call, Token semicolon) : Statement(file)
{
    /// <summary>The call, a <see cref="CallExpression"/>, or the pipe, a <see cref="PipeExpression"/>.</summary>
    public Expression Call { get; } = call;

    public Token Semicolon { get; } = semicolon;

    public override IEnumerable<object?> Parts() => [Call, Semicolon];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitCall(this);
}
