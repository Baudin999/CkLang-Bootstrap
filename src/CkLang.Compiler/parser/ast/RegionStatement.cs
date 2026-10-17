using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `mut { x = 12; y = x + y; }`, an imperative region: a block whose statements may assign with `=`. `mut p { … }`
/// may write only p and its paths.
/// </summary>
public sealed class RegionStatement(SourceText file, Token mut, Token? name, Block body) : Statement(file)
{
    public Token Mut { get; } = mut;

    /// <summary>The one name the region may write, or null when it may write any `let mut` in scope.</summary>
    public Token? Name { get; } = name;

    public Block Body { get; } = body;

    public override IEnumerable<object?> Parts() => [Mut, Name, Body];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitRegion(this);
}
