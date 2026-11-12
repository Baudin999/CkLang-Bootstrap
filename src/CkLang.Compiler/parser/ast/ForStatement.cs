using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `for n in l { body }`: the body runs once per element of l, or once per number below a known N. `mut for` makes the
/// body an imperative region, which changes the list it walks only through its element.
/// </summary>
public sealed class ForStatement(SourceText file, Token? mut, ForClause clause, Block body) : Statement(file)
{
    /// <summary>The `mut` of a `mut for`, or null.</summary>
    public Token? Mut { get; } = mut;

    public ForClause Clause { get; } = clause;

    public Block Body { get; } = body;

    public override IEnumerable<object?> Parts() => [Mut, Clause, Body];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitFor(this);
}
