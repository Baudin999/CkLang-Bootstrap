using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`File &lt;- FileSystem`: the module FileSystem answers the effect File.</summary>
public sealed class ConfigBinding(SourceText file, Token effect, Token answers, Token provider) : Node(file)
{
    public Token Effect { get; } = effect;

    public Token Answers { get; } = answers;

    public Token Provider { get; } = provider;

    public override IEnumerable<object?> Parts() => [Effect, Answers, Provider];
}
