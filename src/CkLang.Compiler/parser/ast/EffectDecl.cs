using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `effect Quad { fn four() -> List&lt;byte, 4&gt; test { … } }`: an effect, its operations, each a signature without a
/// body, and its mock block when one follows. The checker reads past the mock block: `ckc test` is not delivered.
/// </summary>
public sealed class EffectDecl(
    SourceText file,
    Token keyword,
    Token name,
    Token open,
    IReadOnlyList<FnDecl> operations,
    MockBlock? mocks,
    Token close) : Item(file)
{
    public Token Keyword { get; } = keyword;

    public Token Name { get; } = name;

    public Token Open { get; } = open;

    public IReadOnlyList<FnDecl> Operations { get; } = operations;

    public MockBlock? Mocks { get; } = mocks;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Keyword, Name, Open, .. Operations, Mocks, Close];
}
