using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`await Supervisor::SendMessage&lt;Store&gt;(m)`: the word, and the send whose answer the call waits for.</summary>
public sealed class AwaitExpression(SourceText file, Token word, Expression operand) : Expression(file)
{
    public Token Word { get; } = word;

    public Expression Operand { get; } = operand;

    public override IEnumerable<object?> Parts() => [Word, Operand];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitAwait(this);
}
