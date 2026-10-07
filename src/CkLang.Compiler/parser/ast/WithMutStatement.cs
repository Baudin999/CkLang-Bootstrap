using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `place with mut value;` writes value in place. The place is a name, a field or a list slot. A match arm without
/// braces writes without the `;`.
/// </summary>
public sealed class WithMutStatement(
    SourceText file,
    Expression target,
    Token with,
    Token mut,
    Expression value,
    Token? semicolon) : Statement(file)
{
    public Expression Target { get; } = target;

    public Token With { get; } = with;

    public Token Mut { get; } = mut;

    public Expression Value { get; } = value;

    public Token? Semicolon { get; } = semicolon;

    public override IEnumerable<object?> Parts() => [Target, With, Mut, Value, Semicolon];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitWithMut(this);
}
