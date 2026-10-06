using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `if a { b } else { c }`: the condition, and the branch each outcome takes. The else branch is a block, the next
/// `if` of an `else if` chain, or absent.
/// </summary>
public sealed class IfExpression(
    SourceText file,
    Token ifWord,
    Expression condition,
    Block then,
    Token? elseWord,
    Node? otherwise) : Expression(file)
{
    public Token IfWord { get; } = ifWord;

    public Expression Condition { get; } = condition;

    public Block Then { get; } = then;

    public Token? ElseWord { get; } = elseWord;

    /// <summary>A <see cref="Block"/>, an <see cref="IfExpression"/>, or null.</summary>
    public Node? Otherwise { get; } = otherwise;

    /// <summary>
    /// The expression the branch a known condition takes answers, when that branch is one expression: a block of no
    /// statement, or the next `if` of the chain. Else null.
    /// </summary>
    public Expression? Taken(bool holds)
    {
        var branch = holds ? Then : Otherwise;
        return branch is Block { Statements.Count: 0 } block ? block.Tail : branch as IfExpression;
    }

    public override IEnumerable<object?> Parts() => [IfWord, Condition, Then, ElseWord, Otherwise];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitIf(this);
}
