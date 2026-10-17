using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `mut place with value;` writes value in place. The place is a name, a field or a list slot. A match arm without
/// braces writes without the `;`.
/// </summary>
public sealed class WriteStatement(
    SourceText file,
    Token mut,
    Expression target,
    Token with,
    Expression value,
    Token? semicolon) : Statement(file)
{
    public Token Mut { get; } = mut;

    public Expression Target { get; } = target;

    public Token With { get; } = with;

    public Expression Value { get; } = value;

    public Token? Semicolon { get; } = semicolon;

    public override IEnumerable<object?> Parts() => [Mut, Target, With, Value, Semicolon];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitWrite(this);
}
