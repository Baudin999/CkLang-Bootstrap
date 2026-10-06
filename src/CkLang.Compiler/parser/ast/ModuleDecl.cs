using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`mod Name`, the header every file opens with, or `mod Fixed provides Quad` when the module answers an effect.</summary>
public sealed class ModuleDecl(SourceText file, Token mod, Token name, Token? provides, Token? effect) : Node(file)
{
    public Token Mod { get; } = mod;

    public Token Name { get; } = name;

    public Token? Provides { get; } = provides;

    /// <summary>The effect the module answers, or null.</summary>
    public Token? Effect { get; } = effect;

    public override IEnumerable<object?> Parts() => [Mod, Name, Provides, Effect];
}
