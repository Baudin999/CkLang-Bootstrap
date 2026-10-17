using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`mut { x = 12; y = x + y; }`, an imperative region: a block whose statements may assign with `=`.</summary>
public sealed class RegionStatement(SourceText file, Token mut, Block body) : Statement(file)
{
    public Token Mut { get; } = mut;

    public Block Body { get; } = body;

    public override IEnumerable<object?> Parts() => [Mut, Body];

    public override void Accept(IStatementVisitor visitor) => visitor.VisitRegion(this);
}
