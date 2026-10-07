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

    /// <summary>The condition and the branch each outcome takes.</summary>
    public Choice Choice { get; } = new(condition, then, otherwise);

    public Expression Condition => Choice.Condition;

    public Block Then => Choice.Then;

    public Token? ElseWord { get; } = elseWord;

    public Block? Otherwise => Choice.Otherwise;

    public override IEnumerable<object?> Parts() => [IfWord, Condition, Then, ElseWord, Otherwise];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitIf(this);
}
