using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A call written as a statement, `greet("world");`, `Greeting::greet("world");` or `greeter.greet("world");`, whose
/// result no one reads: it stands only where the call answers Unit.
/// </summary>
public sealed class CallStatement(SourceText file, CallExpression call, Token semicolon) : Statement(file)
{
    public CallExpression Call { get; } = call;

    public Token Semicolon { get; } = semicolon;

    public override IEnumerable<object?> Parts() => [Call, Semicolon];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitCall(this);
}
