using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `mod Name`, the header every file opens with, or `mod Fixed provides Quad` when the module answers an effect, or
/// `mod LinuxDisk provides File, Directory` when it answers several.
/// </summary>
public sealed class ModuleDecl(SourceText file, Token mod, Token name, Token? provides, IReadOnlyList<ProvidedEffect> effects) : Node(file)
{
    public Token Mod { get; } = mod;

    public Token Name { get; } = name;

    public Token? Provides { get; } = provides;

    /// <summary>The effects `provides` names, in the order written; none when the module provides none.</summary>
    public IReadOnlyList<ProvidedEffect> Effects { get; } = effects;

    public override object?[] Parts() => [Mod, Name, Provides, .. Effects];
}
