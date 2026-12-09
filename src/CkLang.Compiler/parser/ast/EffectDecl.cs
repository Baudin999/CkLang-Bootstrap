using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `effect Quad { fn four() -> List&lt;byte, size: 4&gt; }`: an effect and its operations, each a signature without a
/// body.
/// </summary>
public sealed class EffectDecl(
    SourceText file,
    Token keyword,
    Token name,
    Token open,
    IReadOnlyList<FnDecl> operations,
    Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public Token Open { get; } = open;

    public IReadOnlyList<FnDecl> Operations { get; } = operations;

    public Token Close { get; } = close;

    public override void Accept(IItemVisitor visitor) => visitor.VisitEffect(this);

    public override IEnumerable<object?> Parts() => [Keyword, Name, Open, .. Operations, Close];
}
