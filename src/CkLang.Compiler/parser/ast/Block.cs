using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `{ statements tail }`. The tail expression, when present, is the block's value. The branch `else if …` is a block
/// without braces and statements, whose tail is the next `if` of the chain. A match arm without braces is a block of one
/// expression or one statement.
/// </summary>
public sealed class Block(
    SourceText file,
    Token? open,
    IReadOnlyList<Statement> statements,
    Expression? tail,
    Token? close) : Node(file)
{
    public Token? Open { get; } = open;

    public IReadOnlyList<Statement> Statements { get; } = statements;

    public Expression? Tail { get; } = tail;

    public Token? Close { get; } = close;

    /// <summary>A block without braces or statements, whose value is <paramref name="tail"/>.</summary>
    public static Block Braceless(Expression tail) => new(tail.File, null, [], tail, null);

    /// <summary>A block without braces of one statement and no value, as a match arm's write.</summary>
    public static Block Braceless(Statement statement) => new(statement.File, null, [statement], null, null);

    public override IEnumerable<object?> Parts() => [Open, .. Statements, Tail, Close];
}
