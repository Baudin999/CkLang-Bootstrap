using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `xs.clear(2);`, a method call written as a statement, which changes its receiver in place: it is the write
/// `xs = xs.clear(2);`, which only an imperative region holds.
/// </summary>
public sealed class CallStatement(SourceText file, CallExpression call, FieldExpression method, Token semicolon) : Statement(file)
{
    public CallExpression Call { get; } = call;

    /// <summary>The callee of <see cref="Call"/>, `xs.clear`, whose target is the receiver the statement writes.</summary>
    public FieldExpression Method { get; } = method;

    public Token Semicolon { get; } = semicolon;

    public override IEnumerable<object?> Parts() => [Call, Semicolon];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitCall(this);
}
