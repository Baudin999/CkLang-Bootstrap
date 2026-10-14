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

    /// <summary>The else branch, or null when there is none.</summary>
    public Block? Otherwise { get; } = otherwise;

    public override IEnumerable<object?> Parts() => [IfWord, Condition, Then, ElseWord, Otherwise];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitIf(this);
}
