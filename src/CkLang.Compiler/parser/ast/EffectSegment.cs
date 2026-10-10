using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>One name of an effect a row names, and the `::` before it unless it is the first; it takes no type arguments.</summary>
public sealed class EffectSegment(SourceText file, Token? separator, Token name) : Node(file)
{
    public Token? Separator { get; } = separator;

    public Token Name { get; } = name;

    public override IEnumerable<object?> Parts() => [Separator, Name];
}
