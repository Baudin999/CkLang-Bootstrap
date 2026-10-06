using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`mod Name`, the header every file opens with.</summary>
public sealed class ModuleDecl(SourceText file, Token mod, Token name) : Node(file)
{
    public Token Mod { get; } = mod;

    public Token Name { get; } = name;

    public override IEnumerable<object?> Parts() => [Mod, Name];
}
