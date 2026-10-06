using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`target with mut value;` writes value into target in place.</summary>
public sealed class WithMutStatement(
    SourceText file,
    NameExpression target,
    Token with,
    Token mut,
    Expression value,
    Token semicolon) : Statement(file)
{
    public NameExpression Target { get; } = target;

    public Token With { get; } = with;

    public Token Mut { get; } = mut;

    public Expression Value { get; } = value;

    public Token Semicolon { get; } = semicolon;

    public override IEnumerable<object?> Parts() => [Target, With, Mut, Value, Semicolon];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitWithMut(this);
}
