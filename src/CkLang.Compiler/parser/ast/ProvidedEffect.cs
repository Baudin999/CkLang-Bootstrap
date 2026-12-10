using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>One effect a module's `provides` names, as `File` of `mod LinuxDisk provides File, Directory`, and the comma after it.</summary>
public sealed class ProvidedEffect(SourceText file, Token name, Token? comma) : Node(file), ISeparated
{
    public Token Name { get; } = name;

    public Token? Comma { get; } = comma;

    public override object?[] Parts() => [Name, Comma];
}
