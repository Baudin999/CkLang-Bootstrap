using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `if a { b } else { c }`: the condition, and the branch each outcome takes. The else branch is a block or absent;
/// `else if …` is a block whose tail is the next `if` of the chain.
/// </summary>
public sealed class IfExpression(
    SourceText file,
    Token ifWord,
    Expression condition,
    Block then,
    Token? elseWord,
    Block? otherwise) : Expression(file)
{
    public Token IfWord { get; } = ifWord;

    public Expression Condition { get; } = condition;

    public Block Then { get; } = then;

    public Token? ElseWord { get; } = elseWord;

    public Block? Otherwise { get; } = otherwise;

    /// <summary>The branch a condition that <paramref name="holds"/> or not takes; null when it takes none.</summary>
    public Block? Branch(bool holds) => holds ? Then : Otherwise;

    /// <summary>
    /// The expression the branch a known condition takes answers, when that branch is a block of no statement. Else
    /// null.
    /// </summary>
    public Expression? Taken(bool holds) => Branch(holds) is { Statements.Count: 0 } block ? block.Tail : null;

    public override IEnumerable<object?> Parts() => [IfWord, Condition, Then, ElseWord, Otherwise];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitIf(this);
}
