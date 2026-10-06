using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`test { fn four() -> List&lt;byte, 4&gt; = [0, 0, 0, 0] }`: the mock an effect bundles for its tests.</summary>
public sealed class MockBlock(SourceText file, Token word, Token open, IReadOnlyList<FnDecl> functions, Token close) : Node(file)
{
    public Token Word { get; } = word;

    public Token Open { get; } = open;

    public IReadOnlyList<FnDecl> Functions { get; } = functions;

    public Token Close { get; } = close;

    public override IEnumerable<object?> Parts() => [Word, Open, .. Functions, Close];
}
